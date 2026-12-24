//! Lists the game reports as data (data of kind list in actions.json): a path to an array and
//! the fields each item has. A look draws a list with `repeat` and `each`; which list is the
//! widget's data.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::catalog::Catalog;
use crate::js;
use crate::state::{Freshness, StateModel};

pub const LISTS_FORMAT: u32 = 1;
/// Items read from one list; the rest are left out.
pub const MAX_ITEMS: usize = 64;
/// A text field as the game sends it, cut to what a row can show.
pub const MAX_TEXT: usize = 40;
/// The field an item the game sends as a plain value (a number, text or flag, not an object)
/// is read as: `shields.faces` is a repeated float, each face's level its `value`.
pub const SCALAR_FIELD: &str = "value";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    Text,
    Number,
    Flag,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListDef {
    pub id: String,
    pub label: String,
    pub short: String,
    pub path: String,
    /// Each item's fields, by the game's own key.
    pub fields: BTreeMap<String, FieldKind>,
    /// Offered for sharing with the fleet (decision K); the player still chooses what is sent.
    #[serde(default)]
    pub shareable: bool,
    /// Shown only while in a ship's seat; left out, false.
    #[serde(default, rename = "inSeat")]
    pub in_seat: bool,
    /// The add list's heading for its widget; Lists when the file gives none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListsFile {
    format: u32,
    lists: Vec<ListDef>,
}

pub fn parse_lists(text: &str) -> Result<Vec<ListDef>, String> {
    let file: ListsFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if file.format != LISTS_FORMAT {
        return Err(format!(
            "format {} is not one this version reads (format {LISTS_FORMAT})",
            file.format
        ));
    }
    for l in &file.lists {
        crate::telemetry::check_path(&l.path).map_err(|e| format!("{}: {e}", l.id))?;
    }
    Ok(file.lists)
}

impl Catalog {
    /// Every list as the app reads it: the shipped ones in their order, each through the player's
    /// entry where they have one, then the player's own.
    pub fn lists(&self) -> Vec<&ListDef> {
        let shipped = self
            .shipped
            .lists
            .iter()
            .map(|l| self.player.list(&l.id).unwrap_or(l));
        let added = self
            .player
            .lists
            .iter()
            .filter(|l| !self.shipped.lists.iter().any(|s| s.id == l.id));
        shipped.chain(added).collect()
    }

    pub fn list_by_id(&self, id: &str) -> Option<&ListDef> {
        self.player
            .list(id)
            .or_else(|| self.shipped.lists.iter().find(|l| l.id == id))
    }
}

/// The list's items as the game reports them now, each with only its declared fields; `None`
/// while the game does not report it, fresh.
pub fn read_list(state: &StateModel, list: &ListDef) -> Option<Vec<Map<String, Value>>> {
    if list.in_seat && !state.in_vehicle() {
        return None;
    }
    let r = state.read(&list.path, None);
    let items = r
        .value
        .filter(|_| r.freshness == Freshness::Fresh)?
        .as_array()?;
    Some(
        items
            .iter()
            .take(MAX_ITEMS)
            .map(|item| {
                list.fields
                    .iter()
                    .filter_map(|(name, kind)| {
                        let v = if item.is_object() {
                            item.get(name)?
                        } else if name == SCALAR_FIELD && !item.is_array() {
                            item
                        } else {
                            return None;
                        };
                        let v = match kind {
                            FieldKind::Text => Value::from(js::utf16_prefix(&js_text(v), MAX_TEXT)),
                            FieldKind::Number => serde_json::Number::from_f64(js::to_number(v))
                                .map_or(Value::Null, Value::Number),
                            FieldKind::Flag => Value::Bool(v.as_bool()?),
                        };
                        Some((name.clone(), v))
                    })
                    .collect()
            })
            .collect(),
    )
}

fn js_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_shipped_lists_read_and_weapons_is_one() {
        let cat = Catalog::built_in();
        let w = cat.list_by_id("weapons").expect("weapons is shipped");
        assert_eq!(w.path, "weapons.weapons");
        assert_eq!(w.fields.get("name"), Some(&FieldKind::Text));
    }

    #[test]
    fn a_list_that_names_another_source_or_reads_a_file_path_is_refused() {
        let list = |extra: (&str, &str)| {
            let mut l = json!({ "id": "kills", "label": "Kills", "short": "K",
                "path": "actor.state.kills", "fields": { "name": "text" } });
            l[extra.0] = json!(extra.1);
            json!({ "format": 1, "lists": [l] }).to_string()
        };
        assert!(parse_lists(&list(("label", "Kills"))).is_ok());
        let source = parse_lists(&list(("source", "Game.log"))).unwrap_err();
        assert!(source.contains("source"), "{source}");
        let path = parse_lists(&list(("path", "../logs/Game.log"))).unwrap_err();
        assert!(path.contains("is not a telemetry path"), "{path}");
    }

    #[test]
    fn a_list_of_plain_values_reads_each_as_its_value_field() {
        let mut s = StateModel::new(crate::state::StateModelOptions::default());
        s.ingest(&json!({ "vehicle": { "shields": { "level": 1, "faces": [1, 0.5, -3, null] } } }));
        let faces: ListDef =
            serde_json::from_value(json!({ "id": "shields.faces", "label": "Shield faces",
            "short": "FACES", "path": "vehicle.shields.faces", "fields": { "value": "number" } }))
            .unwrap();
        let items = read_list(&s, &faces).unwrap();
        let values: Vec<Option<&Value>> = items.iter().map(|i| i.get("value")).collect();
        assert_eq!(values.len(), 4);
        assert_eq!(
            &values[..3],
            [Some(&json!(1.0)), Some(&json!(0.5)), Some(&json!(-3.0))]
        );
        // A field other than `value` reads nothing from a plain item.
        let named: ListDef = serde_json::from_value(json!({ "id": "f", "label": "F", "short": "F",
            "path": "vehicle.shields.faces", "fields": { "level": "number" } }))
        .unwrap();
        assert!(read_list(&s, &named).unwrap().iter().all(Map::is_empty));
    }

    #[test]
    fn a_list_keeps_only_its_fields() {
        let mut s = StateModel::new(crate::state::StateModelOptions::default());
        s.ingest(&json!({ "weapons": { "weapons": [
            { "name": "CF-337 Panther", "is_powered": true, "ready_to_fire": false, "secret": 1 }
        ] } }));
        let cat = Catalog::built_in();
        let weapons = cat.list_by_id("weapons").unwrap();
        assert!(
            read_list(&s, weapons).is_none(),
            "a ship's list reads nothing on foot"
        );
        s.ingest(&json!({ "vehicle": { "state": { "name": "Ship" } } }));
        let items = read_list(&s, cat.list_by_id("weapons").unwrap()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].get("name"), Some(&json!("CF-337 Panther")));
        assert_eq!(items[0].get("is_powered"), Some(&json!(true)));
        assert!(!items[0].contains_key("secret"));
    }
}
