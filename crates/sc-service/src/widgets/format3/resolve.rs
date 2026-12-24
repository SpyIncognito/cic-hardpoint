//! Each widget's choices: the types it offers, and for every control and state what a press
//! sends, its hold and its inSeat. A widget's own assignment wins; a state given none takes the
//! data's own action (spec section 3); a state with neither is refused, by name.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::Serialize;
use serde_json::{Map, Value};

use super::layers::{Entry, Layers, Owned, controls_of, kind_of};
use super::{At, Fault, Level, MAIN, MAX_STEPS, NEXT, STAR};
use crate::widgets::{Source, app_value};

/// What a state of a widget sends.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Assigned {
    /// The action as written; one not in actions.json is sent all the same.
    Action { action: String },
    /// A position of the data, under the flip guard: sent once, then waited for.
    Set {
        data: String,
        position: String,
        action: Option<String>,
    },
    /// A switch to the other side of what the game reports.
    Flip { data: String },
    /// A mode's next settable position after the one reported.
    Next { data: String },
    /// A sequence widget run by its lasting id.
    Sequence { sequence: String },
    /// A sequence type's steps, run in order by the executor.
    Steps { steps: Vec<Step> },
    /// Does nothing, on purpose.
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Step {
    Action { action: String },
    Set { data: String, position: String },
    Next { data: String },
    Pause { seconds: f64 },
}

/// One state of a control, as a widget resolves it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StateSend {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is: Option<String>,
    pub send: Assigned,
    /// `widget` when the widget assigned it, `default` when it is the data's own.
    pub from: &'static str,
    /// Entering this state needs the hold: the action it really sends is set to hold.
    pub hold: bool,
    /// Whether it holds turns on what the game reports (a flip or a next whose actions differ).
    #[serde(rename = "holdFollows", skip_serializing_if = "std::ops::Not::not")]
    pub hold_follows: bool,
    /// The words for what it sets: a position's label, else the action's short word.
    pub label: String,
    /// It sends something.
    pub can: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Control {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// The data this control shows and sets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    pub latch: bool,
    /// Its presses work only in a ship's seat: by the action each one uses, or its data's.
    #[serde(rename = "inSeat")]
    pub in_seat: bool,
    pub states: Vec<StateSend>,
}

/// One type a widget offers, under its choice id.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub id: String,
    #[serde(rename = "type")]
    pub type_id: String,
    /// Inline in the widget, not in types.json.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inline: bool,
    pub name: String,
    pub size: Value,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub options: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// The widget's text by box id, over the type's defaults.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub text: Map<String, Value>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub show: Map<String, Value>,
    pub controls: Vec<Control>,
    #[serde(skip)]
    pub type_json: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Widget {
    pub id: String,
    pub name: String,
    pub category: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tip: String,
    pub theme: String,
    pub source: Source,
    pub file: String,
    pub generated: bool,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub data: Value,
    #[serde(rename = "dataKind")]
    pub data_kind: String,
    pub default: Option<String>,
    /// The widget's display greys out of the seat: its data's inSeat (a panel's when every slot's is).
    #[serde(rename = "inSeat")]
    pub in_seat: bool,
    /// A sequence widget's lasting id, which runSequence, the portal and a bezel run it by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sequence: Option<String>,
    pub choices: Vec<Choice>,
    /// What its types read of its data, from actions.json: label, words, positions, unit, scale.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<super::slot::Slot>,
}

impl Widget {
    pub fn choice(&self, id: &str) -> Option<&Choice> {
        self.choices.iter().find(|c| c.id == id)
    }

    /// The steps it runs, from its default choice.
    pub fn steps(&self) -> Option<&[Step]> {
        let choice = self
            .default
            .as_deref()
            .and_then(|d| self.choice(d))
            .or_else(|| self.choices.first())?;
        choice
            .controls
            .iter()
            .flat_map(|c| &c.states)
            .find_map(|s| match &s.send {
                Assigned::Steps { steps } => Some(steps.as_slice()),
                _ => None,
            })
    }
}

impl Control {
    pub fn state(&self, name: &str) -> Option<&StateSend> {
        self.states.iter().find(|s| s.name == name)
    }

    /// What a press on `next` sends: a control with one state that takes an action sends that
    /// state's; one that shows a switch goes to its other side, and one that shows a mode to its
    /// next position, as the game reports them. `None` for a control whose next state is its
    /// last press's (the service keeps that).
    pub fn next_send(&self) -> Option<Assigned> {
        let takes: Vec<&StateSend> = self.states.iter().filter(|s| s.can).collect();
        if let [one] = takes.as_slice() {
            return Some(one.send.clone());
        }
        let data = self.data.clone()?;
        let on_data = |s: &&StateSend| match &s.send {
            Assigned::Set { data: d, .. } => *d == data,
            _ => false,
        };
        if takes.is_empty() || !takes.iter().all(on_data) {
            return None;
        }
        let positions: HashSet<&str> = takes
            .iter()
            .filter_map(|s| match &s.send {
                Assigned::Set { position, .. } => Some(position.as_str()),
                _ => None,
            })
            .collect();
        Some(if positions == HashSet::from(["on", "off"]) {
            Assigned::Flip { data }
        } else {
            Assigned::Next { data }
        })
    }
}

/// What resolving a choice needs to know about its widget.
pub type Resolved = Widget;

/// A data entry as a slot reads it.
struct Data<'a> {
    id: String,
    kind: String,
    entry: Option<&'a Entry>,
}

#[derive(Debug, Clone)]
struct Position {
    name: String,
    label: String,
    /// The action that enters it: a switch's own on or off, else its toggle.
    set: Option<String>,
    /// It has an action of its own, so it counts as settable.
    own: bool,
}

impl Data<'_> {
    fn positions(&self) -> Vec<Position> {
        let Some(e) = self.entry else {
            return Vec::new();
        };
        match self.kind.as_str() {
            "switch" => {
                let toggle = e.str("toggle").map(str::to_owned);
                let side = |key: &str, label: &str, word: &str| Position {
                    name: key.to_owned(),
                    label: e
                        .str(label)
                        .map_or_else(|| word.to_owned(), str::to_uppercase),
                    set: e.str(key).map(str::to_owned).or_else(|| toggle.clone()),
                    own: e.str(key).is_some(),
                };
                vec![side("on", "onLabel", "ON"), side("off", "offLabel", "OFF")]
            }
            "mode" => e
                .json
                .get("positions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|p| {
                    Some(Position {
                        name: p.get("name")?.as_str()?.to_owned(),
                        label: p
                            .get("label")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        set: p.get("set").and_then(Value::as_str).map(str::to_owned),
                        own: p.get("set").is_some_and(Value::is_string),
                    })
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn reported(&self) -> bool {
        self.entry
            .and_then(|e| e.json.get("reported"))
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    fn in_seat(&self) -> bool {
        self.entry.is_some_and(|e| e.flag("inSeat"))
    }
}

fn data_of<'a>(layers: &'a Layers, id: &str) -> Option<Data<'a>> {
    if let Some(e) = layers.data.get(id) {
        return Some(Data {
            id: id.to_owned(),
            kind: e.str("dataKind").unwrap_or("number").to_owned(),
            entry: Some(e),
        });
    }
    if let Some(e) = layers.actions.get(id) {
        return Some(Data {
            id: id.to_owned(),
            kind: "action".to_owned(),
            entry: Some(e),
        });
    }
    app_value(id).map(|a| Data {
        id: id.to_owned(),
        kind: a.kind.to_owned(),
        entry: None,
    })
}

/// An action id: plain letters, digits and `_`, no dots (data ids have dots).
fn looks_like_action(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The closest action id, as a hint for one that is not listed.
fn closest<'a>(layers: &'a Layers, id: &str) -> Option<&'a str> {
    layers
        .actions
        .keys()
        .map(|k| (distance(k, id), k.as_str()))
        .filter(|(d, _)| *d <= id.len() / 3 + 2)
        .min()
        .map(|(_, k)| k)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

pub fn widgets(layers: &Layers, report: &mut Vec<Fault>) -> Vec<Widget> {
    let mut out = Vec::new();
    for w in &layers.widgets {
        if let Some(w) = widget(layers, w, false, report) {
            out.push(w);
        }
    }
    let named: HashSet<String> = layers
        .widgets
        .iter()
        .filter_map(|w| w.json.get("data")?.as_str().map(str::to_owned))
        .chain(layers.widgets.iter().map(|w| w.id.clone()))
        .collect();
    let mut generated = Vec::new();
    for (id, e) in &layers.data {
        if e.json.contains_key("aliasOf") {
            continue;
        }
        let wid = if e.str("dataKind") == Some("list") {
            format!("list.{id}")
        } else {
            id.clone()
        };
        if named.contains(id) || named.contains(&wid) {
            continue;
        }
        generated.push(generated_widget(layers, &wid, id, e));
    }
    for (id, e) in &layers.actions {
        if named.contains(id) {
            continue;
        }
        generated.push(generated_widget(layers, id, id, e));
    }
    for g in &generated {
        let mut faults = Vec::new();
        if let Some(w) = widget(layers, g, true, &mut faults) {
            out.push(w);
        }
        // A generated widget's faults are its catalog entry's, said once there.
        report.extend(faults.into_iter().filter(|f| f.level == Level::Refused));
    }
    // "x" and "seq.x" both run as sequence x; the first loaded keeps it.
    let mut runs: HashMap<String, String> = HashMap::new();
    out.retain(|w| {
        let Some(seq) = &w.sequence else { return true };
        if let Some(first) = runs.get(seq) {
            let why = format!("runs as sequence {seq}, as widget {first} does; give it another id");
            report.push(Fault {
                widget: w.id.clone(),
                ..Fault::file(Level::Refused, &w.file, why)
            });
            return false;
        }
        runs.insert(seq.clone(), w.id.clone());
        true
    });
    let sequences: HashSet<String> = out.iter().filter_map(|w| w.sequence.clone()).collect();
    for w in &out {
        for c in &w.choices {
            for ctl in &c.controls {
                for s in &ctl.states {
                    if let Assigned::Sequence { sequence } = &s.send
                        && !sequences.contains(sequence)
                    {
                        report.push(Fault {
                            level: Level::Note,
                            file: w.file.clone(),
                            widget: w.id.clone(),
                            type_id: c.type_id.clone(),
                            control: if ctl.name == MAIN {
                                String::new()
                            } else {
                                ctl.name.clone()
                            },
                            state: s.name.clone(),
                            reason: format!(
                                "runs sequence {sequence}, which no sequence widget has"
                            ),
                        });
                    }
                }
            }
        }
    }
    out
}

fn generated_widget(layers: &Layers, wid: &str, data: &str, e: &Entry) -> Owned {
    let name = if layers.actions.contains_key(data) {
        layers.action_label(data)
    } else {
        e.str("label")
            .map_or_else(|| readable_action(data), str::to_owned)
    };
    let mut json = Map::new();
    json.insert("name".into(), Value::from(name));
    json.insert(
        "category".into(),
        Value::from(e.str("category").unwrap_or("Ship")),
    );
    json.insert("data".into(), Value::from(data));
    json.insert("types".into(), serde_json::json!({ STAR: {} }));
    Owned {
        id: wid.to_owned(),
        json: Value::Object(json),
        source: e.source,
        file: e.file.clone(),
    }
}

/// `v_power_toggle_thrusters` as "Power toggle thrusters".
pub fn readable_action(id: &str) -> String {
    let words = id
        .strip_prefix("v_")
        .or_else(|| id.strip_prefix("pc_"))
        .unwrap_or(id)
        .replace('_', " ");
    let mut c = words.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn widget(layers: &Layers, w: &Owned, generated: bool, report: &mut Vec<Fault>) -> Option<Widget> {
    let at = At {
        file: w.file.clone(),
        widget: w.id.clone(),
        ..At::default()
    };
    let obj = w.json.as_object()?;
    for k in ["hold", "inSeat", "vehicle"] {
        if obj.contains_key(k) {
            report.push(at.fault(
                Level::Note,
                format!("its \"{k}\" key was dropped and has no effect: it is set on the action or data entry only"),
            ));
        }
    }
    if let Some(from) = obj.get("convertedFrom").and_then(Value::as_str) {
        report.push(at.fault(
            Level::Note,
            format!("is your edited {from} from an older sequences.json, kept beside the built-in one, which a bezel button or board set to {from} still runs"),
        ));
    }
    let data = obj.get("data").cloned().unwrap_or(Value::Null);
    let data_kind = match &data {
        Value::String(id) => match data_of(layers, id) {
            Some(d) => d.kind,
            None if looks_like_action(id) => {
                report.push(at.fault(Level::Note, not_listed(layers, id)));
                "action".to_owned()
            }
            None => {
                report.push(at.fault(
                    Level::Refused,
                    format!("its data {id} is not in actions.json"),
                ));
                return None;
            }
        },
        Value::Object(slots) => {
            for (slot, id) in slots {
                let ok = id.as_str().is_some_and(|id| data_of(layers, id).is_some());
                if !ok {
                    report.push(at.fault(
                        Level::Refused,
                        format!("its {slot} slot names {id}, which is not in actions.json"),
                    ));
                    return None;
                }
            }
            "panel".to_owned()
        }
        Value::Null => "sequence".to_owned(),
        _ => {
            report.push(at.fault(Level::Refused, "\"data\" must be a data id or a slot map"));
            return None;
        }
    };
    // A sequence widget's lasting id is its id, less a leading "seq." (the shipped ones' form).
    let lasting =
        (data_kind == "sequence").then(|| w.id.strip_prefix("seq.").unwrap_or(&w.id).to_owned());
    let entries = obj.get("types").and_then(Value::as_object);
    let Some(entries) = entries else {
        report.push(at.fault(Level::Refused, "has no \"types\""));
        return None;
    };
    let mut choices = Vec::new();
    let mut offered: BTreeSet<String> = BTreeSet::new();
    for (cid, entry) in entries {
        if cid == STAR {
            continue;
        }
        let Some(entry) = entry.as_object() else {
            report.push(at.of_type(cid).fault(Level::Refused, "must be an object"));
            continue;
        };
        if let Some(c) = choice(layers, &at, cid, entry, &data, &data_kind, true, report) {
            offered.insert(c.type_id.clone());
            choices.push(c);
        }
    }
    if entries.contains_key(STAR) {
        let want = choices
            .iter()
            .flat_map(|c| &c.controls)
            .flat_map(|c| &c.states)
            .find_map(|s| match &s.send {
                Assigned::Steps { steps } => Some(steps.len()),
                _ => None,
            })
            .unwrap_or(0);
        let star = entries
            .get(STAR)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        // A drawing the widget's own choices already use is not offered again under `*`.
        let drawn: HashSet<String> = choices
            .iter()
            .filter_map(|c| drawing_use(&c.type_json))
            .collect();
        // `*` offers the other types in the order of their ids.
        for (tid, t) in &layers.types {
            if offered.contains(tid) || choices.iter().any(|c| c.id == *tid) {
                continue;
            }
            if drawing_use(&t.json).is_some_and(|d| drawn.contains(&d)) {
                continue;
            }
            let t = &t.json;
            if data_kind == "sequence" && (kind_of(t) != "sequence" || steps_of(t) < want) {
                continue;
            }
            let mut quiet = Vec::new();
            if let Some(mut c) = choice(
                layers, &at, tid, &star, &data, &data_kind, false, &mut quiet,
            ) {
                if data_kind == "sequence" {
                    // A sequence widget's steps go to every sequence type it is offered on.
                    if let Some(steps) = choices.iter().find_map(sequence_steps) {
                        for s in c.controls.iter_mut().flat_map(|c| &mut c.states) {
                            if matches!(s.send, Assigned::Nothing) && s.can {
                                s.send = Assigned::Steps {
                                    steps: steps.clone(),
                                };
                            }
                        }
                    }
                }
                if quiet.iter().all(|f| f.level != Level::Refused) {
                    offered.insert(c.type_id.clone());
                    choices.push(c);
                }
            }
        }
    }
    if choices.is_empty() && !generated {
        report.push(at.fault(Level::Refused, "offers no type that fits its data"));
        return None;
    }
    let default = obj
        .get("default")
        .and_then(Value::as_str)
        .filter(|d| choices.iter().any(|c| c.id == *d))
        .map(str::to_owned)
        .or_else(|| choices.first().map(|c| c.id.clone()));
    if let Some(d) = obj.get("default").and_then(Value::as_str)
        && !choices.iter().any(|c| c.id == d)
    {
        report.push(at.fault(
            Level::Note,
            format!("its default {d} is not one of its types, so it starts as its first"),
        ));
    }
    let in_seat = match &data {
        Value::String(id) => data_of(layers, id).is_some_and(|d| d.in_seat()),
        Value::Object(slots) => {
            let seats: Vec<bool> = slots
                .values()
                .filter_map(Value::as_str)
                .filter_map(|id| data_of(layers, id))
                .map(|d| d.in_seat())
                .collect();
            !seats.is_empty() && seats.iter().all(|s| *s)
        }
        _ => choices.iter().flat_map(|c| &c.controls).any(|c| c.in_seat),
    };
    Some(Widget {
        id: w.id.clone(),
        name: obj
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&w.id)
            .to_owned(),
        category: obj
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("Ship")
            .to_owned(),
        tip: obj
            .get("tip")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        theme: obj
            .get("theme")
            .and_then(Value::as_str)
            .unwrap_or("default")
            .to_owned(),
        source: w.source,
        file: w.file.clone(),
        generated,
        data,
        data_kind,
        default,
        in_seat,
        sequence: lasting,
        choices,
        slot: None,
    })
    .map(|mut w| {
        w.slot = super::slot::slot_of(layers, &w);
        w
    })
}

fn drawing_use(t: &Value) -> Option<String> {
    match t.get("drawing")? {
        Value::String(u) => Some(u.clone()),
        d => d.get("use")?.as_str().map(str::to_owned),
    }
}

fn sequence_steps(c: &Choice) -> Option<Vec<Step>> {
    c.controls
        .iter()
        .flat_map(|c| &c.states)
        .find_map(|s| match &s.send {
            Assigned::Steps { steps } => Some(steps.clone()),
            _ => None,
        })
}

fn steps_of(t: &Value) -> usize {
    controls_of(t)
        .iter()
        .filter_map(|(_, c)| c.get("states")?.as_object())
        .flat_map(|s| s.values())
        .filter_map(|s| s.get("steps")?.as_u64())
        .max()
        .unwrap_or(0) as usize
}

fn not_listed(layers: &Layers, id: &str) -> String {
    match closest(layers, id) {
        Some(c) => {
            format!("{id} is not in actions.json; it is sent as written (did you mean {c}?)")
        }
        None => format!("{id} is not in actions.json; it is sent as written"),
    }
}

/// Keys of a widget's choice that are not a type's.
const CHOICE_KEYS: &[&str] = &[
    "type", "name", "size", "options", "text", "show", "slot", "states", "controls",
];

#[allow(clippy::too_many_arguments)]
fn choice(
    layers: &Layers,
    at: &At,
    cid: &str,
    entry: &Map<String, Value>,
    data: &Value,
    data_kind: &str,
    explicit: bool,
    report: &mut Vec<Fault>,
) -> Option<Choice> {
    let inline = entry.contains_key("drawing");
    let type_id = if inline {
        cid.to_owned()
    } else {
        entry
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or(cid)
            .to_owned()
    };
    let at = at.of_type(&type_id);
    let mut t = if inline {
        if layers.types.contains_key(cid) {
            report.push(at.fault(
                Level::Refused,
                format!("{cid} is a type in types.json; give yours its own name"),
            ));
            return None;
        }
        let mut t: Map<String, Value> = entry
            .iter()
            .filter(|(k, _)| !matches!(k.as_str(), "type" | "text" | "show" | "slot"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        // An inline type's own states say which take an action; its assignment is in `assign`.
        t.remove("assign");
        Value::Object(t)
    } else {
        match layers.types.get(&type_id) {
            Some(t) => t.json.clone(),
            None => {
                report.push(at.fault(
                    Level::Refused,
                    format!("type {type_id} is not in types.json"),
                ));
                return None;
            }
        }
    };
    for k in ["hold", "inSeat"] {
        if entry.contains_key(k) {
            report.push(at.fault(
                Level::Note,
                format!("its \"{k}\" key was dropped: it is set on the action only"),
            ));
        }
    }
    if !inline {
        for k in entry
            .keys()
            .filter(|k| !CHOICE_KEYS.contains(&k.as_str()) && *k != "hold" && *k != "inSeat")
        {
            report.push(at.fault(
                Level::Note,
                format!("\"{k}\" is not a key of a widget's type entry, so it is not used"),
            ));
        }
    }
    let kind = kind_of(&t).to_owned();
    let on_slot = entry.get("slot").and_then(Value::as_str).map(str::to_owned);
    // A panel's choice that draws one slot reads that slot's data as its own.
    let (shown_data, shown_kind) = match (&on_slot, data) {
        (Some(s), Value::Object(slots)) => match slots.get(s).and_then(Value::as_str) {
            Some(id) => (
                Value::from(id),
                data_of(layers, id).map_or_else(|| "number".to_owned(), |d| d.kind),
            ),
            None => {
                if explicit {
                    report.push(at.fault(
                        Level::Note,
                        format!(
                            "draws slot {s}, which the widget leaves out, so it is not offered"
                        ),
                    ));
                }
                return None;
            }
        },
        _ => (data.clone(), data_kind.to_owned()),
    };
    let fits: Vec<&str> = t
        .get("fits")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let fits_kind = fits.contains(&shown_kind.as_str())
        || (shown_kind == "panel" && fits.contains(&"panel"))
        || (kind == "sequence" && shown_kind == "sequence");
    if !fits_kind {
        if explicit {
            report.push(at.fault(
                Level::Note,
                format!(
                    "fits {}, not {shown_kind}, so it is not offered",
                    fits.join(", ")
                ),
            ));
        }
        return None;
    }
    if let Value::String(id) = &shown_data
        && let Some(needs) = t.get("needs").and_then(Value::as_object)
        && let Some(why) = unmet(layers, id, needs)
    {
        if explicit {
            report.push(at.fault(Level::Note, format!("needs {why}, so it is not offered")));
        }
        return None;
    }
    if shown_kind == "panel"
        && let Some(why) = panel_unfit(layers, &t, data)
    {
        if explicit {
            report.push(at.fault(Level::Note, format!("{why}, so it is not offered")));
        }
        return None;
    }
    if let Some(size) = entry.get("size") {
        t["size"] = size.clone();
    }
    let mut options = Map::new();
    if let Some(Value::Object(o)) = t.get("drawing").and_then(|d| d.get("options")) {
        options.extend(o.clone());
    }
    if let Some(Value::Object(o)) = entry.get("options") {
        options.extend(o.clone());
    }
    let mut controls = Vec::new();
    let mut refused = false;
    for (cname, c) in controls_of(&t) {
        let cat = at.of_control(&cname);
        let slot = c.get("slot").and_then(Value::as_str).map(str::to_owned);
        let cdata = match (&slot, &shown_data) {
            (Some(s), Value::Object(slots)) => {
                slots.get(s).and_then(Value::as_str).map(str::to_owned)
            }
            (Some(_), _) => None,
            (None, Value::String(id)) => Some(id.clone()),
            (None, _) => None,
        };
        // A control on a slot the widget leaves out presses nothing.
        let unfilled = slot.is_some() && cdata.is_none();
        // An action id not in actions.json is pressed as written.
        let d = cdata.as_deref().and_then(|id| {
            data_of(layers, id).or_else(|| {
                looks_like_action(id).then(|| Data {
                    id: id.to_owned(),
                    kind: "action".to_owned(),
                    entry: None,
                })
            })
        });
        let given = if cname == MAIN {
            entry.get("states")
        } else {
            entry
                .get("controls")
                .and_then(|cs| cs.get(&cname))
                .and_then(|c| c.get("states"))
        }
        .and_then(Value::as_object);
        let states = c.get("states").and_then(Value::as_object);
        if let Some(given) = given {
            for name in given.keys() {
                if states.is_none_or(|s| !s.contains_key(name)) {
                    report.push(
                        cat.of_state(name)
                            .fault(Level::Refused, format!("{type_id} has no state {name}")),
                    );
                    refused = true;
                }
            }
        }
        let action_states: Vec<&String> = states
            .into_iter()
            .flatten()
            .filter(|(_, s)| s.get("action") == Some(&Value::Bool(true)))
            .map(|(n, _)| n)
            .collect();
        let mut out = Vec::new();
        let mut seat = d.as_ref().is_some_and(Data::in_seat);
        for (sname, s) in states.into_iter().flatten() {
            let sat = cat.of_state(sname);
            let takes = s.get("action") == Some(&Value::Bool(true));
            let is = s.get("is").and_then(Value::as_str).map(str::to_owned);
            let mine = given.and_then(|g| g.get(sname));
            let (send, from) = if kind == "sequence" && takes {
                let slots = s.get("steps").and_then(Value::as_u64).unwrap_or(0) as usize;
                let steps = mine.and_then(|m| m.get("steps"));
                match steps {
                    Some(steps) => match parse_steps(layers, &sat, steps, slots, report) {
                        Some(steps) => (Assigned::Steps { steps }, "widget"),
                        None => {
                            refused = true;
                            (Assigned::Nothing, "widget")
                        }
                    },
                    None => (Assigned::Nothing, "default"),
                }
            } else {
                let a = mine.and_then(|m| m.get("action"));
                match (takes, a) {
                    (false, Some(a)) if !a.is_null() => {
                        report.push(sat.fault(
                            Level::Refused,
                            format!("is given an action, but {type_id} says this state takes none"),
                        ));
                        refused = true;
                        (Assigned::Nothing, "widget")
                    }
                    (false, _) => (Assigned::Nothing, "default"),
                    (true, Some(a)) => {
                        match assigned(layers, &sat, a, d.as_ref(), &shown_data, report) {
                            Some(x) => (x, "widget"),
                            None => {
                                refused = true;
                                (Assigned::Nothing, "widget")
                            }
                        }
                    }
                    (true, None) if unfilled => (Assigned::Nothing, "default"),
                    (true, None) => {
                        let at = action_states.iter().position(|n| *n == sname);
                        match default_for(sname, is.as_deref(), &action_states, at, d.as_ref()) {
                            Some(x) => (x, "default"),
                            None => {
                                report.push(sat.fault(Level::Refused, "no action and no default"));
                                refused = true;
                                (Assigned::Nothing, "default")
                            }
                        }
                    }
                }
            };
            if let Some(m) = mine.and_then(Value::as_object) {
                for k in ["hold", "inSeat"] {
                    if m.contains_key(k) {
                        report.push(sat.fault(
                            Level::Note,
                            format!("its \"{k}\" key was dropped: it is set on the action only"),
                        ));
                    }
                }
            }
            let (hold, hold_follows) = hold_of(layers, &send);
            seat |= sends_in_seat(layers, &send);
            out.push(StateSend {
                name: sname.clone(),
                is,
                label: label_of(layers, &send, d.as_ref()),
                can: !matches!(send, Assigned::Nothing) || (kind == "sequence" && takes),
                hold,
                hold_follows,
                send,
                from,
            });
        }
        controls.push(Control {
            name: cname,
            slot,
            data: cdata,
            latch: c.get("latch").and_then(Value::as_bool).unwrap_or(false),
            in_seat: seat,
            states: out,
        });
    }
    if refused {
        return None;
    }
    let obj = |k: &str| {
        entry
            .get(k)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    Some(Choice {
        id: cid.to_owned(),
        name: entry
            .get("name")
            .and_then(Value::as_str)
            .or_else(|| t.get("name").and_then(Value::as_str))
            .unwrap_or(cid)
            .to_owned(),
        size: t.get("size").cloned().unwrap_or(Value::Null),
        type_id,
        inline,
        options,
        slot: on_slot,
        text: obj("text"),
        show: obj("show"),
        controls,
        type_json: t,
    })
}

/// Why a type's `needs` fail for a data entry, or `None` when they pass.
fn unmet(layers: &Layers, id: &str, needs: &Map<String, Value>) -> Option<String> {
    let d = data_of(layers, id)?;
    let e = d.entry.map(|e| &e.json);
    let get = |k: &str| e.and_then(|e| e.get(k));
    let positions = d.positions();
    // A number the game sends as a 0..1 fraction, which the service shows as a percentage.
    let percent = get("kind").and_then(Value::as_str) == Some("percent")
        || get("fractionAsPercent").is_some_and(|f| f != &Value::Bool(false));
    for (k, v) in needs {
        let ok = match k.as_str() {
            "settable" => {
                positions.iter().filter(|p| p.own).count() as u64 >= v.as_u64().unwrap_or(0)
            }
            "positions" => positions.len() as u64 <= v.as_u64().unwrap_or(u64::MAX),
            "reported" => d.reported() == v.as_bool().unwrap_or(true),
            "unit" => get("unit") == Some(v),
            "of" => v
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(id))),
            "actions" => v
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(id))),
            "range" => get("scale").is_some_and(|s| {
                let pair = s
                    .as_array()
                    .cloned()
                    .or_else(|| Some(vec![s.get("min")?.clone(), s.get("max")?.clone()]));
                let nums = |a: &[Value]| a.iter().map(|x| x.as_f64()).collect::<Vec<_>>();
                pair.zip(v.as_array())
                    .is_some_and(|(p, want)| nums(&p) == nums(want))
            }),
            "fills" => get("scale").is_some() || percent || v == &Value::Bool(false),
            "percent" => percent || v == &Value::Bool(false),
            "scale" => get("scale").is_some() || v == &Value::Bool(false),
            "flipOnly" => get("flipOnly").unwrap_or(&Value::Bool(false)) == v,
            _ => true,
        };
        if !ok {
            return Some(format!("{k} {v}"));
        }
    }
    None
}

/// Why a panel type does not suit the widget's slots, or `None`.
fn panel_unfit(layers: &Layers, t: &Value, data: &Value) -> Option<String> {
    let slots = t.get("slots").and_then(Value::as_object)?;
    let given = data.as_object()?;
    for (name, kind) in slots {
        let kind = kind.as_str().unwrap_or("");
        let (kind, optional) = kind.strip_suffix('?').map_or((kind, false), |k| (k, true));
        match given.get(name).and_then(Value::as_str) {
            None if optional => {}
            None => return Some(format!("needs its {name} slot, a {kind}")),
            Some(id) => {
                let have = data_of(layers, id).map(|d| d.kind).unwrap_or_default();
                // A switch reads as a flag (on or off), and a switch or mode as a state.
                let ok = have == kind
                    || (kind == "flag" && have == "switch")
                    || (kind == "state" && matches!(have.as_str(), "switch" | "mode"));
                if !ok {
                    return Some(format!("its {name} slot is a {kind}, and {id} is a {have}"));
                }
            }
        }
    }
    if given.keys().any(|k| !slots.contains_key(k)) {
        return Some("has no slot for some of the widget's data".to_owned());
    }
    None
}

/// The data's own action for a state the widget does not assign (spec section 2, in order).
fn default_for(
    name: &str,
    is: Option<&str>,
    action_states: &[&String],
    at: Option<usize>,
    d: Option<&Data>,
) -> Option<Assigned> {
    let d = d?;
    let positions = d.positions();
    let set = |p: &Position| {
        if d.reported() {
            Assigned::Set {
                data: d.id.clone(),
                position: p.name.clone(),
                action: p.set.clone(),
            }
        } else {
            Assigned::Action {
                action: p.set.clone().unwrap_or_default(),
            }
        }
    };
    // `"is": "next"`: the data's next position, as a look's own press sent it in format 2.
    if is == Some(NEXT) {
        return match d.kind.as_str() {
            "action" => Some(Assigned::Action {
                action: d.id.clone(),
            }),
            "switch" if positions.iter().any(|p| p.set.is_some()) => {
                Some(Assigned::Flip { data: d.id.clone() })
            }
            "mode" => Some(Assigned::Next { data: d.id.clone() }),
            _ => None,
        };
    }
    let named = if d.kind == "switch" {
        is.unwrap_or(name)
    } else {
        name
    };
    if let Some(p) = positions
        .iter()
        .find(|p| p.name == named && p.set.is_some())
    {
        return Some(set(p));
    }
    if action_states.len() == 1 {
        return match d.kind.as_str() {
            "action" => Some(Assigned::Action {
                action: d.id.clone(),
            }),
            // Rule 2: the switch's toggle; one with no toggle goes to its other side.
            "switch" => {
                let e = d.entry?;
                match e.str("toggle") {
                    Some(a) => Some(Assigned::Action {
                        action: a.to_owned(),
                    }),
                    None if d.reported() && e.str("on").is_some() && e.str("off").is_some() => {
                        Some(Assigned::Flip { data: d.id.clone() })
                    }
                    None => None,
                }
            }
            "mode" if d.reported() => Some(Assigned::Next { data: d.id.clone() }),
            "mode" => positions
                .iter()
                .find_map(|p| p.set.clone())
                .map(|action| Assigned::Action { action }),
            _ => None,
        };
    }
    if d.kind == "mode" {
        let p = positions.iter().filter(|p| p.set.is_some()).nth(at?)?;
        return Some(set(p));
    }
    None
}

/// The data id and position an action sets, where it sets exactly one reported position.
fn position_set_by(layers: &Layers, action: &str) -> Option<(String, String)> {
    let mut found = None;
    for id in layers.data.keys() {
        let Some(d) = data_of(layers, id) else {
            continue;
        };
        if !matches!(d.kind.as_str(), "switch" | "mode") || !d.reported() {
            continue;
        }
        for p in d
            .positions()
            .iter()
            .filter(|p| p.set.as_deref() == Some(action))
        {
            if found.is_some() {
                return None;
            }
            found = Some((id.clone(), p.name.clone()));
        }
    }
    found
}

/// A widget's assignment, one of the five forms (spec section 3).
fn assigned(
    layers: &Layers,
    at: &At,
    a: &Value,
    d: Option<&Data>,
    data: &Value,
    report: &mut Vec<Fault>,
) -> Option<Assigned> {
    match a {
        Value::Null => Some(Assigned::Nothing),
        Value::String(action) => {
            if sc_core::engine::actions::is_excluded(action) {
                report.push(at.fault(Level::Refused, format!("{action} is never sent")));
                return None;
            }
            if !layers.actions.contains_key(action) {
                report.push(at.fault(Level::Note, not_listed(layers, action)));
            }
            // Sent as written; `{"set": …}` is the form that goes through the flip guard.
            Some(Assigned::Action {
                action: action.clone(),
            })
        }
        Value::Object(o) => {
            // A panel's form names its slot.
            let slot_data;
            let d = match o.get("slot").and_then(Value::as_str) {
                Some(slot) => {
                    let id = data.get(slot).and_then(Value::as_str);
                    slot_data = id.and_then(|id| data_of(layers, id));
                    if slot_data.is_none() {
                        report.push(at.fault(
                            Level::Refused,
                            format!("names slot {slot}, which the widget does not fill"),
                        ));
                        return None;
                    }
                    slot_data.as_ref()
                }
                None => d,
            };
            if let Some(pos) = o.get("set").and_then(Value::as_str) {
                let (d, pos) = match pos.rsplit_once('.') {
                    Some((id, p)) if data_of(layers, id).is_some() => (data_of(layers, id), p),
                    _ => (
                        d.map(|d| Data {
                            id: d.id.clone(),
                            kind: d.kind.clone(),
                            entry: d.entry,
                        }),
                        pos,
                    ),
                };
                let Some(d) = d else {
                    report.push(at.fault(
                        Level::Refused,
                        format!("sets {pos}, but has no data with positions"),
                    ));
                    return None;
                };
                let Some(p) = d.positions().into_iter().find(|p| p.name == pos) else {
                    report
                        .push(at.fault(Level::Refused, format!("{} has no position {pos}", d.id)));
                    return None;
                };
                if p.set.is_none() {
                    report.push(at.fault(
                        Level::Refused,
                        format!("{} {pos} cannot be set from here", d.id),
                    ));
                    return None;
                }
                return Some(Assigned::Set {
                    data: d.id.clone(),
                    position: p.name,
                    action: p.set,
                });
            }
            if o.get("next") == Some(&Value::Bool(true)) {
                return match d {
                    Some(d) if d.kind == "mode" => Some(Assigned::Next { data: d.id.clone() }),
                    _ => {
                        report.push(at.fault(
                            Level::Refused,
                            "next goes to a mode's next position; this data is no mode",
                        ));
                        None
                    }
                };
            }
            if let Some(s) = o.get("sequence").and_then(Value::as_str) {
                return Some(Assigned::Sequence {
                    sequence: s.to_owned(),
                });
            }
            report.push(at.fault(Level::Refused, "an assignment is an action id, {\"set\": …}, {\"next\": true}, {\"sequence\": …} or null"));
            None
        }
        _ => {
            report.push(at.fault(Level::Refused, "an assignment is an action id, {\"set\": …}, {\"next\": true}, {\"sequence\": …} or null"));
            None
        }
    }
}

fn parse_steps(
    layers: &Layers,
    at: &At,
    steps: &Value,
    slots: usize,
    report: &mut Vec<Fault>,
) -> Option<Vec<Step>> {
    let Some(list) = steps.as_array() else {
        report.push(at.fault(Level::Refused, "steps must be a list"));
        return None;
    };
    if list.len() > slots.min(MAX_STEPS) {
        report.push(at.fault(
            Level::Refused,
            format!("has {} steps, and its type takes {slots}", list.len()),
        ));
        return None;
    }
    let mut out = Vec::new();
    let mut ok = true;
    for (i, s) in list.iter().enumerate() {
        let step_at = |why: String| at.fault(Level::Refused, format!("step {}: {why}", i + 1));
        let step = match s {
            Value::String(a) => {
                if !layers.actions.contains_key(a) {
                    report.push(at.fault(
                        Level::Note,
                        format!("step {}: {}", i + 1, not_listed(layers, a)),
                    ));
                }
                Some(Step::Action { action: a.clone() })
            }
            Value::Object(o) if o.contains_key("pause") => match o["pause"].as_f64() {
                Some(p) if (0.0..=60.0).contains(&p) => Some(Step::Pause { seconds: p }),
                _ => {
                    report.push(step_at("a pause is 0 to 60 seconds".into()));
                    None
                }
            },
            Value::Object(o) if o.contains_key("set") => {
                let target = o["set"].as_str().unwrap_or_default();
                match target.rsplit_once('.') {
                    Some((id, p))
                        if data_of(layers, id)
                            .is_some_and(|d| d.positions().iter().any(|x| x.name == p)) =>
                    {
                        Some(Step::Set {
                            data: id.to_owned(),
                            position: p.to_owned(),
                        })
                    }
                    _ => {
                        report.push(step_at(format!("sets {target}, which is no data's position (write <data id>.<position>)")));
                        None
                    }
                }
            }
            // `{"next": true}` is the master mode's next position; `{"next": "<mode id>"}` names
            // another mode.
            Value::Object(o) if o.contains_key("next") => {
                let id = match &o["next"] {
                    Value::Bool(true) => Some("master_mode"),
                    v => v.as_str(),
                };
                match id.and_then(|id| data_of(layers, id)) {
                    Some(d) if d.kind == "mode" => Some(Step::Next { data: d.id }),
                    _ => {
                        report.push(step_at(format!("next names {}, which is not a mode (write {{\"next\": true}} or {{\"next\": \"<mode id>\"}})", o["next"])));
                        None
                    }
                }
            }
            Value::Object(o) if o.contains_key("sequence") => {
                report.push(step_at("a step may not be another sequence".into()));
                None
            }
            _ => {
                report.push(step_at("a step is an action id, {\"set\": …}, {\"next\": true} or {\"pause\": seconds}".into()));
                None
            }
        };
        let Some(step) = step else {
            ok = false;
            continue;
        };
        let sends = match &step {
            Step::Next { data } => data_of(layers, data)
                .map(|d| d.positions().into_iter().filter_map(|p| p.set).collect())
                .unwrap_or_default(),
            s => step_action(layers, s).into_iter().collect::<Vec<_>>(),
        };
        if let Some(a) = sends.into_iter().find(|a| layers.holds(a)) {
            report.push(step_at(format!(
                "{a} is set to hold, so it cannot be a sequence step"
            )));
            ok = false;
            continue;
        }
        out.push(step);
    }
    ok.then_some(out)
}

/// The action a step sends: its own, or the one that enters the position it sets.
pub fn step_action(layers: &Layers, s: &Step) -> Option<String> {
    match s {
        Step::Action { action } => Some(action.clone()),
        Step::Set { data, position } => {
            data_of(layers, data)?
                .positions()
                .into_iter()
                .find(|p| p.name == *position)?
                .set
        }
        Step::Next { .. } | Step::Pause { .. } => None,
    }
}

/// Every action a send may make.
pub fn may_send(layers: &Layers, a: &Assigned) -> Vec<String> {
    match a {
        Assigned::Action { action } => vec![action.clone()],
        Assigned::Set { action, .. } => action.iter().cloned().collect(),
        Assigned::Flip { data } => data_of(layers, data)
            .map(|d| d.positions().into_iter().filter_map(|p| p.set).collect())
            .unwrap_or_default(),
        // A mode's next sends its toggle (the master mode's cycle) while no position is reported.
        Assigned::Next { data } => data_of(layers, data)
            .map(|d| {
                let mut sends: Vec<String> =
                    d.positions().into_iter().filter_map(|p| p.set).collect();
                sends.extend(d.entry.and_then(|e| e.str("toggle")).map(str::to_owned));
                sends
            })
            .unwrap_or_default(),
        Assigned::Steps { steps } => steps
            .iter()
            .filter_map(|s| step_action(layers, s))
            .collect(),
        Assigned::Sequence { .. } | Assigned::Nothing => Vec::new(),
    }
}

/// A state's hold: the action it really sends holds. A flip or a next whose actions differ holds
/// as what the game reports decides; a sequence never holds.
fn hold_of(layers: &Layers, a: &Assigned) -> (bool, bool) {
    match a {
        Assigned::Steps { .. } | Assigned::Sequence { .. } | Assigned::Nothing => (false, false),
        Assigned::Flip { .. } | Assigned::Next { .. } => {
            let holds: Vec<bool> = may_send(layers, a)
                .iter()
                .map(|x| layers.holds(x))
                .collect();
            let follows = holds.contains(&true) && holds.contains(&false);
            (!follows && holds.contains(&true), follows)
        }
        _ => (may_send(layers, a).iter().any(|x| layers.holds(x)), false),
    }
}

fn sends_in_seat(layers: &Layers, a: &Assigned) -> bool {
    match a {
        Assigned::Set { data, .. } | Assigned::Flip { data } | Assigned::Next { data } => {
            data_of(layers, data).is_some_and(|d| d.in_seat())
                || may_send(layers, a).iter().any(|x| layers.action_in_seat(x))
        }
        Assigned::Steps { steps } => steps.iter().any(|s| match s {
            Step::Set { data, .. } | Step::Next { data } => {
                data_of(layers, data).is_some_and(|d| d.in_seat())
            }
            Step::Action { action } => layers.action_in_seat(action),
            Step::Pause { .. } => false,
        }),
        _ => may_send(layers, a).iter().any(|x| layers.action_in_seat(x)),
    }
}

/// What a state says it sets: the catalog label of the position, else the action's short word;
/// an action named on its own and set to hold keeps its catalog name. A set always says its
/// position, held or not, so a rocker's side reads UNLOCK, not the action's whole name.
fn label_of(layers: &Layers, a: &Assigned, d: Option<&Data>) -> String {
    let action_words = |action: &str| match layers.actions.get(action) {
        Some(e) if e.flag("hold") => layers.action_label(action),
        Some(e) => e
            .str("short")
            .map(str::to_owned)
            .or_else(|| e.str("label").map(str::to_uppercase))
            .unwrap_or_else(|| readable_action(action).to_uppercase()),
        None => readable_action(action).to_uppercase(),
    };
    let position_label = |data: &str, position: &str| {
        data_of(layers, data)?
            .positions()
            .into_iter()
            .find(|p| p.name == position)
            .map(|p| p.label)
    };
    match a {
        Assigned::Action { action } => match position_set_by(layers, action) {
            Some((data, position)) if !layers.holds(action) => {
                position_label(&data, &position).unwrap_or_else(|| action_words(action))
            }
            _ => action_words(action),
        },
        Assigned::Set { data, position, .. } => {
            position_label(data, position).unwrap_or_else(|| position.to_uppercase())
        }
        Assigned::Flip { data } | Assigned::Next { data } => d
            .filter(|d| d.id == *data)
            .and_then(|d| d.entry)
            .and_then(|e| e.str("short").or_else(|| e.str("label")))
            .unwrap_or_default()
            .to_owned(),
        _ => String::new(),
    }
}
