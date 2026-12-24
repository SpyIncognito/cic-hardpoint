//! The add list's headings (catalog/groups.json): the ones shown first and the ones shown last,
//! each in order, with any other between them by name; new words for a heading; and the words for
//! each of the game's action categories. The player's own catalog/groups.json adds to the shipped
//! one and may rename: its headings come first in their list, and its words win.
//!
//! A catalog entry names its heading with its own `"group"` key; one without it is headed by its
//! id's first part (format2.rs), a list by Lists, and an action by Actions and its category.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::catalog::Catalog;

const FORMAT: u64 = 1;
/// The heading of the game's actions, each shown as "Actions: <its category>".
pub const ACTIONS: &str = "Actions";
/// The most headings in a list, and words in a table.
pub const MAX_ENTRIES: usize = 200;
const MAX_HEADING: usize = 40;
const MAX_CATEGORY: usize = 64;
const KEYS: [&str; 5] = ["format", "order", "last", "rename", "categories"];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Groups {
    /// Shown first, in this order.
    pub order: Vec<String>,
    /// Shown last, in this order.
    pub last: Vec<String>,
    /// A heading's own words, by the heading a catalog entry or widget gives.
    pub rename: BTreeMap<String, String>,
    /// An action category's words, by the game's id for it.
    pub categories: BTreeMap<String, String>,
}

/// What a groups file left out, at its key (`order[2]`, `categories.player`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub key: String,
    pub reason: String,
}

/// A heading: plain text the page shows, never markup.
pub fn check_heading(text: &str) -> Result<(), String> {
    if text.trim().is_empty() || text.chars().count() > MAX_HEADING {
        return Err(format!("a heading is 1 to {MAX_HEADING} characters"));
    }
    if text.contains(['<', '>']) {
        return Err("a heading must be plain text (no < or >)".into());
    }
    Ok(())
}

fn check_category(id: &str) -> Result<(), String> {
    let plain = id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if (1..=MAX_CATEGORY).contains(&id.len()) && plain {
        Ok(())
    } else {
        Err(format!(
            "a category is the game's id for it: letters, digits and _, up to {MAX_CATEGORY}"
        ))
    }
}

/// A groups file, each entry that does not read left out with its reason. A file that is not a
/// JSON object of format 1 gives nothing.
pub fn parse(text: &str) -> (Groups, Vec<Refused>) {
    let mut refused = Vec::new();
    let mut refuse = |key: String, reason: String| refused.push(Refused { key, reason });
    let mut groups = Groups::default();
    let obj = match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(obj)) => obj,
        Ok(_) => {
            refuse(String::new(), "is not a JSON object".into());
            return (groups, refused);
        }
        Err(e) => {
            refuse(String::new(), format!("is not JSON: {e}"));
            return (groups, refused);
        }
    };
    match obj.get("format").and_then(Value::as_u64) {
        Some(FORMAT) => {}
        Some(n) => {
            let reason = format!("format {n} is not one this version reads (format {FORMAT})");
            refuse("format".into(), reason);
            return (groups, refused);
        }
        None => {
            refuse(
                "format".into(),
                "is missing; this file says \"format\": 1".into(),
            );
            return (groups, refused);
        }
    }
    for k in obj.keys().filter(|k| !KEYS.contains(&k.as_str())) {
        refuse(k.clone(), "is not a key of this file".into());
    }
    groups.order = headings(&obj, "order", &mut refuse);
    groups.last = headings(&obj, "last", &mut refuse);
    groups.rename = table(&obj, "rename", check_heading, &mut refuse);
    groups.categories = table(&obj, "categories", check_category, &mut refuse);
    (groups, refused)
}

fn headings(
    obj: &Map<String, Value>,
    key: &str,
    refuse: &mut impl FnMut(String, String),
) -> Vec<String> {
    let list = match obj.get(key) {
        None => return Vec::new(),
        Some(Value::Array(list)) if list.len() <= MAX_ENTRIES => list,
        Some(_) => {
            refuse(
                key.into(),
                format!("must be a list of at most {MAX_ENTRIES} headings"),
            );
            return Vec::new();
        }
    };
    let mut out: Vec<String> = Vec::new();
    for (i, item) in list.iter().enumerate() {
        let checked = match item.as_str() {
            Some(h) if out.iter().any(|o| o == h) => Err(format!("{h} is listed twice")),
            Some(h) => check_heading(h).map(|()| h.to_owned()),
            None => Err("a heading is text".into()),
        };
        match checked {
            Ok(h) => out.push(h),
            Err(reason) => refuse(format!("{key}[{i}]"), reason),
        }
    }
    out
}

fn table(
    obj: &Map<String, Value>,
    key: &str,
    check_key: fn(&str) -> Result<(), String>,
    refuse: &mut impl FnMut(String, String),
) -> BTreeMap<String, String> {
    let map = match obj.get(key) {
        None => return BTreeMap::new(),
        Some(Value::Object(map)) if map.len() <= MAX_ENTRIES => map,
        Some(_) => {
            refuse(
                key.into(),
                format!("must be an object of at most {MAX_ENTRIES} words"),
            );
            return BTreeMap::new();
        }
    };
    let mut out = BTreeMap::new();
    for (k, v) in map {
        let checked = check_key(k).and_then(|()| match v.as_str() {
            Some(words) => check_heading(words).map(|()| words.to_owned()),
            None => Err("the words are text".into()),
        });
        match checked {
            Ok(words) => {
                out.insert(k.clone(), words);
            }
            Err(reason) => refuse(format!("{key}.{k}"), reason),
        }
    }
    out
}

/// The shipped groups file, refused whole if any entry does not read.
pub(crate) fn parse_shipped(text: &str) -> Result<Groups, String> {
    let (groups, refused) = parse(text);
    match refused.first() {
        None => Ok(groups),
        Some(r) if r.key.is_empty() => Err(r.reason.clone()),
        Some(r) => Err(format!("{}: {}", r.key, r.reason)),
    }
}

impl Groups {
    /// These with the player's `mine` over them.
    pub fn with(&self, mine: &Groups) -> Groups {
        let named = |h: &String| mine.order.contains(h) || mine.last.contains(h);
        let after = |own: &[String], shipped: &[String]| {
            let rest = shipped.iter().filter(|h| !named(h)).cloned();
            own.iter().cloned().chain(rest).collect()
        };
        let mut rename = self.rename.clone();
        rename.extend(mine.rename.clone());
        let mut categories = self.categories.clone();
        categories.extend(mine.categories.clone());
        Groups {
            order: after(&mine.order, &self.order),
            last: after(&mine.last, &self.last),
            rename,
            categories,
        }
    }

    /// A heading as shown: its own words where the files give some.
    pub fn shown(&self, heading: &str) -> String {
        self.rename
            .get(heading)
            .cloned()
            .unwrap_or_else(|| heading.to_owned())
    }

    /// An action category's words, else its id made readable: "vehicle_new_thing" reads
    /// "Vehicle new thing".
    pub fn category(&self, id: &str) -> String {
        if let Some(words) = self.categories.get(id) {
            return words.clone();
        }
        let words = id.replace('_', " ").trim().to_lowercase();
        let mut chars = words.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    }

    /// The heading of a game action with no group of its own: "Actions: Lights".
    pub fn action_heading(&self, category: &str) -> String {
        let actions = self.shown(ACTIONS);
        if category.is_empty() {
            return actions;
        }
        format!("{actions}: {}", self.category(category))
    }

    /// What the page orders headings by: the lists in the words they are shown in.
    pub fn as_shown(&self) -> Groups {
        let shown = |list: &[String]| list.iter().map(|h| self.shown(h)).collect();
        Groups {
            order: shown(&self.order),
            last: shown(&self.last),
            ..self.clone()
        }
    }
}

impl Catalog {
    /// The shipped groups with the player's over them.
    pub fn groups(&self) -> Groups {
        self.shipped.groups.with(&self.player.groups)
    }

    /// The heading a catalog value, toggle or mode names with its `"group"` key: the player's
    /// for a shipped id, else the entry's own.
    pub fn group_of(&self, id: &str) -> Option<&str> {
        let renamed = self
            .player
            .relabels
            .get(id)
            .and_then(|r| r.group.as_deref());
        renamed
            .or_else(|| self.value_def(id).and_then(|v| v.group.as_deref()))
            .or_else(|| self.toggle_by_id(id).and_then(|t| t.group.as_deref()))
            .or_else(|| self.mode_by_id(id).and_then(|m| m.group.as_deref()))
            .or_else(|| self.player.value(id).and_then(|v| v.group.as_deref()))
            .or_else(|| self.player.toggle(id).and_then(|t| t.group.as_deref()))
            .or_else(|| self.player.mode(id).and_then(|m| m.group.as_deref()))
    }

    /// The heading a list's `"group"` key names.
    pub fn list_group(&self, id: &str) -> Option<&str> {
        self.list_by_id(id).and_then(|l| l.group.as_deref())
    }

    /// The heading an action's `"group"` key names: the player's actions file's, else the
    /// shipped one's.
    pub fn action_group(&self, name: &str) -> Option<&str> {
        self.player
            .actions
            .iter()
            .chain(&self.shipped.actions)
            .find(|a| a.name == name && a.group.is_some())
            .and_then(|a| a.group.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reasons(text: &str) -> Vec<String> {
        parse(text)
            .1
            .into_iter()
            .map(|r| format!("{}: {}", r.key, r.reason))
            .collect()
    }

    #[test]
    fn the_shipped_file_reads_with_the_headings_in_their_order() {
        let g = parse_shipped(crate::shipped::GROUPS.text).unwrap();
        assert_eq!(
            g.order,
            [
                "Flight", "Ship", "Power", "Weapons", "Actor", "Location", "Session"
            ]
        );
        assert_eq!(g.last, ["Lists", "Actions"]);
        assert_eq!(g.category("player_emotes"), "Emotes");
        assert_eq!(g.category("vehicle_new_thing"), "Vehicle new thing");
        assert_eq!(g.action_heading("seat_general"), "Actions: Seat");
    }

    #[test]
    fn a_players_file_adds_headings_first_and_its_words_win() {
        let shipped = parse_shipped(crate::shipped::GROUPS.text).unwrap();
        let (mine, refused) = parse(
            r#"{ "format": 1, "order": ["My group", "Power"], "last": ["Actions"],
                 "rename": { "Flight": "Flying" }, "categories": { "seat_general": "Chair" } }"#,
        );
        assert_eq!(refused, []);
        let g = shipped.with(&mine);
        assert_eq!(
            g.order,
            [
                "My group", "Power", "Flight", "Ship", "Weapons", "Actor", "Location", "Session"
            ]
        );
        assert_eq!(g.last, ["Actions", "Lists"]);
        assert_eq!(g.shown("Flight"), "Flying");
        assert_eq!(g.as_shown().order[2], "Flying");
        assert_eq!(g.action_heading("seat_general"), "Actions: Chair");
    }

    #[test]
    fn a_bad_entry_is_left_out_with_its_key_and_reason() {
        let got = reasons(
            r#"{ "format": 1, "order": ["Ok", "<b>", 3, "Ok", ""], "rename": { "A": 1 },
                 "categories": { "bad id": "X", "fine": "Fine" }, "colours": {} }"#,
        );
        assert_eq!(
            got,
            [
                "colours: is not a key of this file",
                "order[1]: a heading must be plain text (no < or >)",
                "order[2]: a heading is text",
                "order[3]: Ok is listed twice",
                "order[4]: a heading is 1 to 40 characters",
                "rename.A: the words are text",
                "categories.bad id: a category is the game's id for it: letters, digits and _, up to 64",
            ]
        );
        assert_eq!(
            parse("{ \"format\": 1, \"order\": [\"Ok\"] }").0.order,
            ["Ok"]
        );
        assert!(reasons("[]")[0].contains("not a JSON object"));
        assert!(reasons("{ \"format\": 2 }")[0].contains("format 2"));
        assert!(parse_shipped("{ \"format\": 1, \"order\": [1] }").is_err());
    }
}
