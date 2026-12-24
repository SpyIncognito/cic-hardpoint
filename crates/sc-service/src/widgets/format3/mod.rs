//! Widget format 3 (docs/widget-format-v3.md): four layers, each a JSON file, with links one way
//! only. Themes hold the fonts and colours; actions.json holds the game actions (with `hold` and
//! `inSeat`) and the data the game reports; types.json holds the drawings and the types (states,
//! controls, slots and text boxes); widgets/*.json hold the widgets, which offer types and assign
//! each state that takes an action.
//!
//! The shipped files load first, then the player's own, merged by id: a new id adds, a shipped
//! type, widget or theme id is refused, and an action or data entry may be overridden key by key
//! (decision E). Everything a load finds wrong is in its report, named by file, widget, type,
//! control and state.

mod layers;
mod model;
mod resolve;
mod slot;

#[cfg(test)]
mod tests;

use std::path::Path;

use serde::Serialize;

pub use layers::{Entry, Layers, Owned, RetireRow};
pub use model::model;
pub use resolve::{
    Assigned, Choice, Control, Resolved, StateSend, Step, Widget, may_send, readable_action,
};
pub use slot::{Slot, SlotPosition};

use super::Source;

pub const FORMAT: u64 = 3;
/// The folder under pages/ (and under shipped/ beside the exe) holding the shipped files.
pub const SHIPPED_FOLDER: &str = "format3";
pub const THEMES_FILE: &str = "themes.json";
pub const ACTIONS_FILE: &str = "actions.json";
pub const TYPES_FILE: &str = "types.json";
pub const WIDGETS_FOLDER: &str = "widgets";
/// The shipped rows from format 2 look names to type choices, so saved boards open.
/// Format 1 and 2's widget file, one per widget folder.
const OLD_FILE: &str = "widget.json";
/// How a player converts a format 1 or 2 file.
pub const CONVERT: &str = "convert it with Python 3 and the script shipped beside hardpoint.exe: \
    python shipped/tools/convert-format3.py player \"<your Hardpoint folder>\", run in the folder \
    hardpoint.exe is in (Python 3 is free from python.org)";
pub const RETIRE_FILE: &str = "retire-types.json";
/// A press target, so never a state's name.
pub const NEXT: &str = "next";
/// Offers every other type that fits.
pub const STAR: &str = "*";
pub const MAIN: &str = "main";
/// A sequence type may take at most this many steps, as a saved sequence could.
pub const MAX_STEPS: usize = 20;
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// The data kinds a type may fit.
pub const KINDS: &[&str] = &[
    "number", "flag", "text", "state", "switch", "mode", "action", "list", "sequence", "panel",
];
/// What a player's actions.json may change on a shipped action or data entry.
pub const OVERRIDABLE: &[&str] = &["hold", "inSeat", "shareable", "label", "short", "category"];
/// The keys that repair a shipped entry after a game patch; an entry with one shows a mark.
pub const REPAIRS: &[&str] = &[
    "path",
    "on",
    "off",
    "toggle",
    "positions",
    "onWhen",
    "offWhen",
    "movingOnWhen",
    "movingOffWhen",
    "spooled",
    "fields",
];

/// How bad a line of the load report is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// The file, widget, type or choice is not used.
    Refused,
    /// It loads; the line says what was dropped, defaulted or guessed.
    Note,
}

/// One line of the load report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fault {
    pub level: Level,
    pub file: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub widget: String,
    #[serde(rename = "type", skip_serializing_if = "String::is_empty")]
    pub type_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub control: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub state: String,
    pub reason: String,
}

impl Fault {
    pub fn file(level: Level, file: &str, reason: impl Into<String>) -> Self {
        Self {
            level,
            file: file.to_owned(),
            widget: String::new(),
            type_id: String::new(),
            control: String::new(),
            state: String::new(),
            reason: reason.into(),
        }
    }

    /// As the report shows it: "x.shield_station: x-shield-station, control gimbals, state fire: …".
    pub fn line(&self) -> String {
        let mut at = Vec::new();
        if !self.type_id.is_empty() {
            at.push(self.type_id.clone());
        }
        if !self.control.is_empty() {
            at.push(format!("control {}", self.control));
        }
        if !self.state.is_empty() {
            at.push(format!("state {}", self.state));
        }
        let who = if self.widget.is_empty() {
            self.file.clone()
        } else {
            self.widget.clone()
        };
        if at.is_empty() {
            format!("{who}: {}", self.reason)
        } else {
            format!("{who}: {}: {}", at.join(", "), self.reason)
        }
    }
}

/// Where a fault is, inside one widget.
#[derive(Debug, Clone, Default)]
pub(crate) struct At {
    pub file: String,
    pub widget: String,
    pub type_id: String,
    pub control: String,
    pub state: String,
}

impl At {
    pub fn fault(&self, level: Level, reason: impl Into<String>) -> Fault {
        Fault {
            level,
            file: self.file.clone(),
            widget: self.widget.clone(),
            type_id: self.type_id.clone(),
            control: self.control.clone(),
            state: self.state.clone(),
            reason: reason.into(),
        }
    }

    pub fn of_type(&self, type_id: &str) -> Self {
        Self {
            type_id: type_id.to_owned(),
            control: String::new(),
            state: String::new(),
            ..self.clone()
        }
    }

    pub fn of_control(&self, control: &str) -> Self {
        Self {
            control: if control == MAIN {
                String::new()
            } else {
                control.to_owned()
            },
            state: String::new(),
            ..self.clone()
        }
    }

    pub fn of_state(&self, state: &str) -> Self {
        Self {
            state: state.to_owned(),
            ..self.clone()
        }
    }
}

/// One file as read: its name as the report gives it, and its bytes.
#[derive(Debug, Clone)]
pub struct File {
    /// "themes.json", "widgets/gear.json".
    pub rel: String,
    pub bytes: Vec<u8>,
}

/// A load of all four layers: what loaded, the widgets resolved, and the report.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loaded {
    pub layers: Layers,
    pub widgets: Vec<Widget>,
    pub report: Vec<Fault>,
    /// The files read, shipped and the player's.
    pub files_read: usize,
}

impl Loaded {
    pub fn widget(&self, id: &str) -> Option<&Widget> {
        self.widgets.iter().find(|w| w.id == id)
    }

    /// The type choice a board saved with format 2's `look` opens on: the choice of that id,
    /// else a retire row's, else none (the widget then opens on its default).
    pub fn board_choice(&self, widget: &str, look: &str) -> Option<&str> {
        let w = self.widget(widget)?;
        if let Some(c) = w.choice(look) {
            return Some(&c.id);
        }
        self.layers
            .retire
            .iter()
            .filter(|r| r.look == look)
            .filter(|r| {
                r.widget == widget
                    || (r.widget == "*" && r.data_kind.as_deref().is_none_or(|k| k == w.data_kind))
            })
            .find_map(|r| w.choice(&r.type_id).map(|c| c.id.as_str()))
    }

    pub fn refused(&self) -> impl Iterator<Item = &Fault> {
        self.report.iter().filter(|f| f.level == Level::Refused)
    }
}

/// The shipped files built into the exe, from pages/format3.
pub fn embedded() -> Vec<File> {
    let Some(dir) = crate::pages::PUBLIC.get_dir(SHIPPED_FOLDER) else {
        return Vec::new();
    };
    let mut out: Vec<File> = dir
        .files()
        .chain(
            dir.get_dir(format!("{SHIPPED_FOLDER}/{WIDGETS_FOLDER}"))
                .into_iter()
                .flat_map(|d| d.files()),
        )
        .filter_map(|f| {
            let rel = f.path().strip_prefix(SHIPPED_FOLDER).ok()?.to_str()?;
            rel.ends_with(".json").then(|| File {
                rel: rel.replace('\\', "/"),
                bytes: f.contents().to_vec(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

/// The player's own files under `root`: themes.json, actions.json, types.json and widgets/*.json.
pub fn player_files(root: &Path, report: &mut Vec<Fault>) -> Vec<File> {
    let mut out = Vec::new();
    let mut read = |rel: String, path: &Path| match read_capped(path) {
        Ok(Some(bytes)) => out.push(File { rel, bytes }),
        Ok(None) => {}
        Err(why) => report.push(Fault::file(Level::Refused, &rel, why)),
    };
    for name in [THEMES_FILE, ACTIONS_FILE, TYPES_FILE] {
        read(name.to_owned(), &root.join(name));
    }
    let dir = root.join(WIDGETS_FOLDER);
    let entries: Vec<std::fs::DirEntry> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    // Format 1 and 2 kept each widget in a folder of its own, with a widget.json.
    let mut old: Vec<String> = entries
        .iter()
        .filter(|e| e.path().join(OLD_FILE).is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    old.sort();
    let mut names: Vec<String> = entries
        .iter()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    for name in names {
        read(format!("{WIDGETS_FOLDER}/{name}"), &dir.join(&name));
    }
    for name in old {
        report.push(Fault::file(
            Level::Refused,
            &format!("{WIDGETS_FOLDER}/{name}/{OLD_FILE}"),
            format!("is a format 1 or 2 widget, which this Hardpoint does not read; {CONVERT}"),
        ));
    }
    out
}

fn read_capped(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(m) if m.file_type().is_symlink() => {
            return Err("is a link; links are not followed".to_owned());
        }
        Ok(m) if m.len() > MAX_FILE_BYTES => {
            return Err(format!("is larger than {} MiB", MAX_FILE_BYTES >> 20));
        }
        Ok(_) => {}
    }
    std::fs::read(path).map(Some).map_err(|e| e.to_string())
}

/// Loads the shipped files and then the player's, merges them by id and resolves every widget.
pub fn load(shipped: &[File], player: &[File]) -> Loaded {
    let mut report = Vec::new();
    let mut layers = Layers::default();
    for f in shipped {
        layers.add(f, Source::BuiltIn, &mut report);
    }
    for f in player {
        layers.add(f, Source::Player, &mut report);
    }
    layers.check_types(&mut report);
    let widgets = resolve::widgets(&layers, &mut report);
    Loaded {
        layers,
        widgets,
        report,
        files_read: shipped.len() + player.len(),
    }
}

/// The shipped files with a player's folder, as the service loads them.
pub fn load_folder(shipped: &[File], root: Option<&Path>) -> Loaded {
    let mut early = Vec::new();
    let player = root.map_or_else(Vec::new, |r| player_files(r, &mut early));
    let mut loaded = load(shipped, &player);
    early.append(&mut loaded.report);
    loaded.report = early;
    loaded
}
