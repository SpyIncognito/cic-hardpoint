//! Board widgets saved before 0.4.2 that are now a widget and one of its looks (plan section 8).
//! A saved widget not in the table loads as it was.
//!
//! The table is data: every `pages/retire/retire-*.json` (shipped as `shipped/retire/`, where a
//! file of the same name beside the exe replaces the built-in one and any other is added), read in
//! byte order of the file name, rows in file order. Each file is
//! `{ "format": 1, "rows": [ { "kind", "look", "of", "widget", "to", "does"?, "word"?, "title"?, "invert"? } ] }`:
//! the old entry's kind, look (`*` for any look of the kind) and bind id (or for a file widget the
//! file's id), then the widget and look it becomes, the `word` option it gets, and the label it
//! keeps when it had none; `"invert": true` makes the row the one for the old entry saved with an
//! inverted bind (no other row takes that entry). A row of kind `widget` retires a format 2 widget's old "Press does"
//! choice: `of` is the widget, `does` the choice, and `to` the look that presses the same. A row of
//! kind `widget` without `does` moves a format 2 widget into another one: `of` is the old widget,
//! `look` its look (or `*`), and `widget` and `to` the widget and look it is now. An old entry
//! (kind, look, of, does) is in one row of one file only.
//!
//! "Press does" is gone from the board: a widget saved with one loses it on load, and takes the
//! row's look when a row names its choice. A choice no row names was the widget's own press
//! (toggle, next), which the look presses without it.
//!
//! A file may also hold `"text": [ { "from", "box" } ]`: where a format 2 board widget's text
//! saved before text boxes goes. `from` is `label` (the board's label) or `word` (the board's
//! `word` option), and `box` the text box whose text it becomes, unless the board already gives
//! that box a text. The first row for a field wins.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use sc_core::js;
use sc_core::shipped::{self, Fallback, Files, StoodIn};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::model::WIDGET_KIND;

/// The retire files' format this build reads.
const RETIRE_FORMAT: u32 = 1;
const RETIRE_DIR: &str = "retire";

/// Where one old saved form lands: the widget, its look and the board options it needs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub kind: String,
    pub look: String,
    /// The bind's id, or for a file widget the file's id.
    pub of: String,
    pub widget: String,
    pub to: String,
    /// The old "Press does" choice a row of kind `widget` retires.
    #[serde(default)]
    pub does: Option<String>,
    /// A push's word, when the old file had its own.
    #[serde(default)]
    pub word: Option<String>,
    /// The title the old form showed where it was not the widget's name, kept as the board's
    /// label so a migrated board reads as it did.
    #[serde(default)]
    pub title: Option<String>,
    /// The row is for the old form with `"invert": true` in its bind (Coupled, the decoupled
    /// toggle read the other way round), and only for it.
    #[serde(default)]
    pub invert: bool,
}

/// Where a board widget's text saved before text boxes goes: the field, and the box it fills.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextRow {
    pub from: String,
    #[serde(rename = "box")]
    pub to_box: String,
}

/// The saved fields a text row may move into a text box.
const TEXT_FIELDS: &[&str] = &["label", "word"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetireFile {
    format: u32,
    #[serde(default)]
    rows: Vec<Row>,
    #[serde(default)]
    text: Vec<TextRow>,
}

fn is_retire_file(name: &str) -> bool {
    name.starts_with("retire-") && name.ends_with(".json")
}

/// The rows of `files`, in the order given, or why they cannot be used.
pub fn parse_rows<'a>(
    files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<Vec<Row>, String> {
    parse(files).map(|(rows, _)| rows)
}

fn parse<'a>(
    files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<(Vec<Row>, Vec<TextRow>), String> {
    let mut rows = Vec::new();
    let mut text = Vec::new();
    type Key = (String, String, String, Option<String>, bool);
    let mut seen: HashMap<Key, String> = HashMap::new();
    for (name, bytes) in files {
        let file: RetireFile =
            serde_json::from_slice(bytes).map_err(|e| format!("{RETIRE_DIR}/{name}: {e}"))?;
        if file.format != RETIRE_FORMAT {
            return Err(format!(
                "{RETIRE_DIR}/{name}: format {} is not one this version reads (format {RETIRE_FORMAT})",
                file.format
            ));
        }
        for row in file.rows {
            let moved = row.kind == WIDGET_KIND && row.does.is_none() && row.of != row.widget;
            if row.does.is_some() != (row.kind == WIDGET_KIND) && !moved {
                return Err(format!(
                    "{RETIRE_DIR}/{name}: the row for kind \"{}\", of \"{}\": \"does\" is for a row of kind \"{WIDGET_KIND}\", and only there; without it, a row of that kind moves the widget into another",
                    row.kind, row.of
                ));
            }
            let key = (
                row.kind.clone(),
                row.look.clone(),
                row.of.clone(),
                row.does.clone(),
                row.invert,
            );
            if let Some(first) = seen.insert(key, name.to_owned()) {
                return Err(format!(
                    "{RETIRE_DIR}/{name}: the old entry kind \"{}\", look \"{}\", of \"{}\" is already retired by {RETIRE_DIR}/{first}",
                    row.kind, row.look, row.of
                ));
            }
            rows.push(row);
        }
        for row in file.text {
            if !TEXT_FIELDS.contains(&row.from.as_str()) {
                return Err(format!(
                    "{RETIRE_DIR}/{name}: a text row moves {}, not \"{}\"",
                    TEXT_FIELDS.join(" or "),
                    row.from
                ));
            }
            if !crate::widgets::text_boxes::is_box_id(&row.to_box) {
                return Err(format!(
                    "{RETIRE_DIR}/{name}: \"{}\" is not a text box id",
                    row.to_box
                ));
            }
            text.push(row);
        }
    }
    Ok((rows, text))
}

fn embedded_files() -> Vec<(String, &'static [u8])> {
    crate::pages::PUBLIC
        .get_dir(RETIRE_DIR)
        .into_iter()
        .flat_map(|d| d.files())
        .filter_map(|f| Some((f.path().file_name()?.to_str()?.to_owned(), f.contents())))
        .filter(|(name, _)| is_retire_file(name))
        .collect()
}

fn rows_of(files: &Files) -> Result<(Vec<Row>, Vec<TextRow>), String> {
    parse(
        files
            .iter()
            .filter(|(name, _)| is_retire_file(name))
            .map(|(name, bytes)| (name.as_str(), &**bytes)),
    )
}

/// The retire files as last read, and their rows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Retire {
    pub files: Files,
    pub rows: Vec<Row>,
    pub text: Vec<TextRow>,
}

impl Retire {
    /// The shipped retire files beside the exe, each that is not JSON keeping its bytes from
    /// `last`; a set that does not read as a whole keeps `last`'s rows (the built-in ones at
    /// start), listed in `fallbacks`.
    pub fn read(
        folder: Option<&std::path::Path>,
        last: Option<&Retire>,
        fallbacks: &mut Vec<Fallback>,
    ) -> Self {
        let files = shipped::json_files(
            folder,
            RETIRE_DIR,
            embedded_files(),
            last.map(|l| &l.files),
            fallbacks,
        );
        match rows_of(&files) {
            Ok((rows, text)) => Self { files, rows, text },
            Err(e) => {
                let (file, reason) = e.split_once(": ").unwrap_or(("", &e));
                let stood_in = if last.is_some() {
                    StoodIn::LastGood
                } else {
                    StoodIn::BuiltIn
                };
                eprintln!("hardpoint: shipped/{e}; {}", stood_in.words());
                fallbacks.push(Fallback {
                    file: format!("shipped/{file}"),
                    place: String::new(),
                    reason: format!("does not read: {reason}"),
                    stood_in,
                });
                last.cloned().unwrap_or_else(Self::built_in)
            }
        }
    }

    fn built_in() -> Self {
        let files = embedded_files()
            .into_iter()
            .map(|(name, bytes)| (name, Arc::from(bytes)))
            .collect();
        let (rows, text) = rows_of(&files).unwrap_or_else(|e| panic!("the built-in {e}"));
        Self { files, rows, text }
    }
}

/// Until a widget library has loaded.
static RETIRE: LazyLock<Arc<Retire>> =
    LazyLock::new(|| Arc::new(Retire::read(shipped::folder(), None, &mut Vec::new())));

/// Every old saved form the retire files name, in their order: as read with the catalog in use.
pub fn retire() -> Arc<Retire> {
    match crate::widgets::loaded_of(&sc_core::catalog::current()) {
        Some(loaded) => Arc::clone(&loaded.retire),
        None => Arc::clone(&RETIRE),
    }
}

fn text<'a>(obj: &'a Map<String, Value>, key: &str) -> &'a str {
    obj.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The board option "Press does" was saved under.
const RETIRED_DOES: &str = "does";

fn does_of(obj: &Map<String, Value>) -> Option<&str> {
    obj.get("options")?.get(RETIRED_DOES)?.as_str()
}

/// The table row an old saved widget matches.
pub fn row_of(obj: &Map<String, Value>) -> Option<Row> {
    let kind = text(obj, "kind");
    let look = text(obj, "look");
    if kind == WIDGET_KIND {
        let widget = text(obj, "widget");
        let Some(does) = does_of(obj) else {
            return retire()
                .rows
                .iter()
                .find(|r| {
                    r.kind == kind
                        && (r.look == "*" || r.look == look)
                        && r.of == widget
                        && r.does.is_none()
                })
                .cloned();
        };
        return retire()
            .rows
            .iter()
            .find(|r| {
                r.kind == kind
                    && (r.look == "*" || r.look == look)
                    && r.of == widget
                    && r.does.as_deref() == Some(does)
            })
            .cloned();
    }
    let of = obj
        .get("bind")
        .and_then(|b| b.get("id"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let inverted = obj
        .get("bind")
        .and_then(|b| b.get("invert"))
        .is_some_and(|v| v == &Value::Bool(true));
    retire()
        .rows
        .iter()
        .find(|r| {
            r.kind == kind
                && (r.look == "*" || r.look == look)
                && r.of == of
                && r.invert == inverted
        })
        .cloned()
}

/// A format 2 widget saved with "Press does", without it: on the row's look when a row names
/// the choice, else on its own look, whose own press it was.
fn without_does(obj: &Map<String, Value>) -> Option<Map<String, Value>> {
    does_of(obj)?;
    let mut out = obj.clone();
    if let Some(r) = row_of(obj) {
        out.insert("look".into(), json!(r.to));
    }
    if let Some(Value::Object(options)) = out.get_mut("options") {
        options.remove(RETIRED_DOES);
        if options.is_empty() {
            out.remove("options");
        }
    }
    Some(out)
}

/// Whether the widget shows values only in `look`, so it may read a crewmate's card.
fn reads_values(widget: &str, look: &str) -> bool {
    if !super::validate::shows_values(widget) {
        return false;
    }
    match crate::widgets::loaded_of(&sc_core::catalog::current()) {
        Some(loaded) => {
            loaded.v3.widget(widget).is_none() || loaded.values_shown_in(widget, look).is_some()
        }
        None => true,
    }
}

/// A format 2 widget moved into another: its place, size, label and settings for showing it; the
/// look's options and text boxes were for the old look, so they go.
fn moved(obj: &Map<String, Value>, r: &Row) -> Map<String, Value> {
    let mut out = obj.clone();
    out.insert("widget".into(), json!(r.widget));
    out.insert("look".into(), json!(r.to));
    out.remove("options");
    out.remove("boxes");
    if !reads_values(&r.widget, &r.to) {
        out.remove("reads");
    }
    out
}

/// The widget as 0.4.2 saves it: widget and look, its place and size as they were, its label,
/// and the options it had beside the ones the row gives.
pub fn migrate(obj: &Map<String, Value>) -> Option<Map<String, Value>> {
    if text(obj, "kind") == WIDGET_KIND && does_of(obj).is_some() {
        return without_does(obj);
    }
    let r = row_of(obj)?;
    if text(obj, "kind") == WIDGET_KIND {
        return Some(moved(obj, &r));
    }
    let mut out = Map::new();
    for key in ["id", "x", "y", "w", "h", "label", "hideUnsupported"] {
        if let Some(v) = obj.get(key) {
            out.insert(key.to_owned(), v.clone());
        }
    }
    // Whose card it reads stays, where the widget it becomes shows values in its new look.
    if let Some(reads) = obj.get("reads")
        && reads_values(&r.widget, &r.to)
    {
        out.insert("reads".into(), reads.clone());
    }
    out.insert("kind".into(), json!(WIDGET_KIND));
    out.insert("widget".into(), json!(r.widget));
    out.insert("look".into(), json!(r.to));
    let mut options = obj
        .get("options")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(word) = r.word.as_deref() {
        // An old push showed the board's label in place of its words.
        let label = text(obj, "label").trim();
        let word = if label.is_empty() { word } else { label };
        options.insert("word".into(), json!(word));
        out.remove("label");
    }
    if let Some(title) = &r.title
        && text(obj, "label").trim().is_empty()
    {
        out.insert("label".into(), json!(title));
    }
    if !options.is_empty() {
        out.insert("options".into(), Value::Object(options));
    }
    Some(out)
}

/// A format 2 board widget with the text it saved before text boxes (its `label`, its `word`
/// option) in the text boxes the text rows name; `None` when it has none to move. A box the
/// board already gives a text keeps it, and the old field goes either way.
pub fn text_into_boxes(obj: &Map<String, Value>) -> Option<Map<String, Value>> {
    let word = obj.get("options").and_then(|o| o.get("word"));
    if !obj.contains_key("label") && word.is_none() {
        return None;
    }
    let retire = retire();
    let mut out = obj.clone();
    let mut boxes = out
        .get("boxes")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for field in TEXT_FIELDS {
        let saved = match *field {
            "label" => out.remove("label"),
            _ => {
                let options = out.get_mut("options").and_then(Value::as_object_mut);
                let taken = options.as_ref().and_then(|o| o.get("word")).cloned();
                if let Some(o) = options {
                    o.remove("word");
                    if o.is_empty() {
                        out.remove("options");
                    }
                }
                taken
            }
        };
        let text = saved.as_ref().and_then(Value::as_str).map(js::trim);
        let (Some(text), Some(row)) = (
            text.filter(|t| !t.is_empty()),
            retire.text.iter().find(|r| r.from == *field),
        ) else {
            continue;
        };
        let choice = boxes.entry(row.to_box.clone()).or_insert_with(|| json!({}));
        if let Some(c) = choice.as_object_mut()
            && !c
                .get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| !t.is_empty())
        {
            c.insert(
                "text".into(),
                json!(js::utf16_prefix(text, super::model::MAX_LABEL)),
            );
        }
    }
    if boxes.is_empty() {
        out.remove("boxes");
    } else {
        out.insert("boxes".into(), Value::Object(boxes));
    }
    Some(out)
}
