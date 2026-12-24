//! The shipped catalog and widget files, read from `shipped/` beside the running exe at start and
//! on every Reload. The exe keeps an embedded copy of each, used when the file is missing; a file
//! that is there but cannot be read keeps the version it had at the last load. Nothing here checks
//! a fingerprint: that the shipped files match the repo is checked by the release build
//! (tools/ship-files.sh), and the safety rules stay in code whatever the files say.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

/// A shipped file: where it sits under `shipped/`, and the copy built into the exe.
#[derive(Debug, Clone, Copy)]
pub struct Embedded {
    pub rel: &'static str,
    pub text: &'static str,
}

/// Format 3's actions.json: the actions, and the data (values, states and lists) the core reads.
pub const ACTIONS: Embedded = Embedded {
    rel: "format3/actions.json",
    text: include_str!("../../../pages/format3/actions.json"),
};
pub const ACTION_NAMES: Embedded = Embedded {
    rel: "catalog/action_names.json",
    text: include_str!("engine/action_names.json"),
};
pub const GROUPS: Embedded = Embedded {
    rel: "catalog/groups.json",
    text: include_str!("groups.json"),
};

/// The shipped catalog folder's files. The format 3 files (actions.json among them) are the
/// service's to count.
pub const CATALOG: [Embedded; 2] = [ACTION_NAMES, GROUPS];

/// The most read from one shipped file.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

static FOLDER: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("shipped"))
});

/// `shipped/` beside the running exe, where the exe's path is known.
pub fn folder() -> Option<&'static Path> {
    FOLDER.as_deref()
}

/// A file's bytes: `None` when it is not there, an error when it is there but cannot be read or is
/// larger than [`MAX_BYTES`].
pub fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("is larger than {MAX_BYTES} bytes"));
    }
    Ok(Some(bytes))
}

/// What stood in for a shipped file beside the exe that was there but did not load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoodIn {
    /// The version this file had at the last load, so a mistake made while the app runs keeps
    /// what was working.
    LastGood,
    BuiltIn,
}

impl StoodIn {
    pub fn words(self) -> &'static str {
        match self {
            Self::LastGood => "the last good version is in use",
            Self::BuiltIn => "the copy built into Hardpoint is in use",
        }
    }
}

/// A shipped file beside the exe that was there but not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fallback {
    /// As the player finds it: "shipped/format3/actions.json".
    pub file: String,
    /// Where in the file, as "line 3, column 5"; empty for the file as a whole.
    pub place: String,
    pub reason: String,
    pub stood_in: StoodIn,
}

/// `what` is the file's fault; serde's " at line N column M" in `detail` becomes the place.
fn fallback(rel: &str, what: &str, detail: &str, stood_in: StoodIn) -> Fallback {
    eprintln!(
        "hardpoint: shipped/{rel} {what} ({detail}); {}",
        stood_in.words()
    );
    let (detail, place) = split_place(detail);
    Fallback {
        file: format!("shipped/{rel}"),
        place,
        reason: format!("{what}: {detail}"),
        stood_in,
    }
}

fn split_place(detail: &str) -> (&str, String) {
    let place = detail.rsplit_once(" at line ").and_then(|(head, tail)| {
        let (line, column) = tail.split_once(" column ")?;
        let (line, column): (u64, u64) = (line.parse().ok()?, column.parse().ok()?);
        Some((head, format!("line {line}, column {column}")))
    });
    place.unwrap_or((detail, String::new()))
}

/// `shipped/<rel>` in `folder`, parsed; the embedded text parsed when the file is not there. A
/// file that is there but does not read or parse gives `last` (what it gave at the last load)
/// where there is one, else the embedded copy, which must parse, and is listed in `fallbacks`.
pub fn load_from<T>(
    folder: Option<&Path>,
    Embedded {
        rel,
        text: embedded,
    }: Embedded,
    parse: impl Fn(&str) -> Result<T, String>,
    last: Option<T>,
    fallbacks: &mut Vec<Fallback>,
) -> T {
    let built_in =
        || parse(embedded).unwrap_or_else(|e| panic!("the built-in {rel} does not read: {e}"));
    let Some(folder) = folder else {
        return built_in();
    };
    let from_file = read(&folder.join(rel)).and_then(|bytes| {
        let Some(bytes) = bytes else { return Ok(None) };
        let text = String::from_utf8(bytes).map_err(|_| "is not UTF-8".to_owned())?;
        parse(&text).map(Some)
    });
    match from_file {
        Ok(Some(value)) => value,
        Ok(None) => built_in(),
        Err(reason) => {
            let stood_in = if last.is_some() {
                StoodIn::LastGood
            } else {
                StoodIn::BuiltIn
            };
            fallbacks.push(fallback(rel, "does not read", &reason, stood_in));
            last.unwrap_or_else(built_in)
        }
    }
}

/// One folder's shipped files, as (name, bytes), in name order.
pub type Files = Vec<(String, Arc<[u8]>)>;

/// The embedded `*.json` files of one folder, by name, each replaced by `shipped/<dir>/<name>`
/// where that is there and is JSON; any other `*.json` file there is added. A file there that
/// is not JSON keeps its bytes from `last` where it had some, else its embedded copy (none for an
/// added file), and is listed in `fallbacks`. In name order.
pub fn json_files(
    folder: Option<&Path>,
    dir: &str,
    embedded: Vec<(String, &'static [u8])>,
    last: Option<&Files>,
    fallbacks: &mut Vec<Fallback>,
) -> Files {
    let mut files: Files = embedded
        .into_iter()
        .map(|(name, bytes)| (name, Arc::from(bytes)))
        .collect();
    if let Some(folder) = folder {
        add_beside(&mut files, folder, dir, last, fallbacks);
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

fn add_beside(
    files: &mut Files,
    folder: &Path,
    dir: &str,
    last: Option<&Files>,
    fallbacks: &mut Vec<Fallback>,
) {
    let Ok(entries) = std::fs::read_dir(folder.join(dir)) else {
        return;
    };
    let names = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".json"));
    for name in names {
        let rel = format!("{dir}/{name}");
        let read = match read(&folder.join(&rel)) {
            Ok(None) => continue,
            Ok(Some(bytes)) => serde_json::from_slice::<serde_json::Value>(&bytes)
                .map(|_| bytes)
                .map_err(|e| ("is not JSON", e.to_string())),
            Err(reason) => Err(("does not read", reason)),
        };
        let bytes: Arc<[u8]> = match read {
            Ok(bytes) => bytes.into(),
            Err((what, detail)) => {
                let kept = last.and_then(|l| l.iter().find(|(n, _)| *n == name));
                let stood_in = if kept.is_some() {
                    StoodIn::LastGood
                } else {
                    StoodIn::BuiltIn
                };
                fallbacks.push(fallback(&rel, what, &detail, stood_in));
                match kept {
                    Some((_, bytes)) => Arc::clone(bytes),
                    None => continue,
                }
            }
        };
        match files.iter_mut().find(|(n, _)| *n == name) {
            Some((_, slot)) => *slot = bytes,
            None => files.push((name, bytes)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: Embedded = Embedded {
        rel: "catalog/n.json",
        text: "1",
    };

    fn parse_number(text: &str) -> Result<u32, String> {
        text.trim()
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string())
    }

    #[test]
    fn the_embedded_catalog_is_the_repo_files_and_the_ship_list_names_each() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let list = std::fs::read_to_string(root.join("tools/shipped-files.txt")).unwrap();
        let listed: Vec<(&str, &str)> = list
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once(char::is_whitespace))
            .map(|(repo, rel)| (repo, rel.trim()))
            .collect();
        for file in CATALOG {
            let (repo, _) = listed
                .iter()
                .find(|(_, rel)| *rel == file.rel)
                .unwrap_or_else(|| panic!("tools/shipped-files.txt does not list {}", file.rel));
            let on_disk = std::fs::read_to_string(root.join(repo)).unwrap();
            assert_eq!(
                on_disk, file.text,
                "{repo} differs from the copy in the exe"
            );
        }
        let catalog_lines = listed.iter().filter(|(_, rel)| rel.starts_with("catalog/"));
        assert_eq!(catalog_lines.count(), CATALOG.len());
        assert!(listed.contains(&("pages/format3/*.json", "format3/")));
        let actions = std::fs::read_to_string(root.join("pages/format3/actions.json")).unwrap();
        assert_eq!(
            actions, ACTIONS.text,
            "pages/format3/actions.json differs from the exe's"
        );
    }

    fn temp_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hp-shipped-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("catalog")).unwrap();
        dir
    }

    fn load(dir: Option<&Path>, last: Option<u32>) -> (u32, Vec<Fallback>) {
        let mut fallbacks = Vec::new();
        let n = load_from(dir, N, parse_number, last, &mut fallbacks);
        (n, fallbacks)
    }

    #[test]
    fn a_file_beside_the_exe_is_used() {
        let dir = temp_folder("used");
        std::fs::write(dir.join("catalog/n.json"), "7").unwrap();
        assert_eq!(load(Some(&dir), None), (7, vec![]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_file_gives_the_embedded_copy_even_after_a_good_one() {
        let dir = temp_folder("missing");
        assert_eq!(load(Some(&dir), None), (1, vec![]));
        assert_eq!(load(Some(&dir), Some(7)), (1, vec![]));
        assert_eq!(load(None, None), (1, vec![]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_does_not_parse_gives_the_embedded_copy_at_start() {
        let dir = temp_folder("bad");
        std::fs::write(dir.join("catalog/n.json"), "seven").unwrap();
        assert_eq!(load(Some(&dir), None).0, 1);
        std::fs::write(dir.join("catalog/n.json"), [0xff, 0xfe]).unwrap();
        let (n, fell) = load(Some(&dir), None);
        assert_eq!((n, fell[0].stood_in), (1, StoodIn::BuiltIn));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_mistake_made_while_the_app_runs_keeps_the_last_good_version() {
        let dir = temp_folder("last-good");
        std::fs::write(dir.join("catalog/n.json"), "seven").unwrap();
        let (n, fell) = load(Some(&dir), Some(7));
        assert_eq!(n, 7);
        assert_eq!(fell.len(), 1);
        assert_eq!(fell[0].stood_in, StoodIn::LastGood);
        assert_eq!(fell[0].file, "shipped/catalog/n.json");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_fallback_is_listed_with_its_file_place_and_reason() {
        const F: Embedded = Embedded {
            rel: "catalog/fallback.json",
            text: "[1]",
        };
        let dir = temp_folder("listed");
        std::fs::write(dir.join("catalog/fallback.json"), "[1,]").unwrap();
        let parse = |text: &str| {
            serde_json::from_str::<Vec<u32>>(text)
                .map(|v| v.len() as u32)
                .map_err(|e| e.to_string())
        };
        let mut listed = Vec::new();
        assert_eq!(load_from(Some(&dir), F, parse, None, &mut listed), 1);
        assert_eq!(
            listed,
            [Fallback {
                file: "shipped/catalog/fallback.json".into(),
                place: "line 1, column 4".into(),
                reason: "does not read: trailing comma".into(),
                stood_in: StoodIn::BuiltIn,
            }]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_over_the_cap_gives_the_embedded_copy() {
        let dir = temp_folder("big");
        let big = format!("7{}", " ".repeat(MAX_BYTES as usize));
        std::fs::write(dir.join("catalog/n.json"), big).unwrap();
        assert_eq!(load(Some(&dir), None).0, 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn widget_files_beside_the_exe_replace_by_name_and_add() {
        let dir = temp_folder("widgets");
        let widgets = dir.join("widgets");
        std::fs::create_dir_all(&widgets).unwrap();
        std::fs::write(widgets.join("a.json"), "{\"a\":2}").unwrap();
        std::fs::write(widgets.join("b.json"), "not json").unwrap();
        std::fs::write(widgets.join("extra.json"), "{}").unwrap();
        std::fs::write(widgets.join("notes.txt"), "{}").unwrap();
        let embedded = vec![
            ("b.json".to_owned(), &b"{\"b\":1}"[..]),
            ("a.json".to_owned(), &b"{\"a\":1}"[..]),
        ];
        let mut fell = Vec::new();
        let files = json_files(Some(&dir), "widgets", embedded.clone(), None, &mut fell);
        let got: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (n.as_str(), &**b)).collect();
        assert_eq!(
            got,
            [
                ("a.json", &b"{\"a\":2}"[..]),
                ("b.json", &b"{\"b\":1}"[..]),
                ("extra.json", &b"{}"[..]),
            ]
        );
        assert_eq!(fell.len(), 1);
        assert_eq!(fell[0].stood_in, StoodIn::BuiltIn);
        let bare = json_files(None, "widgets", embedded.clone(), None, &mut fell);
        assert_eq!(bare.len(), 2);

        // Broken while the app runs: the bytes the last load had stay, also for an added file.
        std::fs::write(widgets.join("a.json"), "{\"a\":").unwrap();
        std::fs::write(widgets.join("extra.json"), "{").unwrap();
        let mut fell = Vec::new();
        let again = json_files(Some(&dir), "widgets", embedded, Some(&files), &mut fell);
        assert_eq!(again, files);
        assert_eq!(fell.len(), 3, "b.json is still not JSON");
        assert!(fell.iter().all(|f| f.stood_in == StoodIn::LastGood));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
