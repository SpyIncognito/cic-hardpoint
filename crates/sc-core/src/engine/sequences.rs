//! Sequences: named lists of steps the engine runs one after another, and the store that keeps
//! the user's sequences in a JSON file the TypeScript store reads and writes too.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use tokio::sync::watch;

use super::catalog::{MASTER_MODE, MasterMode, holds_as_step};
use super::modes::ModeDef;
use crate::dates::utc_date;
use crate::js;
use crate::listeners::lock;

pub const MAX_PAUSE_S: f64 = 60.0;
pub const MAX_TIMEOUT_S: f64 = 60.0;
pub const MAX_STEPS: usize = 20;
/// In UTF-16 code units, as the TS counts `name.length`.
pub const MAX_NAME: usize = 40;
const MAX_ID: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnOff {
    On,
    Off,
}

impl OnOff {
    pub fn is_on(self) -> bool {
        self == Self::On
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

impl fmt::Display for OnOff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A master mode the game has a set action for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum TargetMode {
    Nav,
    Scm,
}

impl TargetMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nav => "NAV",
            Self::Scm => "SCM",
        }
    }
}

impl From<TargetMode> for MasterMode {
    fn from(mode: TargetMode) -> Self {
        match mode {
            TargetMode::Nav => MasterMode::Nav,
            TargetMode::Scm => MasterMode::Scm,
        }
    }
}

impl fmt::Display for TargetMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Step {
    /// Bring a toggle to a state; done when the game reports it (within `timeout_s`).
    Set {
        toggle: String,
        to: OnOff,
        #[serde(
            rename = "timeoutS",
            default,
            skip_serializing_if = "Option::is_none",
            serialize_with = "js_number_opt"
        )]
        timeout_s: Option<f64>,
    },
    /// Bring the master mode to NAV or SCM; done when the game reports it (within `timeout_s`).
    Mode {
        to: TargetMode,
        #[serde(
            rename = "timeoutS",
            default,
            skip_serializing_if = "Option::is_none",
            serialize_with = "js_number_opt"
        )]
        timeout_s: Option<f64>,
    },
    /// Fire a game action; done when the game accepts it.
    Action { action: String },
    /// Wait, e.g. for the ship to power up.
    Pause {
        #[serde(serialize_with = "js_number")]
        seconds: f64,
    },
    /// Bring a switch or mode to any of its positions by that position's own action; done when
    /// the game reports it. A sequence widget's set step, where `Set` and `Mode` do not fit.
    Position { data: String, position: String },
    /// A mode's next settable position after the one the game reports; done when it reports it.
    Next { data: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    pub id: String,
    pub name: String,
    /// Shipped with the plugin; can be edited and reset to its default, not removed for good.
    /// Kept as an option because the file tells absent from false.
    #[serde(rename = "builtIn", default, skip_serializing_if = "Option::is_none")]
    pub built_in: Option<bool>,
    pub steps: Vec<Step>,
}

impl Sequence {
    /// Whether its press works, and its status shows, only while in a ship's seat: when any
    /// step's action, switch or the master mode is so, in the catalog in use.
    pub fn in_seat(&self) -> bool {
        let cat = crate::catalog::current();
        self.steps.iter().any(|s| match s {
            Step::Action { action } => cat.action_in_seat(action),
            Step::Set { toggle, .. } => cat.reading_toggle(toggle).is_some_and(|t| t.seated()),
            Step::Mode { .. } => cat.mode_by_id("master_mode").is_some_and(ModeDef::seated),
            Step::Position { data, .. } | Step::Next { data } => {
                cat.reading_toggle(data).is_some_and(|t| t.seated())
                    || cat.find_mode(data).is_some_and(|m| m.seated())
            }
            Step::Pause { .. } => false,
        })
    }
}

/// Integral numbers are written without a fraction, as `JSON.stringify` writes them.
fn js_number<S: Serializer>(x: &f64, s: S) -> Result<S::Ok, S::Error> {
    const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
    if x.fract() == 0.0 && x.abs() <= MAX_SAFE {
        s.serialize_i64(*x as i64)
    } else {
        s.serialize_f64(*x)
    }
}

fn js_number_opt<S: Serializer>(x: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match x {
        Some(x) => js_number(x, s),
        None => s.serialize_none(),
    }
}

fn set(toggle: &str, to: OnOff) -> Step {
    Step::Set {
        toggle: toggle.to_owned(),
        to,
        timeout_s: None,
    }
}

fn mode(to: TargetMode) -> Step {
    Step::Mode {
        to,
        timeout_s: None,
    }
}

fn built_in(id: &str, name: &str, steps: Vec<Step>) -> Sequence {
    Sequence {
        id: id.to_owned(),
        name: name.to_owned(),
        built_in: Some(true),
        steps,
    }
}

/// The shipped sequence widgets (format 3), which the engine runs by their lasting ids.
const SHIPPED_SEQUENCES: &str = include_str!("../../../../pages/format3/widgets/sequences.json");

/// The shipped sequences, read from the shipped sequence widgets.
pub static DEFAULT_SEQUENCES: LazyLock<Vec<Sequence>> = LazyLock::new(|| {
    let file: Value =
        serde_json::from_str(SHIPPED_SEQUENCES).expect("the shipped sequences.json reads");
    let seqs = sequences_of_widgets(&file);
    assert!(!seqs.is_empty(), "the shipped sequences.json has sequences");
    seqs
});

/// The shipped sequence widgets, as the engine runs them: each widget `seq.<id>` is the sequence
/// `<id>`, with the steps its default type's pressed state gives. Only for the shipped file, whose
/// steps are actions, pauses and on, off, NAV or SCM sets (a test holds it to the loader's); a
/// player's sequence widgets run the steps the widget loader checked.
pub fn sequences_of_widgets(file: &Value) -> Vec<Sequence> {
    let Some(widgets) = file.get("widgets").and_then(Value::as_object) else {
        return Vec::new();
    };
    widgets
        .iter()
        .filter_map(|(wid, w)| {
            let id = wid.strip_prefix("seq.")?;
            let types = w.get("types")?.as_object()?;
            let choice = w
                .get("default")
                .and_then(Value::as_str)
                .and_then(|d| types.get(d))
                .or_else(|| types.values().next())?;
            let steps = choice.pointer("/states/pressed/steps")?.as_array()?;
            Some(built_in(
                id,
                w.get("name").and_then(Value::as_str).unwrap_or(id),
                steps.iter().filter_map(step_of_widget).collect(),
            ))
        })
        .collect()
}

/// A format 3 step: an action id, `{"pause": s}`, or `{"set": "<data>.<position>"}`, split at
/// the last dot (the master mode's positions are its modes).
fn step_of_widget(step: &Value) -> Option<Step> {
    if let Some(action) = step.as_str() {
        return Some(Step::Action {
            action: action.to_owned(),
        });
    }
    if let Some(seconds) = step.get("pause").and_then(Value::as_f64) {
        return Some(Step::Pause { seconds });
    }
    let (data, position) = step.get("set")?.as_str()?.rsplit_once('.')?;
    match (data, position) {
        ("master_mode", "nav") => Some(mode(TargetMode::Nav)),
        ("master_mode", "scm") => Some(mode(TargetMode::Scm)),
        (toggle, "on") => Some(set(toggle, OnOff::On)),
        (toggle, "off") => Some(set(toggle, OnOff::Off)),
        _ => None,
    }
}

/// Why a sequence given as JSON cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SequenceError {
    /// The reasons to show the user, the same strings the TS core gives.
    Invalid(Vec<String>),
    /// Not shaped like a sequence at all (the TS core throws on these).
    Malformed(String),
}

impl fmt::Display for SequenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(problems) => f.write_str(&problems.join("; ")),
            Self::Malformed(reason) => write!(f, "not a sequence: {reason}"),
        }
    }
}

impl std::error::Error for SequenceError {}

/// Why a sequence cannot be saved; empty when it can.
pub fn validate(seq: &Sequence) -> Vec<String> {
    let value = serde_json::to_value(seq).expect("a sequence serializes");
    validate_value(&value).expect("a typed sequence is well shaped")
}

/// A sequence from JSON (a bus or portal message), with the TS core's reasons when it is not valid.
pub fn parse_sequence(value: &Value) -> Result<Sequence, SequenceError> {
    let problems = validate_value(value).map_err(SequenceError::Malformed)?;
    if !problems.is_empty() {
        return Err(SequenceError::Invalid(problems));
    }
    Sequence::deserialize(value).map_err(|e| SequenceError::Malformed(e.to_string()))
}

/// The TS `validate` over raw JSON, with its JavaScript coercions, so any input gets the same
/// reasons in the same order. `Err` where the TS would throw.
fn validate_value(seq: &Value) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    if seq.is_null() {
        return Err("null".to_owned());
    }
    if !is_id(&js_string(prop(seq, "id"))) {
        problems.push("The id must be 1 to 40 lower-case letters, digits, - or _".to_owned());
    }
    let Some(Value::String(name)) = prop(seq, "name") else {
        return Err("the name is not a string".to_owned());
    };
    let name = js::trim(name);
    if name.is_empty() || js::utf16_len(name) > MAX_NAME {
        problems.push(format!("The name must be 1 to {MAX_NAME} characters"));
    }
    let Some(Value::Array(steps)) = prop(seq, "steps") else {
        return Err("the steps are not a list".to_owned());
    };
    if steps.is_empty() {
        problems.push("A sequence needs at least one step".to_owned());
    }
    if steps.len() > MAX_STEPS {
        problems.push(format!("A sequence can have at most {MAX_STEPS} steps"));
    }
    for (i, s) in steps.iter().enumerate() {
        if s.is_null() {
            return Err(format!("step {} is null", i + 1));
        }
        validate_step(s, &format!("Step {}", i + 1), &mut problems);
    }
    Ok(problems)
}

/// An action whose hold resolves to true is never a step: a held action cannot run in a
/// sequence, and that is the only check on a step.
fn held_step(at: &str, action: &str) -> String {
    format!("{at}: \"{action}\" is set to hold, so it cannot be a step")
}

fn validate_step(s: &Value, at: &str, problems: &mut Vec<String>) {
    let kind = prop(s, "kind").and_then(Value::as_str);
    let text = |key| prop(s, key).and_then(Value::as_str);
    if kind == Some("set") {
        let cat = crate::catalog::current();
        if text("toggle").and_then(|t| cat.toggle_by_id(t)).is_none() {
            problems.push(format!(
                "{at}: unknown toggle \"{}\"",
                js_string(prop(s, "toggle"))
            ));
        }
        if !matches!(text("to"), Some("on" | "off")) {
            problems.push(format!("{at}: set must be on or off"));
        }
        // The action the set step resolves to: its own set action, else the flip.
        let resolved = text("toggle")
            .zip(text("to"))
            .and_then(|(t, to)| cat.entering(t, to));
        if let Some(action) = resolved.filter(|a| holds_as_step(a)) {
            problems.push(held_step(at, &action));
        }
    }
    if kind == Some("mode") {
        let to = match text("to") {
            Some("NAV") => Some(TargetMode::Nav),
            Some("SCM") => Some(TargetMode::Scm),
            _ => None,
        };
        match to.map(|to| MASTER_MODE.set(to.into())) {
            None => problems.push(format!("{at}: mode must be NAV or SCM")),
            Some(Some(action)) if holds_as_step(action) => problems.push(held_step(at, action)),
            Some(_) => {}
        }
    }
    if kind == Some("action") {
        let action = js_string(prop(s, "action"));
        if !is_action_name(&action) {
            problems.push(format!("{at}: \"{action}\" is not an action name"));
        }
        if text("action").is_some_and(holds_as_step) {
            problems.push(held_step(at, &action));
        }
    }
    if kind == Some("pause") {
        let seconds = js_number_of(prop(s, "seconds"));
        if !(seconds > 0.0 && seconds <= MAX_PAUSE_S) {
            problems.push(format!(
                "{at}: a pause must be more than 0 and at most {MAX_PAUSE_S} seconds"
            ));
        }
    }
    let timeout = prop(s, "timeoutS").filter(|_| matches!(kind, Some("set" | "mode")));
    if let Some(timeout) = timeout.map(|t| js_number_of(Some(t)))
        && !(timeout > 0.0 && timeout <= MAX_TIMEOUT_S)
    {
        problems.push(format!(
            "{at}: the wait must be more than 0 and at most {MAX_TIMEOUT_S} seconds"
        ));
    }
    if !matches!(kind, Some("set" | "mode" | "action" | "pause")) {
        problems.push(format!("{at}: unknown step kind"));
    }
}

/// `v.key`, `None` standing for undefined.
fn prop<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_object()?.get(key)
}

/// `String(v)`, as a regex test or a template literal coerces it.
fn js_string(v: Option<&Value>) -> String {
    v.map_or_else(|| "undefined".to_owned(), js::to_display_string)
}

/// The number a relational comparison (`v > 0`) coerces `v` to.
fn js_number_of(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(v @ (Value::Array(_) | Value::Object(_))) => {
            js::to_number(&Value::String(js::to_display_string(v)))
        }
        Some(v) => js::to_number(v),
    }
}

/// `/^[a-z0-9_-]{1,40}$/`: the form of a sequence's id.
pub fn is_sequence_id(s: &str) -> bool {
    is_id(s)
}

/// `/^[a-z0-9_-]{1,40}$/`
fn is_id(s: &str) -> bool {
    (1..=MAX_ID).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// `/^[a-z0-9_]{1,80}$/`
fn is_action_name(s: &str) -> bool {
    (1..=80).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[derive(Serialize)]
struct FileFormat<'a> {
    version: u32,
    sequences: &'a [Sequence],
}

/// The user's sequences: the built-in ones (editable, resettable) plus their own. Every sequence
/// can be added, edited, duplicated, reordered within its steps and removed; a removed built-in
/// comes back with `reset`.
///
/// Changes are kept in memory first; an `Err` from a change means only the file write failed.
#[derive(Debug)]
pub struct SequenceStore {
    items: Mutex<Vec<Sequence>>,
    file: Option<PathBuf>,
    /// What the load could not keep, each with its reason, for the pages to show.
    left_out: Vec<String>,
    /// Set while the file holds something the load left out: the next write first keeps a
    /// dated copy, so a save never loses it.
    keep_copy: AtomicBool,
    /// The player's own sequence widgets (format 3), run by their lasting ids. A sequence of
    /// the same id in the file comes first.
    widgets: Mutex<Vec<Sequence>>,
    changes: watch::Sender<u64>,
}

impl Default for SequenceStore {
    fn default() -> Self {
        Self::new(None)
    }
}

impl SequenceStore {
    /// Kept in `file` when given, in memory only otherwise.
    pub fn new(file: Option<PathBuf>) -> Self {
        let (items, left_out) = file.as_deref().map(load).unwrap_or_default();
        Self {
            items: Mutex::new(items.unwrap_or_else(defaults)),
            file,
            keep_copy: AtomicBool::new(!left_out.is_empty()),
            left_out,
            widgets: Mutex::new(Vec::new()),
            changes: watch::Sender::new(0),
        }
    }

    /// Ticks after every change.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    /// The sequences, or the whole file, the load left out, and why.
    pub fn left_out(&self) -> &[String] {
        &self.left_out
    }

    pub fn list(&self) -> Vec<Sequence> {
        let mut out = lock(&self.items).clone();
        let widgets = lock(&self.widgets);
        let extra: Vec<Sequence> = widgets
            .iter()
            .filter(|w| !out.iter().any(|s| s.id == w.id))
            .cloned()
            .collect();
        out.extend(extra);
        out
    }

    pub fn get(&self, id: &str) -> Option<Sequence> {
        lock(&self.items)
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .or_else(|| lock(&self.widgets).iter().find(|s| s.id == id).cloned())
    }

    /// The player's sequence widgets, from the widget files as last loaded.
    pub fn set_widget_sequences(&self, seqs: Vec<Sequence>) {
        let seqs: Vec<Sequence> = seqs
            .into_iter()
            .map(|s| Sequence {
                built_in: None,
                ..s
            })
            .collect();
        let mut widgets = lock(&self.widgets);
        if *widgets != seqs {
            *widgets = seqs;
            drop(widgets);
            self.changes.send_modify(|n| *n += 1);
        }
    }

    /// Add a new sequence or replace the one with the same id; returns the problems that stopped
    /// the save, empty when saved.
    pub fn save(&self, seq: &Sequence) -> io::Result<Vec<String>> {
        let problems = validate(seq);
        if !problems.is_empty() {
            return Ok(problems);
        }
        let next = Sequence {
            name: js::trim(&seq.name).to_owned(),
            built_in: Some(DEFAULT_SEQUENCES.iter().any(|d| d.id == seq.id)),
            ..seq.clone()
        };
        let mut items = lock(&self.items);
        match items.iter_mut().find(|s| s.id == seq.id) {
            Some(existing) => *existing = next,
            None => items.push(next),
        }
        self.persist(&items)?;
        Ok(Vec::new())
    }

    pub fn remove(&self, id: &str) -> io::Result<bool> {
        let mut items = lock(&self.items);
        let before = items.len();
        items.retain(|s| s.id != id);
        if items.len() == before {
            return Ok(false);
        }
        self.persist(&items)?;
        Ok(true)
    }

    /// A copy under a new id, named "<name> copy".
    pub fn duplicate(&self, id: &str) -> io::Result<Option<Sequence>> {
        let mut items = lock(&self.items);
        let Some(src) = items.iter().find(|s| s.id == id) else {
            return Ok(None);
        };
        let mut new_id = format!("{}-copy", src.id);
        let mut n = 2;
        while items.iter().any(|s| s.id == new_id) {
            new_id = format!("{}-copy-{n}", src.id);
            n += 1;
        }
        // As in the TS, the cut id is not checked again, so a 40-character id duplicates to itself.
        let copy = Sequence {
            id: js::utf16_prefix(&new_id, MAX_ID),
            name: js::utf16_prefix(&format!("{} copy", src.name), MAX_NAME),
            built_in: None,
            steps: src.steps.clone(),
        };
        items.push(copy.clone());
        self.persist(&items)?;
        Ok(Some(copy))
    }

    /// Move a step within a sequence.
    pub fn move_step(&self, id: &str, from: usize, to: usize) -> io::Result<bool> {
        let mut items = lock(&self.items);
        let Some(s) = items.iter_mut().find(|s| s.id == id) else {
            return Ok(false);
        };
        if from >= s.steps.len() || to >= s.steps.len() {
            return Ok(false);
        }
        let step = s.steps.remove(from);
        s.steps.insert(to, step);
        self.persist(&items)?;
        Ok(true)
    }

    /// Put a built-in sequence back to its default (also brings a removed one back).
    pub fn reset(&self, id: &str) -> io::Result<bool> {
        let Some(def) = DEFAULT_SEQUENCES.iter().find(|d| d.id == id) else {
            return Ok(false);
        };
        let mut items = lock(&self.items);
        match items.iter_mut().find(|s| s.id == id) {
            Some(existing) => *existing = def.clone(),
            None => items.push(def.clone()),
        }
        self.persist(&items)?;
        Ok(true)
    }

    fn persist(&self, items: &[Sequence]) -> io::Result<()> {
        let written = self.write(items);
        self.changes.send_modify(|n| *n += 1);
        written
    }

    /// Temp file and rename, so a crash never leaves a half-written file.
    fn write(&self, items: &[Sequence]) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dir)?;
        }
        if self.keep_copy.load(Ordering::SeqCst) {
            keep_dated_copy(file)?;
            self.keep_copy.store(false, Ordering::SeqCst);
        }
        let mut tmp = OsString::from(file.as_os_str());
        tmp.push(".tmp");
        let json = serde_json::to_string_pretty(&FileFormat {
            version: 1,
            sequences: items,
        })?;
        fs::write(&tmp, json)?;
        fs::rename(&tmp, file)
    }
}

fn defaults() -> Vec<Sequence> {
    DEFAULT_SEQUENCES.clone()
}

/// sequences.json.<yyyy-mm-dd>.bak
pub fn dated_copy_path(file: &Path, date: &str) -> PathBuf {
    let mut bak = OsString::from(file.as_os_str());
    bak.push(format!(".{date}.bak"));
    PathBuf::from(bak)
}

/// Copies the file as it is to its dated name, unless that copy is already there: an earlier
/// copy is never written over.
fn keep_dated_copy(file: &Path) -> io::Result<()> {
    let bak = dated_copy_path(file, &utc_date(SystemTime::now()));
    if bak.exists() {
        return Ok(());
    }
    let text = match fs::read(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        read => read?,
    };
    let mut tmp = OsString::from(bak.as_os_str());
    tmp.push(".tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &bak)
}

/// The valid sequences in the file, `None` (use the defaults) when it is missing, unreadable,
/// malformed or holds none; and what was left out, each with its reason. The next change
/// rewrites the file, after keeping a dated copy when anything was left out.
fn load(file: &Path) -> (Option<Vec<Sequence>>, Vec<String>) {
    let bytes = match fs::read(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (None, Vec::new()),
        read => read,
    };
    let whole = |why: &str| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        vec![format!(
            "{name} {why}, so the built-in sequences are used; a dated copy is kept before the next save"
        )]
    };
    let Ok(data) = bytes
        .map_err(drop)
        .and_then(|b| serde_json::from_slice::<Value>(&b).map_err(drop))
    else {
        return (None, whole("cannot be read"));
    };
    let Some(values) = data.get("sequences").and_then(Value::as_array) else {
        return (None, whole("has no list of sequences"));
    };
    let mut valid = Vec::new();
    let mut left_out = Vec::new();
    for value in values {
        // A shape the TS validate throws on discards the whole file there, so here too.
        let Ok(problems) = validate_value(value) else {
            return (None, whole("holds a sequence of the wrong shape"));
        };
        // A sequence never holds: an older file's own hold key is dropped, and said so.
        if prop(value, "hold").is_some() {
            left_out.push(format!(
                "Sequence \"{}\": its \"hold\" key was dropped, as a sequence never holds and a hold is set on an action only",
                js_string(prop(value, "name"))
            ));
        }
        let sequence = Sequence::deserialize(value);
        match (problems.is_empty(), sequence) {
            (true, Ok(s)) => valid.push(s),
            (_, s) => {
                let name = match prop(value, "name") {
                    Some(Value::String(n)) => js::trim(n).to_owned(),
                    _ => js_string(prop(value, "id")),
                };
                let why = match s {
                    Err(e) if problems.is_empty() => e.to_string(),
                    _ => problems.join("; "),
                };
                left_out.push(format!(
                    "Sequence \"{name}\" was left out: {why}. A dated copy of the file is kept before the next save"
                ));
            }
        }
    }
    if valid.is_empty() && left_out.is_empty() {
        return (None, Vec::new());
    }
    ((!valid.is_empty()).then_some(valid), left_out)
}

#[cfg(test)]
mod tests {
    /// The shipped sequences read from sequences.json are the four the engine had built in.
    #[test]
    fn the_shipped_sequence_widgets_are_the_sequences_built_in_before() {
        use super::OnOff::{Off, On};
        let before = vec![
            built_in(
                "flight_ready",
                "Flight ready",
                vec![
                    Step::Action {
                        action: "v_flightready".to_owned(),
                    },
                    Step::Pause { seconds: 3.0 },
                    set("door_locks", On),
                    set("lights", On),
                ],
            ),
            built_in(
                "landing_prep",
                "Landing prep",
                vec![
                    mode(TargetMode::Scm),
                    set("gear", On),
                    set("proximity", On),
                    set("lights", On),
                ],
            ),
            built_in(
                "combat_ready",
                "Combat ready",
                vec![
                    mode(TargetMode::Scm),
                    set("power.shields", On),
                    set("power.weapons", On),
                ],
            ),
            built_in("shutdown", "Shutdown", vec![set("lights", Off)]),
        ];
        assert_eq!(*DEFAULT_SEQUENCES, before);
    }

    use super::*;
    use serde_json::json;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sc-core-seq-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("nested").join("sequences.json")
    }

    fn ids(store: &SequenceStore) -> Vec<String> {
        store.list().into_iter().map(|s| s.id).collect()
    }

    #[test]
    fn starts_from_the_built_in_sequences_all_valid() {
        let store = SequenceStore::default();
        let default_ids: Vec<_> = DEFAULT_SEQUENCES.iter().map(|s| s.id.clone()).collect();
        assert_eq!(ids(&store), default_ids);
        for s in DEFAULT_SEQUENCES.iter() {
            assert_eq!(validate(s), Vec::<String>::new());
        }
    }

    #[test]
    fn adds_edits_duplicates_moves_removes_resets_and_persists() {
        let f = temp_file("ops");
        let store = SequenceStore::new(Some(f.clone()));
        let mine = |name: &str, steps| Sequence {
            id: "mine".into(),
            name: name.into(),
            built_in: None,
            steps,
        };
        let saved = store
            .save(&mine(
                "My checks",
                vec![set("lights", OnOff::On), mode(TargetMode::Scm)],
            ))
            .unwrap();
        assert!(saved.is_empty());
        let saved = store
            .save(&mine(
                " My checks v2 ",
                vec![Step::Action {
                    action: "v_invoke_ping".into(),
                }],
            ))
            .unwrap();
        assert!(saved.is_empty());
        let got = store.get("mine").unwrap();
        assert_eq!(
            (got.name.as_str(), got.built_in),
            ("My checks v2", Some(false))
        );

        let copy = store.duplicate("landing_prep").unwrap().unwrap();
        assert_eq!(
            (copy.id.as_str(), copy.name.as_str(), copy.built_in),
            ("landing_prep-copy", "Landing prep copy", None)
        );
        assert!(store.move_step("landing_prep-copy", 0, 2).unwrap());
        assert_eq!(
            store.get("landing_prep-copy").unwrap().steps[2],
            mode(TargetMode::Scm)
        );
        assert!(!store.move_step("landing_prep-copy", 0, 4).unwrap());
        assert!(store.remove("shutdown").unwrap());
        assert!(!store.remove("shutdown").unwrap());
        assert!(store.get("shutdown").is_none());
        assert!(store.reset("shutdown").unwrap());
        assert_eq!(store.get("shutdown").unwrap().built_in, Some(true));
        assert!(!store.reset("mine").unwrap());

        let reloaded = SequenceStore::new(Some(f.clone()));
        let mut got = ids(&reloaded);
        got.sort();
        assert_eq!(
            got,
            [
                "combat_ready",
                "flight_ready",
                "landing_prep",
                "landing_prep-copy",
                "mine",
                "shutdown"
            ]
        );
        let file: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(file["version"], 1);
        assert!(!f.with_extension("json.tmp").exists());
    }

    #[test]
    fn duplicate_picks_a_free_id() {
        let store = SequenceStore::default();
        store.duplicate("shutdown").unwrap();
        let second = store.duplicate("shutdown").unwrap().unwrap();
        assert_eq!(second.id, "shutdown-copy-2");
        assert!(store.duplicate("nope").unwrap().is_none());
    }

    #[test]
    fn refuses_invalid_sequences_with_reasons_including_steps_set_to_hold() {
        let store = SequenceStore::default();
        let problems = store
            .save(&Sequence {
                id: "Bad Id".into(),
                name: String::new(),
                built_in: None,
                steps: vec![
                    Step::Action {
                        action: "v_self_destruct".into(),
                    },
                    set("nope", OnOff::On),
                    // Unlocking resolves to v_unlock_all_doors, which is set to hold.
                    set("door_locks", OnOff::Off),
                ],
            })
            .unwrap();
        assert!(problems.len() >= 5, "{problems:?}");
        let all = problems.join(" ");
        assert!(
            all.contains("Step 1: \"v_self_destruct\" is set to hold"),
            "{all}"
        );
        assert!(
            all.contains("Step 3: \"v_unlock_all_doors\" is set to hold"),
            "{all}"
        );
        let empty = Sequence {
            id: "empty".into(),
            name: "Empty".into(),
            built_in: None,
            steps: vec![],
        };
        assert_eq!(
            store.save(&empty).unwrap(),
            ["A sequence needs at least one step"]
        );
    }

    #[test]
    fn an_unreviewed_action_holds_by_default_nowhere_so_a_sequence_may_send_it() {
        let store = SequenceStore::default();
        let problems = store
            .save(&Sequence {
                id: "later".into(),
                name: "Later".into(),
                built_in: None,
                steps: vec![Step::Action {
                    action: "v_from_a_later_game".into(),
                }],
            })
            .unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert!(store.get("later").is_some());
    }

    #[test]
    fn parse_gives_shape_reasons_and_flags_what_the_ts_throws_on() {
        let bad = json!({ "id": "x", "name": "X", "steps": [{ "kind": "set", "toggle": "lights", "to": "maybe" }, { "kind": "jump" }] });
        assert_eq!(
            parse_sequence(&bad),
            Err(SequenceError::Invalid(vec![
                "Step 1: set must be on or off".into(),
                "Step 2: unknown step kind".into()
            ]))
        );
        assert!(matches!(
            parse_sequence(&json!({ "id": "x", "name": 5, "steps": [] })),
            Err(SequenceError::Malformed(_))
        ));
        let ok = json!({ "id": "x", "name": "X", "steps": [{ "kind": "pause", "seconds": 1.5 }] });
        assert_eq!(
            parse_sequence(&ok).unwrap().steps,
            [Step::Pause { seconds: 1.5 }]
        );
    }

    #[test]
    fn unreadable_or_empty_files_fall_back_to_the_defaults() {
        let f = temp_file("bad");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        for text in [
            "not json",
            "null",
            "{}",
            r#"{"sequences": "x"}"#,
            r#"{"sequences": [{"id": "a", "name": 1, "steps": []}, {"id": "b", "name": "B", "steps": [{"kind": "pause", "seconds": 1}]}]}"#,
        ] {
            fs::write(&f, text).unwrap();
            assert_eq!(
                SequenceStore::new(Some(f.clone())).list(),
                *DEFAULT_SEQUENCES,
                "{text}"
            );
        }
        fs::write(&f, r#"{"sequences": [{"id": "Bad", "name": "A", "steps": []}, {"id": "b", "name": "B", "steps": [{"kind": "pause", "seconds": 1}]}]}"#).unwrap();
        assert_eq!(ids(&SequenceStore::new(Some(f))), ["b"]);
    }

    #[test]
    fn a_saved_sequences_hold_key_is_dropped_and_named_and_the_sequence_still_loads() {
        let f = temp_file("hold-key");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(
            &f,
            r#"{"version": 1, "sequences": [
                {"id": "quick", "name": "Quick", "hold": true,
                 "steps": [{"kind": "action", "action": "v_lights"}]}
            ]}"#,
        )
        .unwrap();
        let store = SequenceStore::new(Some(f));
        assert_eq!(ids(&store), ["quick"]);
        assert_eq!(
            store.left_out(),
            [
                "Sequence \"Quick\": its \"hold\" key was dropped, as a sequence never holds \
                 and a hold is set on an action only"
            ]
        );
        let saved = serde_json::to_value(store.get("quick").unwrap()).unwrap();
        assert!(saved.get("hold").is_none(), "{saved}");
    }

    #[test]
    fn a_sequence_left_out_is_named_and_the_file_kept_before_a_save() {
        let f = temp_file("left-out");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        let text = r#"{"version": 1, "sequences": [
            {"id": "old", "name": "Old eject", "steps": [{"kind": "action", "action": "v_eject"}]},
            {"id": "b", "name": "B", "steps": [{"kind": "pause", "seconds": 1}]}
        ]}"#;
        fs::write(&f, text).unwrap();
        let store = SequenceStore::new(Some(f.clone()));
        assert_eq!(ids(&store), ["b"]);
        assert_eq!(
            store.left_out(),
            [
                "Sequence \"Old eject\" was left out: Step 1: \"v_eject\" is set to hold, \
                 so it cannot be a step. A dated copy of the file is kept before the next save"
            ]
        );
        let bak = dated_copy_path(&f, &utc_date(SystemTime::now()));
        assert!(!bak.exists(), "nothing is written before a change");
        assert!(store.remove("b").unwrap());
        assert_eq!(fs::read_to_string(&bak).unwrap(), text);
        // A later save in the same run, or the next run on the same day, keeps the first copy.
        assert!(store.reset("shutdown").unwrap());
        let again = SequenceStore::new(Some(f.clone()));
        assert!(again.left_out().is_empty());
        assert!(again.remove("shutdown").unwrap());
        assert_eq!(fs::read_to_string(&bak).unwrap(), text);

        fs::write(&f, "not json").unwrap();
        let unreadable = SequenceStore::new(Some(f.clone()));
        assert_eq!(unreadable.list(), *DEFAULT_SEQUENCES);
        assert_eq!(unreadable.left_out().len(), 1);
        assert!(unreadable.left_out()[0].starts_with("sequences.json cannot be read"));
        assert!(
            SequenceStore::new(Some(temp_file("none")))
                .left_out()
                .is_empty()
        );
    }

    /// An older file's edited built-in is the one listed and run, under its own id.
    #[test]
    fn an_older_files_edited_built_in_is_kept() {
        let f = temp_file("edited-built-in");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(
            &f,
            r#"{"version": 1, "sequences": [
                {"id": "shutdown", "name": "Shutdown", "builtIn": true,
                 "steps": [{"kind": "set", "toggle": "lights", "to": "off"}, {"kind": "pause", "seconds": 2}]}
            ]}"#,
        )
        .unwrap();
        let store = SequenceStore::new(Some(f));
        assert!(store.left_out().is_empty());
        assert_eq!(
            store.get("shutdown").unwrap().steps,
            [set("lights", OnOff::Off), Step::Pause { seconds: 2.0 }]
        );
    }

    #[test]
    fn name_trim_and_length_follow_js() {
        assert_eq!(js::trim("\u{feff} a \u{3000}"), "a");
        assert_eq!(js::trim("\u{85}a"), "\u{85}a");
        assert_eq!(js::utf16_prefix("ab\u{1f600}c", 3), "ab");
        assert_eq!(js::utf16_prefix("ab\u{1f600}c", 4), "ab\u{1f600}");
    }
}
