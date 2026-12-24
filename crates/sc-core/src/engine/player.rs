//! The player's own catalog: the actions and data of their format 3 actions.json (beside
//! `widgets/`), and the catalog folder's groups and schema additions. An entry adds to the
//! built-in ones, relabels one, or reads one another way (decision E). What an entry may never do
//! is checked here, entry by entry: change a shipped id's kind, offer push-to-talk, or read
//! anything but telemetry. A value an entry adds is offered for sharing only with
//! `"shareable": true`; an action it adds holds when it sets its `"hold"`. A bad entry is left out
//! with its reason; a bad file never stops the others. The folder's format 1 values, actions and
//! states files are not read: the load report names them, with the way to convert them.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value};

use super::actions::{ActionEntry, is_excluded};
use super::catalog::ToggleDefOf;
use super::lists::ListDef;
use super::modes::{ModeDef, ModeView};
use super::overrides::{self, Override, READ_SIDE_OVERRIDES};
use crate::catalog::{Catalog, Shipped};
use crate::format3::Split;
use crate::groups::{self, Groups};
use crate::shipped::StoodIn;
use crate::state::{Freshness, StateModel, ValueDef, ValueEntry};
use crate::telemetry;
use sc_game::additions::{self, AdditionError, FieldAddition};

/// The folder's name in the settings folder.
pub const FOLDER: &str = "catalog";
pub const VALUES_FILE: &str = "values.json";
pub const ACTIONS_FILE: &str = "actions.json";
pub const STATES_FILE: &str = "states.json";
pub const SCHEMA_ADDITIONS_FILE: &str = "schema-additions.json";
/// The format 1 files format 3's actions.json takes the place of: named, never read.
pub const FORMAT_1_FILES: [&str; 3] = [VALUES_FILE, ACTIONS_FILE, STATES_FILE];
/// The player's format 3 file the actions and data come from, as the load report names it.
pub const FORMAT_3_FILE: &str = "actions.json";
/// How a player converts the folder's format 1 files.
pub const CONVERT: &str = "convert it with Python 3 and the script shipped beside hardpoint.exe: \
    python shipped/tools/convert-format3.py player \"<your Hardpoint folder>\", run in the folder \
    hardpoint.exe is in (Python 3 is free from python.org)";
/// The add list's headings: the player's own order and words over the shipped ones.
pub const GROUPS_FILE: &str = "groups.json";
/// Each file's size and entry caps.
pub const MAX_FILE_BYTES: u64 = 256 * 1024;
pub const MAX_ENTRIES: usize = 200;
const MAX_ID: usize = 64;
pub(super) const MAX_LABEL: usize = 40;
const MAX_SHORT: usize = 12;
const MAX_PATH: usize = 200;
const FORMAT: u64 = 1;

/// A player's toggle: the shipped shape.
pub type PlayerToggle = ToggleDefOf<String>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogError {
    /// `actions.json` or `catalog/groups.json`, say.
    pub file: String,
    /// Where in the file, e.g. `values[2]`; empty for the whole file.
    pub key: String,
    pub reason: String,
}

/// A label the player gave a built-in id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Relabel {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short: Option<String>,
    /// The add list's heading the player gave it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// What the player's files add, as last read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerCatalog {
    /// Added values.
    pub values: Vec<ValueDef>,
    /// Added actions, labels for known ones, and each one's hold option.
    pub actions: Vec<ActionEntry>,
    pub toggles: Vec<PlayerToggle>,
    pub modes: Vec<ModeDef>,
    /// Added lists, and shipped ones read another way, whole.
    pub lists: Vec<ListDef>,
    /// Built-in value, toggle and mode ids the player renamed.
    pub relabels: HashMap<String, Relabel>,
    /// Entries that change how a shipped id is read, listed apart from the errors.
    pub overrides: Vec<Override>,
    /// The fields `schema-additions.json` adds to the schema that may be added; installed when
    /// the catalog is (at start and on Reload).
    pub additions: Vec<FieldAddition>,
    /// What `groups.json` gives, over the shipped headings.
    pub groups: Groups,
    pub errors: Vec<CatalogError>,
}

impl PlayerCatalog {
    pub fn value(&self, id: &str) -> Option<&ValueDef> {
        self.values.iter().find(|v| v.id == id)
    }

    pub fn toggle(&self, id: &str) -> Option<&PlayerToggle> {
        self.toggles.iter().find(|t| t.id == id)
    }

    pub fn mode(&self, id: &str) -> Option<&ModeDef> {
        self.modes.iter().find(|m| m.id == id)
    }

    pub fn list(&self, id: &str) -> Option<&ListDef> {
        self.lists.iter().find(|l| l.id == id)
    }

    /// The label for an action the page lists, if the player gave one.
    pub fn action_label(&self, name: &str) -> Option<&str> {
        self.actions
            .iter()
            .find(|a| a.name == name)
            .and_then(|a| a.label.as_deref())
    }

    /// The support of every toggle and mode here, by id.
    pub fn support(&self, state: &StateModel) -> Vec<(String, Support)> {
        let toggles = self.toggles.iter().map(|t| (&t.id, t.support.as_deref()));
        let modes = self.modes.iter().map(|m| (&m.id, m.support.as_deref()));
        toggles
            .chain(modes)
            .map(|(id, path)| (id.clone(), support_of(state, path)))
            .collect()
    }
}

/// For a unit test: this thread reads the shipped catalog with `catalog` from now on.
#[cfg(any(test, feature = "test-support"))]
pub fn install_on_this_thread(catalog: PlayerCatalog) {
    crate::catalog::install_player_on_this_thread(catalog);
}

impl Catalog {
    /// A mode by id: a shipped mode, a shipped toggle as a mode of two positions (on and off),
    /// else the player's mode or toggle.
    pub fn find_mode(&self, id: &str) -> Option<ModeDef> {
        if let Some(m) = self.mode_by_id(id) {
            return Some(self.override_mode(id).unwrap_or(m).clone());
        }
        if let Some(t) = self.reading_toggle(id) {
            return Some(t.as_mode());
        }
        self.player
            .mode(id)
            .cloned()
            .or_else(|| self.player.toggle(id).map(ToggleDefOf::as_mode))
    }

    /// Every state a file's `mode` bind can name: the shipped modes, the shipped toggles as modes,
    /// then the player's modes and toggles.
    pub fn all_modes(&self) -> Vec<ModeDef> {
        let shipped = self
            .modes()
            .iter()
            .cloned()
            .chain(self.toggles().iter().map(ToggleDefOf::as_mode));
        let added = self.player.modes.iter().cloned();
        let added_toggles = self.player.toggles.iter().map(ToggleDefOf::as_mode);
        shipped.chain(added).chain(added_toggles).collect()
    }

    /// What a widget bound to a player's mode or toggle can show.
    pub fn view_player_mode(&self, state: &StateModel, id: &str) -> Option<ModeView> {
        if let Some(m) = self.player.mode(id) {
            return Some(self.view_mode_of(state, m));
        }
        self.player.toggle(id).map(|t| t.view_as_mode(state))
    }

    /// A value by id: a shipped one, else the player's.
    pub fn is_value(&self, id: &str) -> bool {
        self.value_def(id).is_some() || self.player.value(id).is_some()
    }
}

/// Whether this ship has what a player's state reads, by its `support` path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Support {
    Has,
    Lacks,
    /// Not shown either way yet: shown, never greyed.
    Unknown,
}

/// A support path reads `true` or a value for has, `false` for lacks; anything else, and a
/// state with no support path, is unknown. Only while in a vehicle with fresh data.
pub fn support_of(state: &StateModel, path: Option<&str>) -> Support {
    let Some(path) = path.filter(|_| state.in_vehicle()) else {
        return Support::Unknown;
    };
    let r = state.read(path, None);
    match r.value.filter(|_| r.freshness == Freshness::Fresh) {
        Some(Value::Bool(false)) => Support::Lacks,
        Some(Value::Null) | None => Support::Unknown,
        Some(Value::String(s)) if s.ends_with("_UNSPECIFIED") => Support::Unknown,
        Some(_) => Support::Has,
    }
}

/// Read the catalog folder in `settings`: its groups and schema additions. Nothing there is an
/// empty catalog. The actions and data come from the player's actions.json ([`from_format3`]).
pub fn load(settings: Option<&Path>) -> PlayerCatalog {
    let Some(dir) = settings.map(|s| s.join(FOLDER)) else {
        return PlayerCatalog::default();
    };
    let mut errors: Vec<CatalogError> = FORMAT_1_FILES
        .iter()
        .filter(|n| dir.join(n).is_file())
        .map(|name| CatalogError {
            file: shown(name),
            key: String::new(),
            reason: format!(
                "is a format 1 catalog file, which this Hardpoint does not read; {CONVERT}"
            ),
        })
        .collect();
    let mut read = |name: &str| match read_capped(&dir, name) {
        Ok(text) => text,
        Err(reason) => {
            errors.push(CatalogError {
                file: shown(name),
                key: String::new(),
                reason,
            });
            None
        }
    };
    let additions = read(SCHEMA_ADDITIONS_FILE);
    let groups = read(GROUPS_FILE);
    let mut catalog = PlayerCatalog::default();
    let (kept, refused) = parse_additions(additions.as_deref());
    errors.extend(refused.into_iter().map(|e| CatalogError {
        file: shown(SCHEMA_ADDITIONS_FILE),
        key: e.key,
        reason: e.reason,
    }));
    catalog.additions = kept;
    if let Some(text) = groups {
        let (kept, refused) = groups::parse(&text);
        catalog.groups = kept;
        errors.extend(refused.into_iter().map(|r| CatalogError {
            file: shown(GROUPS_FILE),
            key: r.key,
            reason: r.reason,
        }));
    }
    catalog.errors = errors;
    catalog
}

fn parse_additions(text: Option<&str>) -> (Vec<FieldAddition>, Vec<AdditionError>) {
    text.map(additions::parse_additions).unwrap_or_default()
}

/// Read `catalog/schema-additions.json` and add its fields to the schema, before anything decodes
/// a frame. A Reload installs them again with the rest of the catalog ([`install_additions`]).
pub fn install_schema_additions(settings: Option<&Path>) {
    let dir = settings.map(|s| s.join(FOLDER));
    let text = dir.and_then(|d| read_capped(&d, SCHEMA_ADDITIONS_FILE).ok().flatten());
    additions::install_additions(parse_additions(text.as_deref()).0);
}

/// The schema decodes the fields this catalog's `schema-additions.json` adds from now on.
pub fn install_additions(catalog: &PlayerCatalog) {
    additions::install_additions(catalog.additions.clone());
}

fn shown(name: &str) -> String {
    format!("{FOLDER}/{name}")
}

/// A file's text when it is there: a plain file (not a link) under the cap.
fn read_capped(dir: &Path, name: &str) -> Result<Option<String>, String> {
    let path = dir.join(name);
    let meta = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot be read: {e}")),
        Ok(m) => m,
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("is not a plain file; links are not followed".into());
    }
    let too_big = || format!("is larger than {} KiB", MAX_FILE_BYTES / 1024);
    if meta.len() > MAX_FILE_BYTES {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .and_then(|f| f.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("cannot be read: {e}"))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(too_big());
    }
    let text = String::from_utf8(bytes).map_err(|_| "is not UTF-8 text".to_owned())?;
    Ok(Some(text))
}

/// The player's actions and data from their format 3 actions.json, merged by id over the shipped
/// entries (a shipped entry the file changed comes whole), checked against `sh` as the format 1
/// files were. A value entry that no longer reads keeps its version in `last`. Faults name the
/// file and the entry, as `actions.json data.<id>`.
pub fn from_format3(sh: &Shipped, split: &Split, last: Option<&PlayerCatalog>) -> PlayerCatalog {
    let (values, actions, states) = (
        split.values_text(),
        split.actions_text(),
        split.states_text(),
    );
    let mut c = from_texts_with(
        sh,
        READ_SIDE_OVERRIDES,
        last,
        Some(&values),
        Some(&actions),
        Some(&states),
    );
    read_lists(sh, split, &mut c);
    for e in &mut c.errors {
        e.key = format3_key(split, &e.key);
        e.file = FORMAT_3_FILE.to_owned();
    }
    for o in &mut c.overrides {
        o.file = FORMAT_3_FILE.to_owned();
    }
    c.errors
        .extend(split.unplaced.iter().map(|(id, why)| CatalogError {
            file: FORMAT_3_FILE.to_owned(),
            key: format!("data.{id}"),
            reason: why.clone(),
        }));
    c
}

/// `values[3]` as the entry it is in actions.json, `data.<id>`.
fn format3_key(split: &Split, key: &str) -> String {
    let at = key.strip_suffix(']').and_then(|k| k.split_once('['));
    let found = at.and_then(|(list, i)| split.id_at(list, i.parse().ok()?));
    match (found, key) {
        (Some((layer, id)), _) => format!("{layer}.{id}"),
        (None, "actions") => "actions".to_owned(),
        (None, "") => String::new(),
        (None, _) => "data".to_owned(),
    }
}

/// A list the player adds, or a shipped one read another way (a path or its fields mended).
fn read_lists(sh: &Shipped, split: &Split, c: &mut PlayerCatalog) {
    for (i, raw) in split.lists.iter().enumerate() {
        let key = format!("lists[{i}]");
        let mut push = |reason: String| {
            c.errors.push(CatalogError {
                file: FORMAT_3_FILE.to_owned(),
                key: key.clone(),
                reason,
            });
        };
        if let Err(reason) = telemetry::check_entry(raw) {
            push(reason);
            continue;
        }
        let list: ListDef = match serde_json::from_value(raw.clone()) {
            Ok(l) => l,
            Err(e) => {
                push(e.to_string());
                continue;
            }
        };
        let checks = check_text("label", &list.label, MAX_LABEL)
            .and_then(|()| check_text("short", &list.short, MAX_SHORT))
            .and_then(|()| check_group(list.group.as_deref()))
            .and_then(|()| check_path(&list.path));
        if let Err(reason) = checks {
            push(reason);
            continue;
        }
        let shipped = sh.lists.iter().find(|l| l.id == list.id);
        if shipped.is_none() && !plain_id(&list.id) {
            push("id is lower-case letters, digits, _ and dots, up to 64 characters".into());
            continue;
        }
        if shipped.is_none() && (sh.value_def(&list.id).is_some() || sh.state_path(&list.path)) {
            push(format!("{} is a shipped id or state", list.id));
            continue;
        }
        if let Some(shipped) = shipped.filter(|s| **s != list) {
            c.overrides.push(overrides::list_override(shipped, &list));
        }
        c.lists.push(list);
    }
}

/// The catalog from the three files' texts (`None` for a file that is not there), checked
/// against the shipped catalog in use.
pub fn from_texts(
    values: Option<&str>,
    actions: Option<&str>,
    states: Option<&str>,
) -> PlayerCatalog {
    let sh = &crate::catalog::current().shipped;
    from_texts_with(sh, READ_SIDE_OVERRIDES, None, values, actions, states)
}

/// [`from_texts`] against `sh`, with read-side overrides of shipped ids on or off.
fn from_texts_with(
    sh: &Shipped,
    read_side: bool,
    last: Option<&PlayerCatalog>,
    values: Option<&str>,
    actions: Option<&str>,
    states: Option<&str>,
) -> PlayerCatalog {
    let mut c = PlayerCatalog::default();
    if let Some(text) = values {
        read_values(sh, text, &mut c, read_side, last);
    }
    if let Some(text) = actions {
        read_actions(sh, text, &mut c);
    }
    if let Some(text) = states {
        read_states(sh, text, &mut c, read_side);
    }
    c
}

struct Sink<'a> {
    file: &'static str,
    errors: &'a mut Vec<CatalogError>,
}

impl Sink<'_> {
    fn push(&mut self, key: impl Into<String>, reason: impl Into<String>) {
        self.errors.push(CatalogError {
            file: shown(self.file),
            key: key.into(),
            reason: reason.into(),
        });
    }
}

/// The file's list under `key`, after its format and caps are checked.
fn entries(
    text: &str,
    key: &str,
    allowed: &[&str],
    sink: &mut Sink,
) -> Option<(Map<String, Value>, Vec<Value>)> {
    let json: Value = match serde_json::from_str(text) {
        Ok(json) => json,
        Err(e) => {
            sink.push("", format!("is not JSON: {e}"));
            return None;
        }
    };
    let Value::Object(mut obj) = json else {
        sink.push("", "is not a JSON object");
        return None;
    };
    match obj.get("format").and_then(Value::as_u64) {
        Some(FORMAT) => {}
        Some(n) => {
            sink.push(
                "format",
                format!("format {n} is not one this version reads (format {FORMAT})"),
            );
            return None;
        }
        None => {
            sink.push("format", "is missing; these files say \"format\": 1");
            return None;
        }
    }
    for k in obj.keys().filter(|k| !allowed.contains(&k.as_str())) {
        sink.push(k.clone(), "is not a key of this file");
    }
    let list = match obj.remove(key) {
        None => Vec::new(),
        Some(Value::Array(list)) => list,
        Some(_) => {
            sink.push(key, "must be a list");
            return None;
        }
    };
    if list.len() > MAX_ENTRIES {
        sink.push(key, format!("has more than {MAX_ENTRIES} entries"));
        return None;
    }
    Some((obj, list))
}

pub(super) fn plain_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
}

/// What the app never reads: anything that names the player.
fn names_the_player(path: &str) -> bool {
    let personal = path.starts_with("actor.") || path.contains("player");
    path.split('.')
        .any(|p| p == "player_name" || (personal && p.contains("name")))
}

pub(super) fn check_path(path: &str) -> Result<(), String> {
    if path.len() > MAX_PATH {
        return Err(format!("{path} is longer than {MAX_PATH} characters"));
    }
    telemetry::check_path(path)?;
    if names_the_player(path) {
        return Err(format!("{path} would name the player; it is never read"));
    }
    Ok(())
}

fn plain_action(name: &str) -> bool {
    (1..=100).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Labels: plain text the page shows, never markup.
pub(super) fn check_text(what: &str, text: &str, max: usize) -> Result<(), String> {
    if text.chars().count() > max {
        return Err(format!("{what} must be at most {max} characters"));
    }
    if text.contains(['<', '>']) {
        return Err(format!("{what} must be plain text (no < or >)"));
    }
    Ok(())
}

fn check_group(group: Option<&str>) -> Result<(), String> {
    group.map_or(Ok(()), |g| {
        groups::check_heading(g).map_err(|e| format!("group: {e}"))
    })
}

/// The reason a value entry is refused, after its version in `last`, where there is one, is
/// kept in its place.
fn keep_last(
    values: &mut Vec<ValueDef>,
    relabels: &mut HashMap<String, Relabel>,
    last: Option<&PlayerCatalog>,
    id: &str,
    reason: String,
) -> String {
    let Some(last) = last else {
        return reason;
    };
    if let Some(def) = last.value(id) {
        values.push(def.clone());
    } else if let Some(relabel) = last.relabels.get(id) {
        relabels.insert(id.to_owned(), relabel.clone());
    } else {
        return reason;
    }
    format!("{reason}; {}", StoodIn::LastGood.words())
}

fn read_values(
    sh: &Shipped,
    text: &str,
    c: &mut PlayerCatalog,
    read_side: bool,
    last: Option<&PlayerCatalog>,
) {
    let mut sink = Sink {
        file: VALUES_FILE,
        errors: &mut c.errors,
    };
    let Some((obj, list)) = entries(
        text,
        "values",
        &["format", "enumTexts", "values"],
        &mut sink,
    ) else {
        return;
    };
    let tables = match obj.get("enumTexts") {
        None => Map::new(),
        Some(Value::Object(t)) => t.clone(),
        Some(_) => {
            sink.push("enumTexts", "must be an object of tables");
            return;
        }
    };
    let mut seen = HashSet::new();
    for (i, raw) in list.into_iter().enumerate() {
        let key = format!("values[{i}]");
        if let Err(reason) = telemetry::check_entry(&raw) {
            sink.push(key, reason);
            continue;
        }
        let entry: ValueEntry = match serde_json::from_value(raw) {
            Ok(e) => e,
            Err(e) => {
                sink.push(key, e.to_string());
                continue;
            }
        };
        let wrote_shareable = entry.shareable;
        let wrote_in_seat = entry.in_seat;
        let id = entry.id.clone();
        let mut def = match entry.into_def(&tables) {
            Ok(d) => d,
            Err(reason) => {
                let reason = if seen.insert(id.clone()) {
                    keep_last(&mut c.values, &mut c.relabels, last, &id, reason)
                } else {
                    reason
                };
                sink.push(key, reason);
                continue;
            }
        };
        let checks = check_text("label", &def.label, MAX_LABEL)
            .and_then(|()| check_text("short", &def.short, MAX_SHORT))
            .and_then(|()| check_group(def.group.as_deref()));
        if let Err(reason) = checks {
            sink.push(key, reason);
            continue;
        }
        if !seen.insert(def.id.clone()) {
            sink.push(key, format!("{} is listed twice", def.id));
            continue;
        }
        if let Some(shipped) = sh.value_def(&def.id).filter(|_| wrote_in_seat.is_none()) {
            def.in_seat = shipped.in_seat;
        }
        if let Some(shipped) = sh.value_def(&def.id) {
            let file = shown(VALUES_FILE);
            let kept = match relabel_value(shipped, &def, wrote_shareable) {
                Ok(relabel) => {
                    let same_group = def.group.is_none() || def.group == shipped.group;
                    if read_side
                        && def.label == shipped.label
                        && def.short == shipped.short
                        && same_group
                    {
                        c.overrides.push(overrides::moot(&def.id, &file));
                    }
                    Ok(relabel)
                }
                Err(reason) if !read_side => Err(reason),
                Err(_) => overrides::check_value(&file, shipped, &def).map(|o| {
                    c.overrides.push(o);
                    Relabel {
                        label: def.label.clone(),
                        short: Some(def.short.clone()),
                        group: def.group.clone(),
                    }
                }),
            };
            match kept {
                Ok(relabel) => {
                    c.relabels.insert(def.id.clone(), relabel);
                }
                Err(reason) => sink.push(key, reason),
            }
            continue;
        }
        if !plain_id(&def.id) {
            sink.push(
                key,
                "id is lower-case letters, digits, _ and dots, up to 64 characters",
            );
            continue;
        }
        if let Err(reason) = check_path(&def.path) {
            sink.push(key, reason);
            continue;
        }
        c.values.push(def);
    }
}

/// A shipped value may be renamed, nothing else; a rename keeps the shipped `shareable` unless
/// the file writes another.
fn relabel_value(
    shipped: &ValueDef,
    given: &ValueDef,
    wrote_shareable: Option<bool>,
) -> Result<Relabel, String> {
    let same = ValueDef {
        label: shipped.label.clone(),
        short: shipped.short.clone(),
        shareable: wrote_shareable.unwrap_or(shipped.shareable),
        group: shipped.group.clone(),
        ..given.clone()
    };
    if &same != shipped {
        return Err(format!(
            "{} is a shipped value; only its label and short may change, not its path, kind, reading or shareable",
            given.id
        ));
    }
    Ok(Relabel {
        label: given.label.clone(),
        short: Some(given.short.clone()),
        group: given.group.clone(),
    })
}

fn read_actions(sh: &Shipped, text: &str, c: &mut PlayerCatalog) {
    let mut sink = Sink {
        file: ACTIONS_FILE,
        errors: &mut c.errors,
    };
    let Some((_, list)) = entries(text, "actions", &["format", "actions"], &mut sink) else {
        return;
    };
    let mut seen = HashSet::new();
    for (i, raw) in list.into_iter().enumerate() {
        let key = format!("actions[{i}]");
        let entry: ActionEntry = match serde_json::from_value(raw) {
            Ok(e) => e,
            Err(e) => {
                sink.push(key, e.to_string());
                continue;
            }
        };
        if !plain_action(&entry.name) {
            sink.push(key, "name must be a game action's name");
            continue;
        }
        if is_excluded(&entry.name) {
            sink.push(key, "push-to-talk is the game's own; it is never offered");
            continue;
        }
        if entry.holdable {
            sink.push(key, "holdable comes from the game; a file cannot set it");
            continue;
        }
        if let Some(Err(reason)) = entry
            .label
            .as_deref()
            .map(|l| check_text("label", l, MAX_LABEL))
        {
            sink.push(key, reason);
            continue;
        }
        if let Err(reason) = check_group(entry.group.as_deref()) {
            sink.push(key, reason);
            continue;
        }
        if !seen.insert(entry.name.clone()) {
            sink.push(key, format!("{} is listed twice", entry.name));
            continue;
        }
        if let Some(shipped) = sh.game_action(&entry.name)
            && entry
                .category
                .as_ref()
                .is_some_and(|cat| *cat != shipped.category)
        {
            sink.push(
                key,
                format!(
                    "{} is a shipped action; only its label may change",
                    entry.name
                ),
            );
            continue;
        }
        c.actions.push(entry);
    }
}

fn read_states(sh: &Shipped, text: &str, c: &mut PlayerCatalog, read_side: bool) {
    let mut sink = Sink {
        file: STATES_FILE,
        errors: &mut c.errors,
    };
    let Some((mut obj, toggles)) =
        entries(text, "toggles", &["format", "toggles", "modes"], &mut sink)
    else {
        return;
    };
    let modes = match obj.remove("modes") {
        None => Vec::new(),
        Some(Value::Array(list)) if list.len() <= MAX_ENTRIES => list,
        Some(_) => {
            sink.push("modes", format!("must be a list of at most {MAX_ENTRIES}"));
            Vec::new()
        }
    };
    let mut seen = HashSet::new();
    for (i, raw) in toggles.into_iter().enumerate() {
        let key = format!("toggles[{i}]");
        if let Err(reason) = telemetry::check_entry(&raw) {
            sink.push(key, reason);
            continue;
        }
        let t: PlayerToggle = match serde_json::from_value(raw) {
            Ok(t) => t,
            Err(e) => {
                sink.push(key, e.to_string());
                continue;
            }
        };
        if !seen.insert(t.id.clone()) {
            sink.push(key, format!("{} is listed twice", t.id));
            continue;
        }
        match check_toggle(sh, &t, read_side) {
            Ok(Some(kept)) => {
                c.relabels.insert(t.id.clone(), kept.relabel);
                c.overrides.extend(kept.over);
            }
            Ok(None) => c.toggles.push(t),
            Err(reason) => sink.push(key, reason),
        }
    }
    for (i, raw) in modes.into_iter().enumerate() {
        let key = format!("modes[{i}]");
        if let Err(reason) = telemetry::check_entry(&raw) {
            sink.push(key, reason);
            continue;
        }
        let m: ModeDef = match serde_json::from_value(raw) {
            Ok(m) => m,
            Err(e) => {
                sink.push(key, e.to_string());
                continue;
            }
        };
        if !seen.insert(m.id.clone()) {
            sink.push(key, format!("{} is listed twice", m.id));
            continue;
        }
        match check_mode(sh, &m, read_side) {
            Ok(Some(kept)) => {
                c.relabels.insert(m.id.clone(), kept.relabel);
                c.overrides.extend(kept.over);
            }
            Ok(None) => c.modes.push(m),
            Err(reason) => sink.push(key, reason),
        }
    }
}

pub(super) fn check_actions<'a>(actions: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    for a in actions {
        if !plain_action(a) {
            return Err(format!("{a} is not a game action's name"));
        }
        if is_excluded(a) {
            return Err("push-to-talk is the game's own; it is never offered".into());
        }
    }
    Ok(())
}

/// A states entry with a shipped id: its names, and with `read_side`, how it is read.
struct Kept {
    relabel: Relabel,
    over: Option<Override>,
}

/// `Some` for a shipped toggle renamed (or with `read_side`, read another way), `None` for a new
/// one.
fn check_toggle(sh: &Shipped, t: &PlayerToggle, read_side: bool) -> Result<Option<Kept>, String> {
    check_text("label", &t.label, MAX_LABEL)?;
    check_text("short", &t.short, MAX_SHORT)?;
    check_group(t.group.as_deref())?;
    for word in t.on_label.iter().chain(&t.off_label) {
        check_text("a position's label", word, MAX_SHORT)?;
    }
    if let Some(shipped) = sh.toggle_by_id(&t.id) {
        let as_shipped = PlayerToggle {
            support: None,
            ..shipped.clone()
        };
        let same = PlayerToggle {
            label: as_shipped.label.clone(),
            short: as_shipped.short.clone(),
            group: as_shipped.group.clone(),
            on_label: t.on_label.clone().or_else(|| as_shipped.on_label.clone()),
            off_label: t.off_label.clone().or_else(|| as_shipped.off_label.clone()),
            in_seat: t.in_seat.or(as_shipped.in_seat),
            ..t.clone()
        };
        let renamed = t.label != shipped.label || t.short != shipped.short;
        let regrouped = t.group.is_some() && t.group != shipped.group;
        let over = if same == as_shipped {
            (read_side && !renamed && !regrouped)
                .then(|| overrides::moot(&t.id, &shown(STATES_FILE)))
        } else if read_side {
            Some(overrides::check_toggle(
                sh,
                &shown(STATES_FILE),
                &as_shipped,
                t,
            )?)
        } else {
            return Err(format!(
                "{} is a shipped toggle; only its label and short may change",
                t.id
            ));
        };
        let relabel = Relabel {
            label: t.label.clone(),
            short: Some(t.short.clone()),
            group: t.group.clone(),
        };
        return Ok(Some(Kept { relabel, over }));
    }
    if sh.mode_by_id(&t.id).is_some() || sh.value_def(&t.id).is_some() {
        return Err(format!("{} is a shipped id", t.id));
    }
    if !plain_id(&t.id) {
        return Err("id is lower-case letters, digits, _ and dots".into());
    }
    for path in [Some(&t.path), t.support.as_ref()].into_iter().flatten() {
        check_path(path)?;
    }
    if t.field.as_deref().is_some_and(|f| !plain_id(f)) {
        return Err("field is lower-case letters, digits and _".into());
    }
    if sh.state_path(&t.path) {
        return Err(format!(
            "{} is read by the app's own states; read it there",
            t.path
        ));
    }
    check_actions(t.actions())?;
    Ok(None)
}

/// `Some` for a shipped mode renamed (or with `read_side`, read another way), `None` for a new one.
fn check_mode(sh: &Shipped, m: &ModeDef, read_side: bool) -> Result<Option<Kept>, String> {
    check_text("label", &m.label, MAX_LABEL)?;
    check_group(m.group.as_deref())?;
    for p in &m.positions {
        check_text("a position's label", &p.label, MAX_SHORT)?;
    }
    if let Some(shipped) = sh.mode_by_id(&m.id) {
        let same = ModeDef {
            label: shipped.label.clone(),
            shareable: shipped.shareable,
            group: shipped.group.clone(),
            in_seat: m.in_seat.or(shipped.in_seat),
            ..m.clone()
        };
        let renamed = m.label != shipped.label;
        let regrouped = m.group.is_some() && m.group != shipped.group;
        let over = if &same == shipped {
            (read_side && !renamed && !regrouped)
                .then(|| overrides::moot(&m.id, &shown(STATES_FILE)))
        } else if read_side {
            Some(overrides::check_mode(sh, &shown(STATES_FILE), shipped, m)?)
        } else {
            return Err(format!(
                "{} is a shipped mode; only its label may change",
                m.id
            ));
        };
        let relabel = Relabel {
            label: m.label.clone(),
            short: None,
            group: m.group.clone(),
        };
        return Ok(Some(Kept { relabel, over }));
    }
    if sh.toggle_by_id(&m.id).is_some() || sh.value_def(&m.id).is_some() {
        return Err(format!("{} is a shipped id", m.id));
    }
    if !plain_id(&m.id) {
        return Err("id is lower-case letters, digits, _ and dots".into());
    }
    let paths = [Some(&m.path), m.spooled.as_ref(), m.support.as_ref()];
    for path in paths.into_iter().flatten() {
        check_path(path)?;
    }
    if sh.state_path(&m.path) {
        return Err(format!(
            "{} is read by the app's own states; read it there",
            m.path
        ));
    }
    if m.positions.is_empty() || m.positions.len() > 8 {
        return Err("a mode has 1 to 8 positions".into());
    }
    let mut names = HashSet::new();
    for p in &m.positions {
        if !plain_id(&p.name) || !names.insert(p.name.as_str()) {
            return Err(format!("position {} is not a plain, single name", p.name));
        }
    }
    check_actions(m.set_actions())?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::LazyLock;

    static BUILT_IN: LazyLock<Catalog> = LazyLock::new(Catalog::built_in);

    fn value_def(id: &str) -> Option<&'static ValueDef> {
        BUILT_IN.value_def(id)
    }

    fn toggle_by_id(id: &str) -> Option<&'static PlayerToggle> {
        BUILT_IN.toggle_by_id(id)
    }

    fn mode_by_id(id: &str) -> Option<&'static ModeDef> {
        BUILT_IN.mode_by_id(id)
    }

    fn reasons(c: &PlayerCatalog) -> Vec<String> {
        c.errors
            .iter()
            .map(|e| format!("{} {}: {}", e.file, e.key, e.reason))
            .collect()
    }

    fn values(list: Value) -> PlayerCatalog {
        values_with(READ_SIDE_OVERRIDES, list)
    }

    fn values_with(read_side: bool, list: Value) -> PlayerCatalog {
        let text = json!({ "format": 1, "values": list }).to_string();
        from_texts_with(&BUILT_IN.shipped, read_side, None, Some(&text), None, None)
    }

    fn actions(list: Value) -> PlayerCatalog {
        let text = json!({ "format": 1, "actions": list }).to_string();
        from_texts(None, Some(&text), None)
    }

    fn states(toggles: Value, modes: Value) -> PlayerCatalog {
        states_with(READ_SIDE_OVERRIDES, toggles, modes)
    }

    fn states_with(read_side: bool, toggles: Value, modes: Value) -> PlayerCatalog {
        let text = json!({ "format": 1, "toggles": toggles, "modes": modes }).to_string();
        from_texts_with(&BUILT_IN.shipped, read_side, None, None, None, Some(&text))
    }

    fn new_toggle() -> Value {
        json!({
            "id": "cabin_lights", "label": "Cabin lights", "short": "CABIN",
            "toggle": "v_cabin_lights_toggle", "on": "v_cabin_lights_on", "off": "v_cabin_lights_off",
            "path": "vehicle.state.cabin_lights", "onWhen": [true], "offWhen": [false],
            "support": "vehicle.state.cabin_lights_fitted"
        })
    }

    #[test]
    fn a_value_a_file_adds_is_not_shareable_unless_it_says_so_and_reads_like_a_built_in_one() {
        let c = values(json!([{
            "id": "ship.cabin_temp", "label": "Cabin temp", "short": "CAB",
            "kind": "number", "path": "vehicle.state.cabin_temperature", "vehicle": true, "unit": "C"
        }]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert!(!c.values[0].shareable);
        let mut state = StateModel::default();
        state.ingest(&json!({ "vehicle": { "state": { "cabin_temperature": 21.5 } } }));
        let view = crate::state::read_value_of(&state, &c.values[0]);
        assert_eq!((view.text.as_str(), view.unit), ("21.5 C", Some("C")));
    }

    #[test]
    fn a_value_a_file_adds_or_a_shipped_one_may_be_set_shareable() {
        let c = values(json!([
            { "id": "ship.extra", "label": "Extra", "short": "X", "kind": "number", "path": "vehicle.state.extra", "shareable": true },
            { "id": "actor.crime_stat", "label": "CrimeStat", "short": "CRIME", "kind": "number", "path": "actor.state.crime_stat", "fallback": 0, "integer": true, "shareable": true }
        ]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert!(c.values[0].shareable);
        assert_eq!(c.overrides[0].changed, ["shareable"]);
        assert!(!c.overrides[0].moved);
    }

    #[test]
    fn a_shipped_value_may_be_renamed_and_nothing_else() {
        let shipped = value_def("ship.speed").unwrap();
        let mut entry = json!({
            "id": "ship.speed", "label": "Airspeed", "short": "AS", "kind": "number",
            "path": shipped.path, "vehicle": true, "fallback": 0, "unit": "m/s"
        });
        let c = values(json!([entry.clone()]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert_eq!(c.relabels["ship.speed"].label, "Airspeed");
        assert!(c.values.is_empty());

        entry["path"] = json!("vehicle.state.flight.instruments.altitude");
        let moved = values_with(false, json!([entry.clone()]));
        entry["path"] = json!(shipped.path);
        entry["kind"] = json!("text");
        let rekinded = values_with(false, json!([entry]));
        for c in [moved, rekinded] {
            assert!(c.relabels.is_empty() && c.overrides.is_empty());
            assert!(
                reasons(&c)[0].contains("only its label and short may change"),
                "{:?}",
                reasons(&c)
            );
        }
    }

    #[test]
    fn with_read_side_overrides_on_a_shipped_value_may_move_and_be_read_another_way() {
        let shipped = value_def("ship.speed").unwrap();
        let mut entry = json!({
            "id": "ship.speed", "label": "Speed", "short": "SPD", "kind": "number",
            "path": "vehicle.state.flight.instruments.airspeed", "vehicle": true, "fallback": 0,
            "unit": "m/s"
        });
        let c = values_with(true, json!([entry.clone()]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        let o = &c.overrides[0];
        assert_eq!(
            (o.id.as_str(), o.changed.as_slice(), o.moved),
            ("ship.speed", &["path", "shareable"][..], true)
        );
        assert_eq!(o.file, "catalog/values.json");

        entry["path"] = json!(shipped.path);
        entry["kind"] = json!("text");
        let c = values_with(true, json!([entry.clone()]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert_eq!(
            (c.overrides[0].changed.as_slice(), c.overrides[0].moved),
            (&["kind", "shareable"][..], false)
        );

        // The older key reads as inSeat, which format 3 lets a player change.
        entry["kind"] = json!("number");
        entry["vehicle"] = json!(!shipped.in_seat);
        let c = values_with(true, json!([entry]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert!(c.overrides[0].changed.contains(&"inSeat"));
    }

    #[test]
    fn an_entry_that_names_a_log_a_file_or_another_source_is_refused_with_its_file() {
        let v = values(json!([{ "id": "ship.kills", "label": "Kills", "short": "K",
            "kind": "number", "path": "vehicle.state.kills", "log": "Game.log" }]));
        let s = states(
            json!([{ "id": "cabin", "label": "Cabin", "short": "CAB", "toggle": "v_cabin",
                "path": "vehicle.state.cabin", "onWhen": [true], "offWhen": [false],
                "file": "C:\\Games\\Game.log" }]),
            json!([{ "id": "seat", "label": "Seat", "path": "actor.state.seat_mode",
                "positions": [], "source": "log" }]),
        );
        assert!(v.values.is_empty() && s.toggles.is_empty() && s.modes.is_empty());
        let all = [reasons(&v), reasons(&s)].concat();
        let says = |file: &str, key: &str| {
            all.iter()
                .any(|r| r.contains(file) && r.contains(&format!("{key} is not a key here")))
        };
        assert!(says("values.json", "log"), "{all:?}");
        assert!(says("states.json", "file"), "{all:?}");
        assert!(says("states.json", "source"), "{all:?}");
        let moved = values(json!([{ "id": "ship.log", "label": "Log", "short": "L",
            "kind": "text", "path": "C:\\Games\\Game.log" }]));
        assert!(
            reasons(&moved)[0].contains("is not a telemetry path"),
            "{:?}",
            reasons(&moved)
        );
        let capitals = values(
            json!([{ "id": "ship.qt_fuel", "label": "QT fuel", "short": "QT",
            "kind": "text", "path": "vehicle.QuantumFuel.Level" }]),
        );
        assert!(reasons(&capitals).is_empty(), "{:?}", reasons(&capitals));
        assert_eq!(capitals.values.len(), 1);
    }

    #[test]
    fn a_path_into_a_root_the_game_adds_later_loads_and_shows_once_a_frame_carries_it() {
        let c = values(
            json!([{ "id": "ship2.new_thing", "label": "New", "short": "NEW",
            "kind": "number", "path": "ship2.new_thing", "integer": true }]),
        );
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        let mut state = StateModel::default();
        let read = |state: &StateModel| crate::state::read_value_of(state, &c.values[0]).text;
        assert_eq!(read(&state), crate::state::values::DASH);
        state.ingest(&json!({ "ship2": { "new_thing": 7 } }));
        assert_eq!(read(&state), "7");
    }

    #[test]
    fn nothing_that_names_the_player_is_read() {
        let c = values(json!([
            { "id": "me.handle", "label": "Me", "short": "ME", "kind": "text", "path": "actor.state.player_name" },
            { "id": "me.seat", "label": "Seat", "short": "S", "kind": "text", "path": "actor.state.seat_name" },
            { "id": "me.org", "label": "Org", "short": "O", "kind": "text", "path": "player.org.display_name" }
        ]));
        assert!(c.values.is_empty());
        assert_eq!(c.errors.len(), 3);
        assert!(
            c.errors
                .iter()
                .all(|e| e.reason.contains("would name the player")),
            "{:?}",
            reasons(&c)
        );
    }

    #[test]
    fn push_to_talk_is_never_offered_in_any_case_or_place() {
        let c = actions(
            json!([{ "name": "foip_pushtotalk" }, { "name": "FOIP_PushToTalk_Proximity" }]),
        );
        assert!(c.actions.is_empty());
        assert!(c.errors.iter().all(|e| e.reason.contains("push-to-talk")));
        let mut t = new_toggle();
        t["on"] = json!("foip_pushtotalk");
        let mode = json!({
            "id": "radio", "label": "Radio", "path": "vehicle.state.radio",
            "positions": [{ "name": "talk", "label": "TALK", "value": "ON", "set": "Foip_PushToTalk" }]
        });
        let c = states(json!([t]), json!([mode]));
        assert!(c.toggles.is_empty() && c.modes.is_empty());
        assert_eq!(c.errors.len(), 2, "{:?}", reasons(&c));
        assert!(c.errors.iter().all(|e| e.reason.contains("push-to-talk")));
    }

    #[test]
    fn an_action_file_cannot_set_confirm_or_say_holdable() {
        let c = actions(json!([
            { "name": "v_eject", "confirm": false },
            { "name": "v_eject", "reviewed": true },
            { "name": "v_new_thing", "holdable": true },
            { "name": "v_lights", "category": "weapons" },
            { "name": "v_new_thing", "label": "New thing" }
        ]));
        let all = reasons(&c).join("\n");
        assert!(all.contains("actions[0]: unknown field `confirm`"), "{all}");
        assert!(
            all.contains("actions[1]: unknown field `reviewed`"),
            "{all}"
        );
        assert!(
            all.contains("actions[2]: holdable comes from the game"),
            "{all}"
        );
        assert!(
            all.contains("actions[3]: v_lights is a shipped action"),
            "{all}"
        );
        assert_eq!(c.actions.len(), 1);
        assert_eq!(c.action_label("v_new_thing"), Some("New thing"));
        assert!(!BUILT_IN.is_reviewed("v_new_thing"));
        assert!(!BUILT_IN.default_hold("v_new_thing"));
    }

    #[test]
    fn a_player_file_that_says_hold_false_gives_an_action_set_to_hold_a_plain_press() {
        let c = actions(json!([
            { "name": "v_eject", "hold": false },
            { "name": "v_new_thing", "hold": true }
        ]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        let cat = BUILT_IN.with_player(c);
        assert!(!cat.default_hold("v_eject"));
        assert!(cat.default_hold("v_self_destruct") && cat.default_hold("v_new_thing"));
        let held = cat.hold_actions();
        assert!(!held.iter().any(|a| a == "v_eject"), "{held:?}");
        assert!(held.iter().any(|a| a == "v_new_thing"), "{held:?}");
    }

    #[test]
    fn an_action_set_to_hold_or_its_state_may_be_given_another_name_and_used_by_a_new_state() {
        // The hold is the implementor's to care about: a name is only a name.
        let c = actions(json!([
            { "name": "v_eject", "label": "Bail out" },
            { "name": "v_power_set_off", "label": "Power" }
        ]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert_eq!(c.action_label("v_eject"), Some("Bail out"));

        let locks = toggle_by_id("door_locks").unwrap();
        let as_shipped = json!({
            "id": "door_locks", "label": locks.label, "short": locks.short, "toggle": locks.toggle,
            "on": locks.on, "off": locks.off, "path": locks.path, "fallback": locks.fallback,
            "field": locks.field, "onWhen": locks.on_when, "offWhen": locks.off_when,
            "movingOnWhen": locks.moving_on_when, "movingOffWhen": locks.moving_off_when
        });
        let c = states(json!([as_shipped.clone()]), json!([]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        let mut renamed = as_shipped;
        renamed["label"] = json!("Lights");
        let c = states(json!([renamed]), json!([]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert_eq!(c.relabels["door_locks"].label, "Lights");

        let mut lights = new_toggle();
        lights["toggle"] = json!("v_eject");
        let c = states(json!([lights]), json!([]));
        assert!(
            c.errors.is_empty(),
            "no safety check on actions: {:?}",
            reasons(&c)
        );
        assert_eq!(c.toggles.len(), 1);
    }

    #[test]
    fn a_shipped_toggle_may_be_relabelled_moved_or_mended_and_master_mode_only_relabelled() {
        let gear = toggle_by_id("gear").unwrap();
        let renamed = json!({
            "id": "gear", "label": "Wheels", "short": "WHL", "toggle": gear.toggle, "on": gear.on, "off": gear.off,
            "path": gear.path, "onWhen": gear.on_when, "offWhen": gear.off_when,
            "movingOnWhen": gear.moving_on_when, "movingOffWhen": gear.moving_off_when
        });
        let mut rerouted = renamed.clone();
        rerouted["on"] = json!("v_eject");
        let mut repathed = renamed.clone();
        repathed["path"] = json!("vehicle.state.lights_enabled");
        let renamed_again = renamed.clone();
        let c = states(json!([renamed]), json!([]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert_eq!(c.relabels["gear"].label, "Wheels");
        for t in [rerouted.clone(), repathed.clone()] {
            let c = states_with(false, json!([t]), json!([]));
            assert!(c.relabels.is_empty() && c.toggles.is_empty() && c.overrides.is_empty());
            assert!(
                reasons(&c)[0]
                    .contains("gear is a shipped toggle; only its label and short may change")
            );
        }

        let mut master = serde_json::to_value(mode_by_id("master_mode").unwrap()).unwrap();
        master["positions"][0]["set"] = json!("v_eject");
        let c = states_with(false, json!([]), json!([master.clone()]));
        assert!(
            reasons(&c)[0].contains("master_mode is a shipped mode; only its label may change")
        );

        // With read-side overrides on, the path and actions may change; master mode still may not.
        let mut moved = renamed_again;
        moved["path"] = json!("vehicle.state.flight.state.landing_gear");
        let c = states_with(true, json!([moved]), json!([]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert_eq!(c.overrides[0].changed, ["path", "label", "short"]);
        let c = states_with(true, json!([repathed]), json!([]));
        assert!(
            reasons(&c)[0].contains("vehicle.state.lights_enabled is read by the app's own states"),
            "{:?}",
            reasons(&c)
        );
        // Decision E: a switch's actions may be mended; the hold is the new action's own.
        let c = states_with(true, json!([rerouted]), json!([]));
        assert!(c.errors.is_empty(), "{:?}", reasons(&c));
        assert!(c.overrides[0].changed.contains(&"on"));
        let mut master_moved = serde_json::to_value(mode_by_id("master_mode").unwrap()).unwrap();
        master_moved["path"] = json!("vehicle.state.master_mode.current");
        for m in [master, master_moved] {
            let c = states_with(true, json!([]), json!([m]));
            assert!(c.relabels.is_empty() && c.overrides.is_empty());
            assert!(
                reasons(&c)[0].contains("master_mode is a shipped mode; only its label may change"),
                "{:?}",
                reasons(&c)
            );
        }
    }

    #[test]
    fn an_added_state_may_not_read_a_shipped_path_or_reuse_a_shipped_id() {
        let mut on_gear = new_toggle();
        on_gear["path"] = json!("vehicle.state.flight.state.gear");
        let mut as_value = new_toggle();
        as_value["id"] = json!("ship.speed");
        let mode = json!({
            "id": "my_master", "label": "Mine", "path": "vehicle.state.master_mode.mode",
            "positions": [{ "name": "nav", "label": "NAV", "value": "VEHICLE_MASTER_MODE_NAV", "set": "v_master_mode_set_nav" }]
        });
        let c = states(json!([on_gear, as_value]), json!([mode]));
        assert!(c.toggles.is_empty() && c.modes.is_empty());
        let all = reasons(&c).join("\n");
        assert!(
            all.contains(
                "toggles[0]: vehicle.state.flight.state.gear is read by the app's own states"
            ),
            "{all}"
        );
        assert!(
            all.contains("toggles[1]: ship.speed is a shipped id"),
            "{all}"
        );
        assert!(
            all.contains(
                "modes[0]: vehicle.state.master_mode.mode is read by the app's own states"
            ),
            "{all}"
        );
    }

    #[test]
    fn support_is_unknown_until_the_ship_data_shows_has_or_lacks() {
        let mut state = StateModel::default();
        let path = Some("vehicle.state.cabin_lights_fitted");
        assert_eq!(support_of(&state, path), Support::Unknown);
        state.ingest(&json!({ "vehicle": { "state": { "name": "Ship" } } }));
        assert_eq!(support_of(&state, path), Support::Unknown);
        assert_eq!(support_of(&state, None), Support::Unknown);
        state.ingest(&json!({ "vehicle": { "state": { "cabin_lights_fitted": false } } }));
        assert_eq!(support_of(&state, path), Support::Lacks);
        state.ingest(&json!({ "vehicle": { "state": { "cabin_lights_fitted": true } } }));
        assert_eq!(support_of(&state, path), Support::Has);
    }

    #[test]
    fn a_bad_file_or_entry_never_stops_the_others() {
        let toggles =
            json!({ "format": 1, "toggles": [new_toggle(), { "id": "broken" }] }).to_string();
        let c = from_texts(
            Some("{ not json"),
            Some(r#"{ "format": 2, "actions": [] }"#),
            Some(&toggles),
        );
        let all = reasons(&c).join("\n");
        assert!(all.contains("catalog/values.json : is not JSON"), "{all}");
        assert!(
            all.contains("catalog/actions.json format: format 2 is not one this version reads"),
            "{all}"
        );
        assert!(
            all.contains("catalog/states.json toggles[1]: missing field"),
            "{all}"
        );
        assert_eq!(c.toggles.len(), 1);
        assert_eq!(c.toggles[0].id, "cabin_lights");
    }

    #[test]
    fn a_huge_file_or_list_is_refused_and_labels_are_plain_and_short() {
        let dir = std::env::temp_dir().join(format!("hp-catalog-{}", std::process::id()));
        let folder = dir.join(FOLDER);
        fs::create_dir_all(&folder).unwrap();
        let huge = format!(
            r#"{{ "format": 1, "order": [], "pad": "{}" }}"#,
            "x".repeat(MAX_FILE_BYTES as usize)
        );
        fs::write(folder.join(GROUPS_FILE), huge).unwrap();
        let c = load(Some(&dir));
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            reasons(&c),
            ["catalog/groups.json : is larger than 256 KiB"]
        );

        let entry = json!({ "name": "v_some_action" });
        let c = actions(Value::Array(vec![entry; MAX_ENTRIES + 1]));
        assert_eq!(
            reasons(&c),
            [format!(
                "catalog/actions.json actions: has more than {MAX_ENTRIES} entries"
            )]
        );

        let c = actions(json!([
            { "name": "v_a", "label": "<img src=x onerror=alert(1)>" },
            { "name": "v_b", "label": "x".repeat(MAX_LABEL + 1) }
        ]));
        assert!(c.actions.is_empty());
        assert!(reasons(&c)[0].contains("plain text"));
        assert!(reasons(&c)[1].contains("at most 40 characters"));
    }

    #[test]
    fn a_toggle_shows_as_a_mode_of_on_and_off() {
        let t: PlayerToggle = serde_json::from_value(new_toggle()).unwrap();
        let m = t.as_mode();
        assert_eq!(m.positions.len(), 2);
        assert_eq!(
            m.position("on").unwrap().set.as_deref(),
            Some("v_cabin_lights_on")
        );
        assert_eq!(
            m.position("off").unwrap().set.as_deref(),
            Some("v_cabin_lights_off")
        );
        assert_eq!(
            m.support.as_deref(),
            Some("vehicle.state.cabin_lights_fitted")
        );
    }
}
