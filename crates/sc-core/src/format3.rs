//! The catalog as format 3 keeps it (docs/widget-format-v3.md): actions.json, with `actions` by
//! name and `data` by id. Each entry is a format 1 catalog entry whole, with `dataKind` naming the
//! list it belongs in, `category` its add-list heading and, on an action, `gameCategory` the
//! game's category. They are read here into the lists the core keeps, for the shipped file and
//! the player's alike, so a player's entries are checked by the catalog's own rules. A switch
//! entry that names a value `kind` is a value too (format 1 had the two under one id).

use serde_json::{Map, Value, json};

/// The format 1 list each data kind's entries belong in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Values,
    Toggles,
    Modes,
    Lists,
}

impl List {
    pub fn of(data_kind: &str) -> Option<Self> {
        match data_kind {
            "number" | "flag" | "text" | "state" => Some(Self::Values),
            "switch" => Some(Self::Toggles),
            "mode" => Some(Self::Modes),
            "list" => Some(Self::Lists),
            _ => None,
        }
    }
}

/// A value's keys that a switch does not have ([`crate::state::ValueEntry`]).
const VALUE_ONLY_KEYS: [&str; 11] = [
    "kind",
    "gauge",
    "enumText",
    "unit",
    "fractionAsPercent",
    "sentinelText",
    "words",
    "integer",
    "derive",
    "aliasOf",
    "scale",
];

/// A switch's keys that a value does not have ([`crate::engine::catalog::ToggleDef`]).
const TOGGLE_ONLY_KEYS: [&str; 12] = [
    "toggle",
    "on",
    "off",
    "field",
    "onWhen",
    "offWhen",
    "movingOnWhen",
    "movingOffWhen",
    "support",
    "onLabel",
    "offLabel",
    "reported",
];

/// Entries by id, in file order.
type Entries = Vec<(String, Map<String, Value>)>;

/// Entries split into the format 1 lists, each in its given order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Split {
    pub values: Vec<Value>,
    pub toggles: Vec<Value>,
    pub modes: Vec<Value>,
    pub lists: Vec<Value>,
    pub actions: Vec<Value>,
    pub enum_texts: Map<String, Value>,
    /// Data entries whose `dataKind` no list takes, as (id, why).
    pub unplaced: Vec<(String, String)>,
}

impl Split {
    /// `actions` and `data` as actions.json gives them (or several files, merged by id).
    pub fn of<'a>(
        actions: impl IntoIterator<Item = (&'a String, &'a Map<String, Value>)>,
        data: impl IntoIterator<Item = (&'a String, &'a Map<String, Value>)>,
        enum_texts: &Map<String, Value>,
    ) -> Self {
        let mut out = Self {
            enum_texts: enum_texts.clone(),
            ..Self::default()
        };
        for (name, e) in actions {
            let mut e = e.clone();
            let heading = e.remove("category");
            if let Some(game) = e.remove("gameCategory") {
                e.insert("category".into(), game);
            }
            if let Some(h) = heading {
                e.insert("group".into(), h);
            }
            e.insert("name".into(), Value::from(name.clone()));
            out.actions.push(Value::Object(e));
        }
        for (id, e) in data {
            let mut e = e.clone();
            let kind = e.remove("dataKind");
            let Some(list) = kind.as_ref().and_then(Value::as_str).and_then(List::of) else {
                let why = match kind {
                    Some(k) => format!("dataKind {k} is not one the catalog reads"),
                    None => "has no dataKind".to_owned(),
                };
                out.unplaced.push((id.clone(), why));
                continue;
            };
            if let Some(h) = e.remove("category") {
                e.insert("group".into(), h);
            }
            if list == List::Toggles && e.contains_key("kind") {
                // A value and a switch with one id are one entry: it reads as both.
                let value = e
                    .iter()
                    .filter(|(k, _)| !TOGGLE_ONLY_KEYS.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .chain([("id".to_owned(), Value::from(id.clone()))])
                    .collect();
                out.values.push(Value::Object(value));
                e.retain(|k, _| !VALUE_ONLY_KEYS.contains(&k.as_str()));
            }
            if list == List::Modes {
                // A mode's `toggle` is format 3's: the press to its next position while the game
                // reports none, which the service sends.
                e.remove("toggle");
            }
            e.insert("id".into(), Value::from(id.clone()));
            let to = match list {
                List::Values => &mut out.values,
                List::Toggles => &mut out.toggles,
                List::Modes => &mut out.modes,
                List::Lists => &mut out.lists,
            };
            to.push(Value::Object(e));
        }
        out
    }

    /// A whole actions.json: its `actions`, `data` and `enumTexts`.
    pub fn of_file(text: &str) -> Result<Self, String> {
        let file: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let map = |key: &str| -> Result<Map<String, Value>, String> {
            match file.get(key) {
                None => Ok(Map::new()),
                Some(Value::Object(m)) => Ok(m.clone()),
                Some(_) => Err(format!("{key} is not an object")),
            }
        };
        let entries = |key: &str| -> Result<Entries, String> {
            map(key)?
                .into_iter()
                .map(|(k, v)| match v {
                    Value::Object(e) => Ok((k, e)),
                    _ => Err(format!("{key}.{k} is not an object")),
                })
                .collect()
        };
        let (actions, data) = (entries("actions")?, entries("data")?);
        Ok(Self::of(
            actions.iter().map(|(k, v)| (k, v)),
            data.iter().map(|(k, v)| (k, v)),
            &map("enumTexts")?,
        ))
    }

    pub fn values_text(&self) -> String {
        json!({ "format": 1, "enumTexts": self.enum_texts, "values": self.values }).to_string()
    }

    pub fn states_text(&self) -> String {
        json!({ "format": 1, "toggles": self.toggles, "modes": self.modes }).to_string()
    }

    pub fn actions_text(&self) -> String {
        json!({ "format": 1, "actions": self.actions }).to_string()
    }

    pub fn lists_text(&self) -> String {
        json!({ "format": 1, "lists": self.lists }).to_string()
    }

    /// The id of the entry at `index` of a format 1 list, by the list's key in its file.
    pub fn id_at(&self, list: &str, index: usize) -> Option<(&'static str, &str)> {
        let (layer, entries, key) = match list {
            "values" => ("data", &self.values, "id"),
            "toggles" => ("data", &self.toggles, "id"),
            "modes" => ("data", &self.modes, "id"),
            "lists" => ("data", &self.lists, "id"),
            "actions" => ("actions", &self.actions, "name"),
            _ => return None,
        };
        Some((layer, entries.get(index)?.get(key)?.as_str()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Shipped;

    fn shipped_split() -> Split {
        Split::of_file(crate::shipped::ACTIONS.text).unwrap()
    }

    /// The shipped actions.json is the catalog the core reads: 97 values, 24 switches, 2 modes, 3
    /// lists and 191 actions, as the format 1 files gave them before format 3. A value and a switch
    /// that shared an id there (power.weapons, say) are one data entry, read as both.
    #[test]
    fn the_shipped_actions_json_reads_as_the_format_1_catalog_did() {
        let s = shipped_split();
        assert!(s.unplaced.is_empty(), "{:?}", s.unplaced);
        let sh = Shipped::built_in();
        assert!(sh.fallbacks.is_empty(), "{:?}", sh.fallbacks);
        let counts = (
            sh.values.len(),
            sh.toggles.len(),
            sh.modes.len(),
            sh.lists.len(),
            sh.actions.len(),
        );
        assert_eq!(counts, (97, 24, 2, 3, 191));
        let twins: Vec<&str> = sh
            .values
            .iter()
            .filter(|v| sh.toggle_by_id(&v.id).is_some())
            .map(|v| v.id.as_str())
            .collect();
        assert_eq!(twins.len(), 11, "{twins:?}");
        let weapons = sh.value_def("power.weapons").unwrap();
        assert_eq!(weapons.kind, crate::state::ValueKind::Bool);
        assert_eq!(weapons.words, Some(("ON".into(), "OFF".into())));
        assert!(weapons.shareable, "the fleet's Power field needs it");
        let doors = sh.value_def("ship.doors").unwrap();
        assert!(doors.enum_text.is_some());
        let toggle = sh.toggle_by_id("ship.doors").unwrap();
        assert_eq!(toggle.on_label.as_deref(), Some("Open"));
        let eject = sh.actions.iter().find(|a| a.name == "v_eject").unwrap();
        assert_eq!(eject.hold, Some(true));
        assert!(
            eject
                .group
                .as_deref()
                .is_some_and(|g| g.starts_with("Actions"))
        );
    }

    #[test]
    fn a_switch_that_names_a_value_kind_reads_as_both() {
        let data: Map<String, Value> = serde_json::from_value(json!({
            "x.flag": { "dataKind": "switch", "kind": "bool", "words": ["UP", "DOWN"],
                        "label": "Flag", "short": "F", "path": "a.b", "toggle": "v_t",
                        "onWhen": [true], "offWhen": [false], "shareable": true },
            "x.plain": { "dataKind": "switch", "label": "Plain", "short": "P", "path": "a.c",
                         "toggle": "v_p", "onWhen": [true], "offWhen": [false] },
        }))
        .unwrap();
        let entries: Vec<(String, Map<String, Value>)> = data
            .iter()
            .map(|(k, v)| (k.clone(), v.as_object().unwrap().clone()))
            .collect();
        let s = Split::of([], entries.iter().map(|(k, v)| (k, v)), &Map::new());
        assert_eq!(s.toggles.len(), 2);
        assert_eq!(s.values.len(), 1);
        assert_eq!(s.values[0]["id"], "x.flag");
        assert_eq!(s.values[0]["words"], json!(["UP", "DOWN"]));
        assert!(s.values[0].get("toggle").is_none());
        assert!(s.toggles[0].get("kind").is_none());
        let (values, _) = crate::state::values::parse_shipped(&s.values_text()).unwrap();
        let (toggles, _) = crate::engine::modes::parse_shipped(&s.states_text()).unwrap();
        assert!(values[0].shareable && toggles[0].shareable);
    }

    #[test]
    fn an_entry_of_no_known_kind_is_set_aside_with_its_reason() {
        let data: Map<String, Value> = serde_json::from_value(json!({
            "x.smell": { "dataKind": "smell", "path": "a.b" },
            "x.none": { "path": "a.c" },
            "x.mode": { "dataKind": "mode", "toggle": "v_cycle", "category": "Mine" },
        }))
        .unwrap();
        let entries: Vec<(String, Map<String, Value>)> = data
            .iter()
            .map(|(k, v)| (k.clone(), v.as_object().unwrap().clone()))
            .collect();
        let s = Split::of([], entries.iter().map(|(k, v)| (k, v)), &Map::new());
        assert_eq!(s.unplaced.len(), 2);
        assert!(
            s.unplaced
                .iter()
                .any(|(id, why)| id == "x.none" && why == "has no dataKind")
        );
        assert_eq!(s.modes[0]["group"], "Mine");
        assert!(s.modes[0].get("toggle").is_none());
        assert_eq!(s.id_at("modes", 0), Some(("data", "x.mode")));
    }
}
