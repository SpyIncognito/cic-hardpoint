//! Reading the four layers and merging the player's files into the shipped ones by id.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Value};

use super::{
    ACTIONS_FILE, At, Fault, File, KINDS, Level, MAX_STEPS, NEXT, OVERRIDABLE, REPAIRS,
    THEMES_FILE, TYPES_FILE, WIDGETS_FOLDER,
};
use crate::widgets::Source;

/// Something with an id from one file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Owned {
    pub id: String,
    pub json: Value,
    pub source: Source,
    pub file: String,
}

/// An action or data entry: the shipped one with the player's overrides on top.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub json: Map<String, Value>,
    pub source: Source,
    pub file: String,
    /// A player's file changed a key on this shipped entry.
    pub overridden: bool,
    /// A player's file mended a path or a switch's actions: the entry shows a mark.
    pub repaired: bool,
    /// The keys a player's file wrote on this shipped entry.
    #[serde(skip)]
    pub written: Vec<String>,
}

impl Entry {
    pub fn str(&self, key: &str) -> Option<&str> {
        self.json.get(key).and_then(Value::as_str)
    }

    pub fn flag(&self, key: &str) -> bool {
        self.json.get(key).and_then(Value::as_bool).unwrap_or(false)
    }
}

/// The game's own action names ("IFCS - Core - Enable"), from the catalog built into the exe.
static GAME_NAMES: std::sync::LazyLock<sc_core::catalog::Shipped> =
    std::sync::LazyLock::new(sc_core::catalog::Shipped::built_in);

/// The four layers, merged.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layers {
    pub fonts: BTreeMap<String, Owned>,
    pub themes: BTreeMap<String, Owned>,
    pub actions: BTreeMap<String, Entry>,
    pub data: BTreeMap<String, Entry>,
    pub enum_texts: Map<String, Value>,
    pub drawings: BTreeMap<String, Owned>,
    pub types: BTreeMap<String, Owned>,
    /// The type ids in load order, which `*` offers them in.
    pub type_order: Vec<String>,
    /// In load order: the shipped files, then the player's.
    pub widgets: Vec<Owned>,
    /// Retire rows from a format 2 look name to the type choice it is now, by widget (`*` for
    /// any), with the data kind a `*` row is for.
    pub retire: Vec<RetireRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct RetireRow {
    pub widget: String,
    pub look: String,
    #[serde(rename = "type")]
    pub type_id: String,
    #[serde(rename = "for", default, skip_serializing_if = "Option::is_none")]
    pub data_kind: Option<String>,
}

fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn shipped_reason(id: &str) -> String {
    format!("{id} is built in; give yours its own name")
}

impl Layers {
    /// Adds one file to the layers it holds.
    pub fn add(&mut self, f: &File, source: Source, report: &mut Vec<Fault>) {
        let json: Value = match serde_json::from_slice(&f.bytes) {
            Ok(v) => v,
            Err(e) => {
                report.push(Fault::file(
                    Level::Refused,
                    &f.rel,
                    format!("is not JSON: {e}"),
                ));
                return;
            }
        };
        let format = json.get("format").and_then(Value::as_u64);
        if rel_is_editor_themes(&f.rel, &json) {
            report.push(Fault::file(
                Level::Note,
                &f.rel,
                format!(
                    "is the themes the theme editor saved, which still load; {}",
                    super::CONVERT
                ),
            ));
            return;
        }
        if format != Some(super::FORMAT) {
            let why = match format {
                Some(n @ (1 | 2)) => format!(
                    "is a format {n} file, which this Hardpoint does not read; {}",
                    super::CONVERT
                ),
                Some(n) => {
                    format!("is made for a newer Hardpoint (format {n}); this one reads format 3")
                }
                None => "has no \"format\": 3".to_owned(),
            };
            report.push(Fault::file(Level::Refused, &f.rel, why));
            return;
        }
        let at = |id: &str| (f.rel.clone(), id.to_owned());
        let rel = f.rel.as_str();
        if rel == THEMES_FILE {
            self.add_owned(&json, "fonts", source, rel, report, |l| &mut l.fonts);
            self.add_owned(&json, "themes", source, rel, report, |l| &mut l.themes);
        } else if rel == ACTIONS_FILE {
            self.add_entries(&json, "actions", source, rel, report, true);
            self.add_entries(&json, "data", source, rel, report, false);
            if let Some(Value::Object(e)) = json.get("enumTexts") {
                for (k, v) in e {
                    self.enum_texts
                        .entry(k.clone())
                        .or_insert_with(|| v.clone());
                }
            }
        } else if rel == TYPES_FILE {
            self.add_owned(&json, "drawings", source, rel, report, |l| &mut l.drawings);
            self.add_owned(&json, "types", source, rel, report, |l| &mut l.types);
        } else if rel == super::RETIRE_FILE && source == Source::BuiltIn {
            match serde_json::from_value::<Vec<RetireRow>>(
                json.get("rows").cloned().unwrap_or_default(),
            ) {
                Ok(rows) => self.retire.extend(rows),
                Err(e) => report.push(Fault::file(Level::Refused, rel, format!("rows: {e}"))),
            }
        } else if rel.starts_with(&format!("{WIDGETS_FOLDER}/")) {
            let Some(Value::Object(ws)) = json.get("widgets") else {
                report.push(Fault::file(
                    Level::Refused,
                    rel,
                    "has no \"widgets\" object",
                ));
                return;
            };
            for (id, w) in ws {
                let (file, _) = at(id);
                if !is_id(id) || !w.is_object() {
                    report.push(Fault::file(
                        Level::Refused,
                        rel,
                        format!("widget \"{id}\" must have a plain id and be an object"),
                    ));
                    continue;
                }
                if let Some(first) = self.widgets.iter().find(|o| o.id == *id) {
                    let why = if first.source == Source::BuiltIn {
                        shipped_reason(id)
                    } else {
                        format!("{id} is also in {}, which is kept", first.file)
                    };
                    report.push(Fault {
                        widget: id.clone(),
                        ..Fault::file(Level::Refused, rel, why)
                    });
                    continue;
                }
                self.widgets.push(Owned {
                    id: id.clone(),
                    json: w.clone(),
                    source,
                    file,
                });
            }
        } else {
            report.push(Fault::file(
                Level::Note,
                rel,
                "is not one of the format 3 files, so it is not read",
            ));
        }
    }

    fn add_owned(
        &mut self,
        json: &Value,
        key: &str,
        source: Source,
        rel: &str,
        report: &mut Vec<Fault>,
        layer: impl Fn(&mut Self) -> &mut BTreeMap<String, Owned>,
    ) {
        let Some(node) = json.get(key) else { return };
        let Some(items) = node.as_object() else {
            report.push(Fault::file(
                Level::Refused,
                rel,
                format!("\"{key}\" must be an object"),
            ));
            return;
        };
        for (id, v) in items {
            let map = layer(self);
            if !is_id(id) {
                report.push(Fault::file(
                    Level::Refused,
                    rel,
                    format!("{key}: \"{id}\" is not a plain id"),
                ));
                continue;
            }
            if let Some(first) = map.get(id) {
                let why = if first.source == Source::BuiltIn {
                    shipped_reason(id)
                } else {
                    format!("{key} {id} is also in {}, which is kept", first.file)
                };
                let mut fault = Fault::file(Level::Refused, rel, why);
                if key == "types" {
                    fault.type_id.clone_from(id);
                }
                report.push(fault);
                continue;
            }
            map.insert(
                id.clone(),
                Owned {
                    id: id.clone(),
                    json: v.clone(),
                    source,
                    file: rel.to_owned(),
                },
            );
            if key == "types" {
                self.type_order.push(id.clone());
            }
        }
    }

    fn add_entries(
        &mut self,
        json: &Value,
        key: &str,
        source: Source,
        rel: &str,
        report: &mut Vec<Fault>,
        actions: bool,
    ) {
        let Some(node) = json.get(key) else { return };
        let Some(items) = node.as_object() else {
            report.push(Fault::file(
                Level::Refused,
                rel,
                format!("\"{key}\" must be an object"),
            ));
            return;
        };
        for (id, v) in items {
            let Some(obj) = v.as_object() else {
                report.push(Fault::file(
                    Level::Refused,
                    rel,
                    format!("{key}.{id} must be an object"),
                ));
                continue;
            };
            if let Some(bad) = ["source", "file", "log"]
                .iter()
                .find(|k| obj.contains_key(**k))
            {
                report.push(Fault::file(
                    Level::Refused,
                    rel,
                    format!(
                        "{key}.{id}: a \"{bad}\" key is refused; data is read from telemetry only"
                    ),
                ));
                continue;
            }
            if let Some(path) = obj.get("path").and_then(Value::as_str)
                && !is_path(path)
            {
                report.push(Fault::file(
                    Level::Refused,
                    rel,
                    format!("{key}.{id}: path \"{path}\" is not a telemetry path"),
                ));
                continue;
            }
            let map = if actions {
                &mut self.actions
            } else {
                &mut self.data
            };
            match map.get_mut(id) {
                None => {
                    if !actions && obj.get("dataKind").and_then(Value::as_str).is_none() {
                        report.push(Fault::file(
                            Level::Refused,
                            rel,
                            format!("{key}.{id} has no \"dataKind\""),
                        ));
                        continue;
                    }
                    map.insert(
                        id.clone(),
                        Entry {
                            json: obj.clone(),
                            source,
                            file: rel.to_owned(),
                            overridden: false,
                            repaired: false,
                            written: Vec::new(),
                        },
                    );
                }
                Some(e) if source == Source::Player && e.source == Source::BuiltIn => {
                    for (k, val) in obj {
                        if OVERRIDABLE.contains(&k.as_str()) || REPAIRS.contains(&k.as_str()) {
                            e.written.push(k.clone());
                            if e.json.get(k) != Some(val) {
                                e.json.insert(k.clone(), val.clone());
                                e.overridden = true;
                                e.repaired |= REPAIRS.contains(&k.as_str());
                            }
                        } else if e.json.get(k) != Some(val) {
                            report.push(Fault::file(
                                Level::Note,
                                rel,
                                format!(
                                    "{key}.{id}: \"{k}\" cannot be changed on a shipped entry, so it is not used"
                                ),
                            ));
                        }
                    }
                }
                Some(e) => report.push(Fault::file(
                    Level::Refused,
                    rel,
                    format!("{key}.{id} is also in {}, which is kept", e.file),
                )),
            }
        }
    }

    /// Checks every type once, so a widget's fault names the widget and a type's the type.
    pub fn check_types(&mut self, report: &mut Vec<Fault>) {
        let mut bad = Vec::new();
        for (id, t) in &self.types {
            let at = At {
                file: t.file.clone(),
                type_id: id.clone(),
                ..At::default()
            };
            let mut faults = Vec::new();
            check_type(self, &t.json, &at, &mut faults);
            if faults.iter().any(|f| f.level == Level::Refused) {
                bad.push(id.clone());
            }
            report.extend(faults);
        }
        for id in bad {
            self.types.remove(&id);
            self.type_order.retain(|t| *t != id);
        }
    }

    pub fn action(&self, id: &str) -> Option<&Entry> {
        self.actions.get(id)
    }

    /// An action's `hold`, after the player's file.
    pub fn holds(&self, action: &str) -> bool {
        self.actions.get(action).is_some_and(|a| a.flag("hold"))
    }

    /// An action's label: its own, else the switch it sets on or off ("Gravity compensation: off",
    /// or the position's own word, "Doors: open"), else the game's name for it, else its id made
    /// readable.
    pub fn action_label(&self, action: &str) -> String {
        if let Some(label) = self.actions.get(action).and_then(|e| e.str("label")) {
            return label.to_owned();
        }
        let set = self.data.values().find_map(|e| {
            if e.str("dataKind") != Some("switch") {
                return None;
            }
            let label = e.str("label")?;
            let (side, word) = if e.str("on") == Some(action) {
                ("onLabel", "on")
            } else if e.str("off") == Some(action) {
                ("offLabel", "off")
            } else {
                return None;
            };
            let word = e
                .str(side)
                .map_or_else(|| word.to_owned(), str::to_lowercase);
            Some(format!("{label}: {word}"))
        });
        set.or_else(|| GAME_NAMES.action_names.get(action).cloned())
            .unwrap_or_else(|| super::resolve::readable_action(action))
    }

    pub fn action_in_seat(&self, action: &str) -> bool {
        self.actions.get(action).is_some_and(|a| a.flag("inSeat"))
    }

    pub fn font_known(&self, font: &str) -> bool {
        font == "theme" || self.fonts.contains_key(font)
    }

    /// The drawing a type names: its own inline one, or a shared one by `use`.
    pub fn drawing_of<'a>(&'a self, t: &'a Value) -> Option<&'a Value> {
        match t.get("drawing") {
            Some(Value::Object(d)) => match d.get("use").and_then(Value::as_str) {
                Some(u) => self.drawings.get(u).map(|o| &o.json),
                None => t.get("drawing"),
            },
            Some(Value::String(u)) => self.drawings.get(u).map(|o| &o.json),
            other => other,
        }
    }
}

/// The theme editor kept its themes in the same file, as a list under `schemaVersion`.
fn rel_is_editor_themes(rel: &str, json: &Value) -> bool {
    rel == THEMES_FILE && json.get("format").is_none() && json.get("schemaVersion").is_some()
}

fn is_path(p: &str) -> bool {
    !p.is_empty()
        && p.split('.').all(|seg| {
            !seg.is_empty() && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// A type's states by control: `main` for its top-level states, then its `controls`.
pub fn controls_of(t: &Value) -> Vec<(String, &Map<String, Value>)> {
    let mut out = Vec::new();
    if t.get("states").is_some() || t.get("controls").is_none() {
        out.push((
            super::MAIN.to_owned(),
            t.as_object().unwrap_or_else(|| empty()),
        ));
    }
    if let Some(Value::Object(cs)) = t.get("controls") {
        for (name, c) in cs {
            if let Some(c) = c.as_object() {
                out.push((name.clone(), c));
            }
        }
    }
    out
}

fn empty() -> &'static Map<String, Value> {
    static EMPTY: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    &EMPTY
}

pub fn kind_of(t: &Value) -> &str {
    t.get("kind").and_then(Value::as_str).unwrap_or("basic")
}

fn check_type(layers: &Layers, t: &Value, at: &At, out: &mut Vec<Fault>) {
    let Some(obj) = t.as_object() else {
        out.push(at.fault(Level::Refused, "a type must be an object"));
        return;
    };
    for k in ["hold", "inSeat"] {
        if obj.contains_key(k) {
            out.push(at.fault(
                Level::Note,
                format!("its \"{k}\" key was dropped: {k} is set on the action only"),
            ));
        }
    }
    let kind = kind_of(t);
    if !matches!(kind, "basic" | "sequence") {
        out.push(at.fault(
            Level::Refused,
            format!("kind \"{kind}\" must be basic or sequence"),
        ));
    }
    if let Some(f) = obj.get("fits")
        && !f.as_array().is_some_and(|a| a.iter().all(Value::is_string))
    {
        out.push(at.fault(
            Level::Refused,
            format!(
                "\"fits\" is {}, and must be a list of data kinds, as [\"number\"]",
                serde_json::to_string(f).unwrap_or_default().chars().take(40).collect::<String>()
            ),
        ));
    }
    let fits: Vec<&str> = obj
        .get("fits")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    for f in &fits {
        if !KINDS.contains(f) {
            out.push(at.fault(
                Level::Refused,
                format!("fits \"{f}\", which is no data kind"),
            ));
        }
    }
    if kind == "sequence" && fits != ["sequence"] {
        out.push(at.fault(
            Level::Refused,
            "a sequence type fits the data kind sequence only",
        ));
    }
    if kind != "sequence" && fits.contains(&"sequence") {
        out.push(at.fault(
            Level::Refused,
            "fits sequence, which only a type of kind sequence may",
        ));
    }
    match obj.get("drawing") {
        Some(Value::Object(d)) => {
            if let Some(u) = d.get("use").and_then(Value::as_str)
                && !layers.drawings.contains_key(u)
            {
                out.push(at.fault(
                    Level::Refused,
                    format!("uses drawing {u}, which no types.json has"),
                ));
            }
        }
        Some(Value::String(u)) if !layers.drawings.contains_key(u.as_str()) => {
            out.push(at.fault(
                Level::Refused,
                format!("uses drawing {u}, which no types.json has"),
            ));
        }
        _ => {}
    }
    let slots = obj.get("slots").and_then(Value::as_object);
    for (control, c) in controls_of(t) {
        let at = at.of_control(&control);
        if control == NEXT {
            out.push(at.fault(
                Level::Refused,
                "\"next\" is a press target, never a control's name",
            ));
        }
        if let Some(slot) = c.get("slot").and_then(Value::as_str)
            && slots.is_none_or(|s| !s.contains_key(slot))
        {
            out.push(at.fault(
                Level::Refused,
                format!("names slot {slot}, which the type does not have"),
            ));
        }
        let Some(states) = c.get("states") else {
            continue;
        };
        let Some(states) = states.as_object() else {
            out.push(at.fault(Level::Refused, "\"states\" must be an object"));
            continue;
        };
        for (name, s) in states {
            let at = at.of_state(name);
            if name == NEXT {
                out.push(at.fault(
                    Level::Refused,
                    "\"next\" is a press target, never a state's name",
                ));
                continue;
            }
            match s.get("action") {
                Some(Value::Bool(true) | Value::Null) | None => {}
                Some(_) => out.push(at.fault(
                    Level::Refused,
                    "a type's state says only whether it takes an action: true or null",
                )),
            }
            if let Some(is) = s.get("is").and_then(Value::as_str)
                && !matches!(is, "on" | "off" | NEXT)
            {
                out.push(at.fault(
                    Level::Refused,
                    format!("\"is\": \"{is}\" must be on, off or next"),
                ));
            }
            match (kind, s.get("steps")) {
                ("sequence", Some(n)) => {
                    let ok = n
                        .as_u64()
                        .is_some_and(|n| n >= 1 && n as usize <= MAX_STEPS);
                    if !ok {
                        out.push(at.fault(
                            Level::Refused,
                            format!("steps must be a count from 1 to {MAX_STEPS}"),
                        ));
                    }
                }
                (_, Some(_)) => {
                    out.push(at.fault(Level::Refused, "only a sequence type's state has steps"))
                }
                _ => {}
            }
        }
    }
    for b in obj
        .get("textBoxes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(font) = b.get("font").and_then(Value::as_str)
            && !layers.font_known(font)
        {
            out.push(at.fault(
                    Level::Note,
                    format!(
                        "text box {}: font {font} is not in the shared font list, so it draws in the theme's font for its role",
                        b.get("id").map_or_else(String::new, Value::to_string)
                    ),
                ));
        }
    }
    for (i, b) in obj
        .get("textBoxes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        if b.get("id").and_then(Value::as_u64) != Some(i as u64 + 1) {
            out.push(at.fault(
                Level::Refused,
                format!(
                    "text box {} must have id {}: ids count up from 1",
                    i + 1,
                    i + 1
                ),
            ));
        }
    }
}
