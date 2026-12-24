//! A widget's slot: what its types read of its data, from actions.json (and the app's own
//! values), in the shape format 2's slot had, so the page draws from the widget alone. The live
//! reading comes through the page's values; this is everything else.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use super::layers::{Entry, Layers};
use super::resolve::Widget;
use crate::widgets::app_value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SlotPosition {
    pub name: String,
    pub label: String,
    pub settable: bool,
    pub reported: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Slot {
    /// The data kind it is drawn as: number, flag, text, state, switch, mode, action, list,
    /// sequence, or `panel:<type>`.
    #[serde(rename = "type")]
    pub kind: String,
    /// value, state (a switch or mode), action, list, sequence or panel.
    pub data: &'static str,
    pub of: String,
    pub label: String,
    pub short: String,
    /// A push's word: the entry's short word, else its label in capitals.
    pub word: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub positions: Vec<SlotPosition>,
    pub reported: bool,
    #[serde(rename = "flipOnly")]
    pub flip_only: bool,
    /// Every action it may send is set to hold.
    pub hold: bool,
    pub confirm: bool,
    #[serde(rename = "inSeat")]
    pub in_seat: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<(f64, f64)>,
    #[serde(rename = "hasFraction", skip_serializing_if = "std::ops::Not::not")]
    pub has_fraction: bool,
    pub shareable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slots: Option<BTreeMap<String, Slot>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<usize>,
}

impl Slot {
    fn empty(kind: &str, data: &'static str, of: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            data,
            of: of.to_owned(),
            label: String::new(),
            short: String::new(),
            word: String::new(),
            unit: None,
            decimals: None,
            positions: Vec::new(),
            reported: true,
            flip_only: false,
            hold: false,
            confirm: false,
            in_seat: false,
            fields: None,
            scale: None,
            has_fraction: false,
            shareable: false,
            slots: None,
            optional: false,
            steps: None,
        }
    }

    fn named(mut self, label: &str, short: Option<&str>) -> Self {
        self.label = label.to_owned();
        self.short = short.map_or_else(|| label.to_uppercase(), str::to_owned);
        self.word = self.short.clone();
        self
    }
}

fn data_word(kind: &str) -> &'static str {
    match kind {
        "switch" | "mode" => "state",
        "action" => "action",
        "list" => "list",
        "sequence" => "sequence",
        k if k.starts_with("panel") => "panel",
        _ => "value",
    }
}

fn scale_of(e: &Entry) -> Option<(f64, f64)> {
    let s = e.json.get("scale")?;
    match s {
        Value::Array(a) => Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)),
        _ => Some((s.get("min")?.as_f64()?, s.get("max")?.as_f64()?)),
    }
}

/// The slot of one data id, or `None` when neither actions.json nor the app has it.
fn data_slot(layers: &Layers, id: &str) -> Option<Slot> {
    if let Some(e) = layers.data.get(id) {
        let kind = e.str("dataKind").unwrap_or("number");
        let label = e.str("label").unwrap_or(id);
        let mut s = Slot::empty(kind, data_word(kind), id).named(label, e.str("short"));
        s.in_seat = e.flag("inSeat");
        s.shareable = e.flag("shareable");
        s.reported = e
            .json
            .get("reported")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        match kind {
            "switch" => {
                let toggle = e.str("toggle");
                let side = |p: &str, word_key: &str, word: &str| SlotPosition {
                    name: p.to_owned(),
                    label: e
                        .str(word_key)
                        .map_or_else(|| word.to_owned(), str::to_uppercase),
                    settable: e.str(p).is_some(),
                    reported: true,
                };
                s.positions = vec![side("on", "onLabel", "ON"), side("off", "offLabel", "OFF")];
                s.flip_only = e.str("on").is_none() && e.str("off").is_none();
                let sets: Vec<&str> = ["on", "off"]
                    .iter()
                    .filter_map(|p| e.str(p).or(toggle))
                    .collect();
                s.hold = !sets.is_empty() && sets.iter().all(|a| layers.holds(a));
            }
            "mode" => {
                let positions = e.json.get("positions").and_then(Value::as_array);
                let mut sets = Vec::new();
                for p in positions.into_iter().flatten() {
                    let set = p.get("set").and_then(Value::as_str);
                    sets.extend(set);
                    s.positions.push(SlotPosition {
                        name: p
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        label: p
                            .get("label")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        settable: set.is_some(),
                        reported: true,
                    });
                }
                s.hold = !sets.is_empty() && sets.iter().all(|a| layers.holds(a));
            }
            "list" => {
                s.fields = e
                    .json
                    .get("fields")
                    .and_then(Value::as_object)
                    .map(|f| f.keys().cloned().collect());
            }
            _ => {
                s.unit = e.str("unit").map(str::to_owned);
                s.decimals = e.flag("integer").then_some(0);
                s.scale = scale_of(e);
                s.has_fraction = e.str("kind") == Some("percent")
                    || e.json
                        .get("fractionAsPercent")
                        .is_some_and(|f| f != &Value::Bool(false));
            }
        }
        s.confirm = s.hold;
        return Some(s);
    }
    if let Some(e) = layers.actions.get(id) {
        let label = layers.action_label(id);
        let mut s = Slot::empty("action", "action", id).named(&label, e.str("short"));
        s.reported = false;
        s.hold = e.flag("hold");
        s.confirm = s.hold;
        s.in_seat = e.flag("inSeat");
        return Some(s);
    }
    app_value(id).map(|a| Slot::empty(a.kind, "value", id).named(a.label, Some(a.short)))
}

/// The widget's slot. Its label is the widget's name, unless the player renamed the entry.
pub fn slot_of(layers: &Layers, w: &Widget) -> Option<Slot> {
    let renamed = |id: &str| {
        layers
            .data
            .get(id)
            .or_else(|| layers.actions.get(id))
            .is_some_and(|e| e.overridden && e.json.contains_key("label"))
    };
    let mut slot = match &w.data {
        Value::String(id) => match data_slot(layers, id) {
            Some(s) => s,
            // An action id not in actions.json, sent as written.
            None if w.data_kind == "action" => Slot::empty("action", "action", id),
            None => return None,
        },
        Value::Object(given) => {
            let choice = w
                .default
                .as_deref()
                .and_then(|d| w.choice(d))
                .or_else(|| w.choices.first())?;
            let kinds = choice.type_json.get("slots").and_then(Value::as_object);
            let mut slots = BTreeMap::new();
            for (name, kind) in kinds.into_iter().flatten() {
                let kind = kind.as_str().unwrap_or("");
                let (kind, optional) = kind.strip_suffix('?').map_or((kind, false), |k| (k, true));
                let mut sub = match given.get(name).and_then(Value::as_str) {
                    Some(id) => {
                        let mut sub = data_slot(layers, id)?;
                        sub.kind = kind.to_owned();
                        sub
                    }
                    None if optional => {
                        let mut s = Slot::empty(kind, data_word(kind), "");
                        s.reported = false;
                        s
                    }
                    None => return None,
                };
                sub.optional = optional;
                slots.insert(name.clone(), sub);
            }
            let filled: Vec<&Slot> = slots.values().filter(|s| !s.of.is_empty()).collect();
            let mut s = Slot::empty(&format!("panel:{}", choice.type_id), "panel", &w.id)
                .named(&w.name, None);
            s.shareable = !filled.is_empty() && filled.iter().all(|s| s.shareable);
            s.in_seat = !filled.is_empty() && filled.iter().all(|s| s.in_seat);
            s.slots = Some(slots);
            s
        }
        _ => {
            // A sequence widget, run by its lasting id.
            let of = w.sequence.clone().unwrap_or_else(|| w.id.clone());
            let mut s = Slot::empty("sequence", "sequence", &of).named(&w.name, None);
            s.in_seat = w.in_seat;
            s.steps = w.steps().map(<[_]>::len);
            return Some(s);
        }
    };
    let id = slot.of.clone();
    if !renamed(&id) && !w.name.is_empty() {
        slot.label = w.name.clone();
    }
    Some(slot)
}
