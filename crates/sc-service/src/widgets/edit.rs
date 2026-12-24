//! Duplicate and edit (spec section 6): a widget as a format 3 widgets file, a copy of one into
//! the player's own file, and a save. Every write lands under a temporary name and is loaded with
//! all four layers as they would be before it takes the real name, so the editor never writes a
//! file the load would refuse.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value, json};

use super::format3::{self, Level};
use super::{FOLDER, LoadError, Loaded, Source, WidgetLibrary, is_plain_id};

/// Makes each temporary name unique, so two saves at once never share one.
static TEMP: AtomicU64 = AtomicU64::new(0);
const MAX_NAME: usize = 40;

/// A widget's file, as the editor shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetSource {
    pub text: String,
    pub built_in: bool,
}

type Problems = Vec<(String, String)>;

impl WidgetLibrary {
    /// A built-in widget as a widgets file of its own, or the player's whole file that holds it.
    pub fn source(&self, id: &str) -> Result<WidgetSource, String> {
        let loaded = self.snapshot();
        let w = loaded
            .v3
            .widget(id)
            .ok_or_else(|| "has no such widget".to_owned())?;
        if w.source == Source::Player && !w.generated {
            let root = player_root(self.folder.as_deref(), false)?;
            let bytes = read_file(&root.join(&w.file))?;
            let text = String::from_utf8(bytes).map_err(|_| "is not UTF-8 text".to_owned())?;
            return Ok(WidgetSource {
                text,
                built_in: false,
            });
        }
        let file =
            json!({ "format": format3::FORMAT, "widgets": { id: widget_json(&loaded, id) } });
        Ok(WidgetSource {
            text: pretty(&file),
            built_in: true,
        })
    }

    /// Copies widget `from` (built-in or the player's) into a new file widgets/<to>.json of the
    /// player's, under the id `to`, then reloads. Answers the copy's text.
    pub async fn duplicate(&self, from: &str, to: &str) -> Result<String, Vec<LoadError>> {
        let folder = self.folder.clone();
        let loaded = self.snapshot();
        let (from, to) = (from.to_owned(), to.to_owned());
        let shown = shown_file(&to);
        let done = tokio::task::spawn_blocking(move || {
            copy_widget(folder.as_deref(), &loaded, &from, &to)
        })
        .await
        .unwrap_or_else(|_| Err(vec![(String::new(), "could not be copied".into())]));
        let text = done.map_err(|p| errors(&shown, p))?;
        self.reload().await;
        Ok(text)
    }

    /// Replaces the player's file that holds widget `id` with `source` when it loads without a
    /// refusal, then reloads. On any problem the file is left as it was.
    pub async fn save(&self, id: &str, source: &str) -> Result<(), Vec<LoadError>> {
        let folder = self.folder.clone();
        let loaded = self.snapshot();
        let rel = loaded
            .v3
            .widget(id)
            .filter(|w| w.source == Source::Player && !w.generated)
            .map(|w| w.file.clone());
        let Some(rel) = rel else {
            let why = if loaded.v3.widget(id).is_some() {
                format!("\"{id}\" is a built-in widget; duplicate it to change it")
            } else {
                "has no such widget".to_owned()
            };
            return Err(errors(&shown_file(id), vec![(String::new(), why)]));
        };
        let source = source.to_owned();
        let shown = rel.clone();
        let shipped = std::sync::Arc::clone(&loaded.shipped3);
        let done = tokio::task::spawn_blocking(move || {
            let root =
                player_root(folder.as_deref(), false).map_err(|r| vec![(String::new(), r)])?;
            install(&shipped, &root, &rel, source.as_bytes())
        })
        .await
        .unwrap_or_else(|_| Err(vec![(String::new(), "could not be saved".into())]));
        done.map_err(|p| errors(&shown, p))?;
        self.reload().await;
        Ok(())
    }
}

fn shown_file(id: &str) -> String {
    format!("{}/{id}.json", format3::WIDGETS_FOLDER)
}

fn errors(file: &str, problems: Problems) -> Vec<LoadError> {
    problems
        .into_iter()
        .map(|(key, reason)| LoadError {
            file: file.to_owned(),
            key,
            reason,
        })
        .collect()
}

fn pretty(v: &Value) -> String {
    let mut text = serde_json::to_string_pretty(v).unwrap_or_default();
    text.push('\n');
    text
}

/// A widget's entry as its file has it; a generated one's as the catalog entry makes it.
fn widget_json(loaded: &Loaded, id: &str) -> Value {
    if let Some(w) = loaded.v3.layers.widgets.iter().find(|w| w.id == id) {
        return w.json.clone();
    }
    let Some(w) = loaded.v3.widget(id) else {
        return Value::Null;
    };
    json!({ "name": w.name, "category": w.category, "data": w.data, "types": { format3::STAR: {} } })
}

/// The settings folder the player's format 3 files sit in (the one above `widgets`), made with
/// its widgets folder when `create`. A link or a file in place of either is refused.
fn player_root(folder: Option<&Path>, create: bool) -> Result<PathBuf, String> {
    let folder = folder.ok_or("this Hardpoint has no settings folder")?;
    match fs::symlink_metadata(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && create => {
            fs::create_dir_all(folder).map_err(|e| format!("cannot be made: {e}"))?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err("has no such widget".into()),
        Err(e) => return Err(format!("cannot be read: {e}")),
        Ok(m) if !m.is_dir() || m.file_type().is_symlink() => {
            return Err(format!("{FOLDER} is a link or a file, not a folder"));
        }
        Ok(_) => {}
    }
    let folder = fs::canonicalize(folder).map_err(|e| format!("cannot be read: {e}"))?;
    folder
        .parent()
        .map(Path::to_owned)
        .ok_or_else(|| "has no settings folder".to_owned())
}

/// A file of the player's, never through a link, within the size cap.
fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => {
            return Err("is a link; links are not followed".into());
        }
        Ok(m) if m.len() > format3::MAX_FILE_BYTES => {
            return Err(format!(
                "is larger than {} MiB",
                format3::MAX_FILE_BYTES >> 20
            ));
        }
        Ok(_) => {}
        Err(_) => return Err("has no such widget".into()),
    }
    fs::read(path).map_err(|e| format!("cannot be read: {e}"))
}

fn copy_name(name: &str) -> String {
    const SUFFIX: &str = " copy";
    let head: String = name.chars().take(MAX_NAME - SUFFIX.len()).collect();
    format!("{}{SUFFIX}", head.trim_end())
}

fn copy_widget(
    folder: Option<&Path>,
    loaded: &Loaded,
    from: &str,
    to: &str,
) -> Result<String, Problems> {
    let fail = |reason: String| vec![(String::new(), reason)];
    if !is_plain_id(to) {
        return Err(fail(
            "the new id must be 1 to 40 lower-case letters, digits and dashes".into(),
        ));
    }
    if loaded.v3.widget(to).is_some() {
        return Err(fail(format!("\"{to}\" is a widget already")));
    }
    let Some(w) = loaded.v3.widget(from) else {
        return Err(fail(format!("\"{from}\" is not a widget that loaded")));
    };
    let mut copy = widget_json(loaded, from);
    if let Value::Object(obj) = &mut copy {
        obj.insert("name".into(), Value::from(copy_name(&w.name)));
    }
    let mut widgets = Map::new();
    widgets.insert(to.to_owned(), copy);
    let file = json!({ "format": format3::FORMAT, "widgets": widgets });
    let text = pretty(&file);
    let root = player_root(folder, true).map_err(fail)?;
    let rel = shown_file(to);
    if fs::symlink_metadata(root.join(&rel)).is_ok() {
        return Err(fail(format!("{rel} is there already")));
    }
    install(&loaded.shipped3, &root, &rel, text.as_bytes())?;
    Ok(text)
}

/// Writes `rel` under `root` with a temporary name, loads every layer with it in place of the
/// file, and only then renames it over the file.
fn install(
    shipped: &[format3::File],
    root: &Path,
    rel: &str,
    bytes: &[u8],
) -> Result<(), Problems> {
    let n = TEMP.fetch_add(1, Ordering::Relaxed);
    let target = root.join(rel);
    let dir = target.parent().unwrap_or(root).to_owned();
    fs::create_dir_all(&dir).map_err(|e| vec![(String::new(), format!("cannot be made: {e}"))])?;
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let temp = dir.join(format!(".{name}.{}-{n}.tmp", std::process::id()));
    let checked = write_new(&temp, bytes).and_then(|()| {
        let back = read_file(&temp).map_err(|r| vec![(String::new(), r)])?;
        let problems = refusals(shipped, root, rel, back);
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    });
    let done = checked.and_then(|()| {
        fs::rename(&temp, &target)
            .map_err(|e| vec![(String::new(), format!("cannot be written: {e}"))])
    });
    if done.is_err() {
        let _ = fs::remove_file(&temp);
    }
    done
}

/// What the load refuses in `rel` with `bytes` in its place.
fn refusals(shipped: &[format3::File], root: &Path, rel: &str, bytes: Vec<u8>) -> Problems {
    let mut early = Vec::new();
    let mut player: Vec<format3::File> = format3::player_files(root, &mut early)
        .into_iter()
        .filter(|f| f.rel != rel)
        .collect();
    player.push(format3::File {
        rel: rel.to_owned(),
        bytes,
    });
    let loaded = format3::load(shipped, &player);
    loaded
        .report
        .iter()
        .filter(|f| f.level == Level::Refused && f.file == rel)
        .map(|f| (f.widget.clone(), f.line()))
        .collect()
}

/// A new file, never one already there (a link put in its place included).
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Problems> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .map_err(|e| vec![(String::new(), format!("{name} cannot be written: {e}"))])
}

#[cfg(test)]
mod tests;
