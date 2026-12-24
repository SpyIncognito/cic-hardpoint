//! Modes from the shipped actions.json data: a state the game reports as one of several
//! enum values, with a set action per position where the game has one. The NAV/SCM master mode
//! and the operator mode (QTM, SCAN, FLT, GUN) are the two the file has. A reported value that is
//! none of the positions (stealth, missile, mining) is shown as itself, never as a position.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::catalog::{MASTER_MODE, MasterMode, ToggleDef, ToggleDefOf};
use crate::catalog::Catalog;
use crate::js;
use crate::state::{Freshness, StateModel};

/// The newest states file format this build reads.
pub const STATES_FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    /// The name a widget presses it by, e.g. "nav".
    pub name: String,
    pub label: String,
    /// The enum name the game reports for it.
    pub value: String,
    /// The game action that sets it; `None` where the game has none, so it cannot be pressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModeDef {
    pub id: String,
    pub label: String,
    /// Where the reported value is in the frame.
    pub path: String,
    /// Shown and set only while in a ship's seat (`"inSeat"`; `"vehicle"` is the older name, still
    /// read). Left out, false; a player's entry for a shipped id keeps the shipped key.
    #[serde(
        default,
        rename = "inSeat",
        alias = "vehicle",
        skip_serializing_if = "Option::is_none"
    )]
    pub in_seat: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spooled: Option<String>,
    pub positions: Vec<Position>,
    /// A player's mode only: where the ship's data shows the ship has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<String>,
    /// Offered for sharing with the fleet (decision K); the player still chooses what is sent.
    #[serde(default)]
    pub shareable: bool,
    /// The add list's heading for its widget; by its id's first part when the file gives none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

impl ModeDef {
    pub fn position(&self, name: &str) -> Option<&Position> {
        self.positions.iter().find(|p| p.name == name)
    }

    /// The next settable position after `now`, in order, going round.
    pub fn next_after(&self, now: &str) -> Option<&Position> {
        let at = self
            .positions
            .iter()
            .position(|p| p.name == now)
            .unwrap_or(0);
        self.positions
            .iter()
            .cycle()
            .skip(at + 1)
            .take(self.positions.len())
            .find(|p| p.set.is_some())
    }

    /// The position the game reports, by its enum name.
    pub fn position_of(&self, reported: &str) -> Option<&Position> {
        self.positions.iter().find(|p| p.value == reported)
    }

    pub fn set_actions(&self) -> impl Iterator<Item = &str> {
        self.positions.iter().filter_map(|p| p.set.as_deref())
    }

    /// Whether it is shown and set only while in a ship's seat.
    pub fn seated(&self) -> bool {
        self.in_seat.unwrap_or(false)
    }

    pub fn is_master_mode(&self) -> bool {
        self.path == MASTER_MODE.path
    }
}

/// A states file: on/off toggles and modes of several positions.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "S: Deserialize<'de>"))]
pub struct StatesFile<S> {
    pub format: u32,
    #[serde(default = "Vec::new")]
    pub toggles: Vec<ToggleDefOf<S>>,
    #[serde(default)]
    pub modes: Vec<ModeDef>,
}

/// A states file's toggles and modes, or why it cannot be read.
pub fn parse_states<'a, S: Deserialize<'a>>(text: &'a str) -> Result<StatesFile<S>, String> {
    let file: StatesFile<S> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if file.format != STATES_FORMAT {
        return Err(format!(
            "format {} is not one this version reads (format {STATES_FORMAT})",
            file.format
        ));
    }
    Ok(file)
}

/// A shipped states file's toggles and modes, every path a telemetry path.
pub(crate) fn parse_shipped(text: &str) -> Result<(Vec<ToggleDef>, Vec<ModeDef>), String> {
    let file = parse_states::<String>(text)?;
    let toggles = file
        .toggles
        .iter()
        .map(|t| (t.id.as_str(), t.path.as_str()));
    let modes = file.modes.iter().flat_map(|m| {
        let spooled = m.spooled.as_deref().map(|s| (m.id.as_str(), s));
        [(m.id.as_str(), m.path.as_str())]
            .into_iter()
            .chain(spooled)
    });
    for (id, path) in toggles.chain(modes) {
        crate::telemetry::check_path(path).map_err(|e| format!("{id}: {e}"))?;
    }
    Ok((file.toggles, file.modes))
}

impl Catalog {
    /// Every mode the shipped states file has, in its order.
    pub fn modes(&self) -> &[ModeDef] {
        &self.shipped.modes
    }

    /// A shipped mode by id.
    pub fn mode_by_id(&self, id: &str) -> Option<&ModeDef> {
        self.shipped.mode_by_id(id)
    }

    /// The catalog value's text for an enum name at `path`, else the name itself.
    fn catalog_text(&self, path: &str, name: &str) -> String {
        self.values()
            .iter()
            .find(|d| d.path == path)
            .and_then(|d| d.enum_text.as_ref())
            .and_then(|texts| texts.iter().find(|(n, _)| n == name))
            .map_or_else(|| name.to_owned(), |(_, text)| text.clone())
    }

    /// What a widget bound to this mode can show: a shipped mode or toggle as the player's
    /// override reads it, else the player's own.
    pub fn view_mode(&self, state: &StateModel, id: &str) -> Option<ModeView> {
        if let Some(m) = self.mode_by_id(id) {
            return Some(self.view_mode_of(state, self.override_mode(id).unwrap_or(m)));
        }
        if let Some(t) = self.toggle_by_id(id) {
            return Some(self.override_toggle(id).unwrap_or(t).view_as_mode(state));
        }
        if let Some(m) = self.player.mode(id) {
            return Some(self.view_mode_of(state, m));
        }
        self.player.toggle(id).map(|t| t.view_as_mode(state))
    }

    /// What a widget bound to `m` can show.
    pub fn view_mode_of(&self, state: &StateModel, m: &ModeDef) -> ModeView {
        let view = |freshness| ModeView {
            id: m.id.clone(),
            label: m.label.clone(),
            freshness,
            position: None,
            raw: None,
            raw_text: None,
            spooled: None,
            moving_to: None,
        };
        if m.seated() && !state.in_vehicle() {
            return view(Freshness::Absent);
        }
        let r = state.read(&m.path, None);
        let Some(reported) = r.value.filter(|_| r.freshness == Freshness::Fresh) else {
            return view(r.freshness);
        };
        let reported = js::to_display_string(reported);
        let spooled = m
            .spooled
            .as_deref()
            .map(|path| state.read(path, None))
            .filter(|s| s.freshness == Freshness::Fresh)
            .and_then(|s| s.value.and_then(Value::as_bool));
        match m.position_of(&reported) {
            Some(p) => ModeView {
                position: Some(p.name.clone()),
                spooled,
                ..view(r.freshness)
            },
            None => ModeView {
                raw_text: Some(self.catalog_text(&m.path, &reported)),
                raw: Some(reported),
                spooled,
                ..view(r.freshness)
            },
        }
    }
}

/// A master mode position as the existing master-mode code knows it.
pub fn master_mode_of(position: &Position) -> Option<MasterMode> {
    MASTER_MODE.read(Some(&Value::String(position.value.clone())))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "mode", rename_all = "camelCase")]
pub struct ModeView {
    pub id: String,
    pub label: String,
    pub freshness: Freshness,
    /// The reported position's name; `None` when it is not known or is none of the positions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
    /// The value the game reports when it is none of the positions, e.g. a stealth or scanning
    /// mode, as the game names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    /// `raw` as the value catalog shows it ("STEALTH", "SCANNING"), else as the game names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spooled: Option<bool>,
    /// A toggle read as a mode: the position it is moving to (gear deploying is `on`).
    #[serde(rename = "movingTo", skip_serializing_if = "Option::is_none")]
    pub moving_to: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::current;
    use serde_json::json;
    use std::collections::HashSet;

    fn view_mode(state: &StateModel, id: &str) -> Option<ModeView> {
        current().view_mode(state, id)
    }

    fn seated(state: Value) -> StateModel {
        let mut s = StateModel::default();
        s.ingest(&state);
        s
    }

    #[test]
    fn the_master_mode_in_the_file_is_the_master_mode_the_core_reads_and_sets() {
        let cat = current();
        let m = cat.mode_by_id("master_mode").unwrap();
        assert!(m.is_master_mode());
        assert_eq!(m.positions.len(), 2);
        let nav = m.position("nav").unwrap();
        let scm = m.position("scm").unwrap();
        assert_eq!(master_mode_of(nav), Some(MasterMode::Nav));
        assert_eq!(master_mode_of(scm), Some(MasterMode::Scm));
        assert_eq!(nav.set.as_deref(), MASTER_MODE.set(MasterMode::Nav));
        assert_eq!(scm.set.as_deref(), MASTER_MODE.set(MasterMode::Scm));
    }

    #[test]
    fn every_set_action_is_one_the_game_lists_and_none_needs_a_hold() {
        let cat = current();
        let ids: HashSet<_> = cat.modes().iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids.len(), cat.modes().len());
        for m in cat.modes() {
            assert!((2..=4).contains(&m.positions.len()), "{}", m.id);
            let names: HashSet<_> = m.positions.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(names.len(), m.positions.len(), "{}", m.id);
            for a in m.set_actions() {
                assert!(
                    cat.game_action(a).is_some(),
                    "{a} is not in the game's list"
                );
                assert!(!cat.default_hold(a), "{a}");
            }
        }
    }

    #[test]
    fn the_operator_mode_has_four_positions_and_no_missile_position() {
        let cat = current();
        let m = cat.mode_by_id("operator_mode").unwrap();
        let named: Vec<_> = m
            .positions
            .iter()
            .map(|p| (p.label.as_str(), p.set.as_deref()))
            .collect();
        assert_eq!(
            named,
            [
                ("QTM", Some("v_set_quantum_mode")),
                ("SCAN", Some("v_set_scan_mode")),
                ("FLT", Some("v_set_flight_mode")),
                ("GUN", Some("v_set_guns_mode")),
            ]
        );
        // The game lists no set action for missile mode; it stays read-only.
        assert!(m.position_of("ACTOR_OPERATOR_MODE_MISSILE").is_none());
        assert!(cat.game_action("v_set_missile_mode").is_none());
    }

    #[test]
    fn shows_the_position_or_none_of_these_with_the_raw_name() {
        let ship = |mode: &str| {
            seated(
                json!({ "vehicle": { "state": { "name": "Ship", "master_mode": { "mode": mode, "spooled": true } } } }),
            )
        };
        let v = view_mode(&ship("VEHICLE_MASTER_MODE_SCM"), "master_mode").unwrap();
        assert_eq!(
            (v.position.as_deref(), v.raw, v.spooled),
            (Some("scm"), None, Some(true))
        );
        let v = view_mode(&ship("VEHICLE_MASTER_MODE_STEALTH"), "master_mode").unwrap();
        assert_eq!(
            (v.position, v.raw.as_deref()),
            (None, Some("VEHICLE_MASTER_MODE_STEALTH"))
        );
        let v = view_mode(&StateModel::default(), "master_mode").unwrap();
        assert_eq!(
            (v.freshness, v.position, v.raw),
            (Freshness::Absent, None, None)
        );

        let actor = |mode: &str| {
            seated(
                json!({ "vehicle": { "state": { "name": "Ship" } }, "actor": { "state": { "operator_mode": mode } } }),
            )
        };
        let v = view_mode(&actor("ACTOR_OPERATOR_MODE_COMBAT"), "operator_mode").unwrap();
        assert_eq!(v.position.as_deref(), Some("gun"));
        // Operator mode is a seat's (inSeat): on foot the game's FLT is not shown.
        let on_foot = seated(
            json!({ "actor": { "state": { "operator_mode": "ACTOR_OPERATOR_MODE_FLIGHT" } } }),
        );
        let v = view_mode(&on_foot, "operator_mode").unwrap();
        assert_eq!((v.freshness, v.position), (Freshness::Absent, None));
        let v = view_mode(&actor("ACTOR_OPERATOR_MODE_SCANNING"), "operator_mode").unwrap();
        assert_eq!(v.position.as_deref(), Some("scan"));
        let v = view_mode(&actor("ACTOR_OPERATOR_MODE_MISSILE"), "operator_mode").unwrap();
        assert_eq!(
            (v.position, v.raw.as_deref()),
            (None, Some("ACTOR_OPERATOR_MODE_MISSILE"))
        );
        assert!(view_mode(&StateModel::default(), "nope").is_none());
    }

    #[test]
    fn serializes_as_the_page_reads_it() {
        let s = seated(
            json!({ "vehicle": { "state": { "name": "Ship" } }, "actor": { "state": { "operator_mode": "ACTOR_OPERATOR_MODE_MINING" } } }),
        );
        assert_eq!(
            serde_json::to_value(view_mode(&s, "operator_mode").unwrap()).unwrap(),
            json!({ "kind": "mode", "id": "operator_mode", "label": "Operator mode", "freshness": "fresh", "raw": "ACTOR_OPERATOR_MODE_MINING", "rawText": "MINING" })
        );
    }

    #[test]
    fn a_newer_or_unknown_states_file_is_refused() {
        let err = parse_states::<String>(r#"{ "format": 2, "modes": [] }"#).unwrap_err();
        assert!(err.contains("format 2"), "{err}");
        assert!(parse_states::<String>(r#"{ "format": 1, "modes": [], "extra": 1 }"#).is_err());
    }
}
