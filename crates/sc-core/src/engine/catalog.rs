//! What the core knows about the game's actions: which ones flip a state it can read (so a key
//! can show the real state and "set" can act only when needed), and which ones need a confirm.
//! Action names are the game's own ("v_toggle_landing_system"), the same names the keybinding
//! catalog uses after the action map prefix.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::modes::{ModeDef, ModeView, Position};
use crate::catalog::Catalog;
use crate::state::{Freshness, Reading, StateModel};

/// An on/off state the core can read and the actions that change it. Its state is read by
/// comparing the value at `path` (or that value's `field`) with the listed values. `S` is
/// `String` for the states files and `&str` where a test writes one in place.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    bound(deserialize = "S: Deserialize<'de>")
)]
pub struct ToggleDefOf<S> {
    pub id: S,
    pub label: S,
    /// Short text for a key.
    pub short: S,
    /// The game action that flips it.
    pub toggle: S,
    /// Explicit set actions, where the game has them.
    #[serde(default)]
    pub on: Option<S>,
    #[serde(default)]
    pub off: Option<S>,
    /// Where the state is in the frame, and its proto3 default inside a present section.
    pub path: S,
    #[serde(default)]
    pub fallback: Option<Value>,
    /// Read this field of the message at `path`: a missing field, or an empty message (which the
    /// game sends as a list), reads as null.
    #[serde(default)]
    pub field: Option<S>,
    pub on_when: Vec<Value>,
    pub off_when: Vec<Value>,
    /// Moving towards on or off (gear deploying, say).
    #[serde(default)]
    pub moving_on_when: Vec<Value>,
    #[serde(default)]
    pub moving_off_when: Vec<Value>,
    /// A player's state only: where the ship's data shows the ship has it.
    #[serde(default)]
    pub support: Option<S>,
    /// The positions' own words, where On and Off would read oddly (gear: Down and Up).
    #[serde(default)]
    pub on_label: Option<S>,
    #[serde(default)]
    pub off_label: Option<S>,
    /// Whether the game reports the state at all; a push on one it does not report sends the
    /// plain flip.
    #[serde(default = "reported")]
    pub reported: bool,
    /// Offered for sharing with the fleet (decision K); the player still chooses what is sent.
    #[serde(default)]
    pub shareable: bool,
    /// Shown and pressed only while in a ship's seat (`"inSeat"`; `"vehicle"` is read too). Left
    /// out, false; a player's entry for a shipped id keeps the shipped key.
    #[serde(default, alias = "vehicle")]
    pub in_seat: Option<bool>,
    /// The add list's heading for its widget; by its id's first part when the file gives none.
    #[serde(default)]
    pub group: Option<S>,
}

const fn reported() -> bool {
    true
}

/// A toggle, from a states file.
pub type ToggleDef = ToggleDefOf<String>;

impl<S: AsRef<str>> ToggleDefOf<S> {
    /// Every action that changes this state: the toggle, then the set actions the game has.
    pub fn actions(&self) -> impl Iterator<Item = &str> {
        [Some(&self.toggle), self.on.as_ref(), self.off.as_ref()]
            .into_iter()
            .flatten()
            .map(AsRef::as_ref)
    }

    /// The value the lists are compared with; `None` when there is none to read.
    fn compared<'v>(&self, v: Option<&'v Value>) -> Option<&'v Value> {
        const NULL: &Value = &Value::Null;
        let v = v?;
        match (self.field.as_ref().map(AsRef::as_ref), v) {
            (None, v) => Some(v),
            (Some(field), Value::Object(fields)) => Some(fields.get(field).unwrap_or(NULL)),
            (Some(_), Value::Array(_)) => Some(NULL),
            (Some(_), _) => None,
        }
    }

    fn pick(&self, v: Option<&Value>, on: &[Value], off: &[Value]) -> Option<bool> {
        let v = self.compared(v)?;
        if on.contains(v) {
            Some(true)
        } else if off.contains(v) {
            Some(false)
        } else {
            None
        }
    }

    /// True on, false off, `None` when the value does not say.
    pub fn is_on(&self, v: Option<&Value>) -> Option<bool> {
        self.pick(v, &self.on_when, &self.off_when)
    }

    /// Moving towards on (true) or off (false); `None` when settled or not known.
    pub fn moving_to(&self, v: Option<&Value>) -> Option<bool> {
        self.pick(v, &self.moving_on_when, &self.moving_off_when)
    }

    /// The reading's freshness, then on and moving to, which are known only while it is fresh.
    fn reading(&self, state: &StateModel) -> (Freshness, Option<bool>, Option<bool>) {
        let r = state.read(self.path.as_ref(), self.fallback.as_ref());
        if r.freshness != Freshness::Fresh {
            return (r.freshness, None, None);
        }
        (r.freshness, self.is_on(r.value), self.moving_to(r.value))
    }

    /// Whether it is shown and pressed only while in a ship's seat.
    pub fn seated(&self) -> bool {
        self.in_seat.unwrap_or(false)
    }

    /// Whether the state can be seen moving at all.
    pub fn has_moving(&self) -> bool {
        !self.moving_on_when.is_empty() || !self.moving_off_when.is_empty()
    }

    /// The toggle as a state of two positions, `on` and `off`, for a file's `mode` bind. A
    /// position sets by the toggle's own on or off action, else by its flip, which the engine
    /// sends only while the game reports the other position, fresh and still.
    pub fn as_mode(&self) -> ModeDef {
        let position = |name: &str, label: &str, set: Option<&S>| Position {
            name: name.to_owned(),
            label: label.to_owned(),
            value: name.to_owned(),
            set: Some(set.unwrap_or(&self.toggle).as_ref().to_owned()),
        };
        ModeDef {
            id: self.id.as_ref().to_owned(),
            label: self.label.as_ref().to_owned(),
            path: self.path.as_ref().to_owned(),
            in_seat: self.in_seat,
            spooled: None,
            shareable: self.shareable,
            positions: vec![
                position(
                    ON,
                    self.on_label.as_ref().map_or("On", AsRef::as_ref),
                    self.on.as_ref(),
                ),
                position(
                    OFF,
                    self.off_label.as_ref().map_or("Off", AsRef::as_ref),
                    self.off.as_ref(),
                ),
            ],
            support: self.support.as_ref().map(|p| p.as_ref().to_owned()),
            group: self.group.as_ref().map(|g| g.as_ref().to_owned()),
        }
    }

    /// What a `mode` bind on this toggle shows: the position, and where it is moving to.
    pub fn view_as_mode(&self, state: &StateModel) -> ModeView {
        let r = if self.seated() && !state.in_vehicle() {
            Reading::ABSENT
        } else {
            state.read(self.path.as_ref(), self.fallback.as_ref())
        };
        let fresh = r.value.filter(|_| r.freshness == Freshness::Fresh);
        let name = |on: bool| if on { ON } else { OFF }.to_owned();
        ModeView {
            id: self.id.as_ref().to_owned(),
            label: self.label.as_ref().to_owned(),
            freshness: r.freshness,
            position: self.is_on(fresh).map(name),
            moving_to: self.moving_to(fresh).map(name),
            raw: None,
            raw_text: None,
            spooled: None,
        }
    }
}

/// A toggle's two positions as a `mode` bind names them.
pub const ON: &str = "on";
pub const OFF: &str = "off";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum MasterMode {
    Nav,
    Scm,
    Stealth,
}

/// Master mode: a mode the core can read and set, not an on/off toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MasterModeDef {
    pub path: &'static str,
    pub cycle: &'static str,
    pub set_nav: &'static str,
    pub set_scm: &'static str,
}

impl MasterModeDef {
    pub fn read(&self, v: Option<&Value>) -> Option<MasterMode> {
        match v?.as_str()? {
            "VEHICLE_MASTER_MODE_NAVIGATION" => Some(MasterMode::Nav),
            "VEHICLE_MASTER_MODE_SCM" => Some(MasterMode::Scm),
            "VEHICLE_MASTER_MODE_STEALTH" => Some(MasterMode::Stealth),
            _ => None,
        }
    }

    /// The action that sets `mode`; the game has none for stealth.
    pub fn set(&self, mode: MasterMode) -> Option<&'static str> {
        match mode {
            MasterMode::Nav => Some(self.set_nav),
            MasterMode::Scm => Some(self.set_scm),
            MasterMode::Stealth => None,
        }
    }
}

pub const MASTER_MODE: MasterModeDef = MasterModeDef {
    path: "vehicle.state.master_mode.mode",
    cycle: "v_master_mode_cycle",
    set_nav: "v_master_mode_set_nav",
    set_scm: "v_master_mode_set_scm",
};

/// Whether a sequence step may send `action`: not when its hold resolves to true (a step has no
/// press or widget of its own, so the actions files say). The one rule on steps besides push to
/// talk.
pub fn holds_as_step(action: &str) -> bool {
    crate::catalog::current().default_hold(action)
}

impl Catalog {
    /// Every shipped toggle the core can read, in display order.
    pub fn toggles(&self) -> &[ToggleDef] {
        &self.shipped.toggles
    }

    pub fn toggle_by_id(&self, id: &str) -> Option<&ToggleDef> {
        self.shipped.toggle_by_id(id)
    }

    /// The shipped toggle whose state an action changes, if the core can read that state.
    pub fn toggle_for_action(&self, action: &str) -> Option<&ToggleDef> {
        self.shipped
            .toggles
            .iter()
            .find(|t| t.actions().any(|a| a == action))
    }

    /// An action this build has classed: the game's 5.0 list, the toggle, master mode and states
    /// file actions, and every action that holds.
    pub fn is_reviewed(&self, action: &str) -> bool {
        self.game_action(action).is_some()
            || self.toggle_for_action(action).is_some()
            || [MASTER_MODE.cycle, MASTER_MODE.set_nav, MASTER_MODE.set_scm].contains(&action)
            || self
                .modes()
                .iter()
                .any(|m| m.set_actions().any(|a| a == action))
            || self.default_hold(action)
    }

    /// Whether a press of `action` works, and its status shows, only while in a ship's seat: the
    /// player's actions file, else the shipped one, else always.
    pub fn action_in_seat(&self, action: &str) -> bool {
        self.player
            .actions
            .iter()
            .chain(&self.shipped.actions)
            .find_map(|a| a.in_seat.filter(|_| a.name == action))
            .unwrap_or(false)
    }

    /// Every action [`Self::is_reviewed`] passes, for a page that works out holds itself: a press
    /// needs a hold when its action's hold says so.
    pub fn reviewed_actions(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .game_actions()
            .iter()
            .map(|a| a.name.clone())
            .chain(
                self.toggles()
                    .iter()
                    .flat_map(|t| t.actions())
                    .map(str::to_owned),
            )
            .chain(
                [MASTER_MODE.cycle, MASTER_MODE.set_nav, MASTER_MODE.set_scm]
                    .into_iter()
                    .map(str::to_owned),
            )
            .chain(
                self.modes()
                    .iter()
                    .flat_map(|m| m.set_actions().map(str::to_owned)),
            )
            .chain(self.hold_actions())
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Whether a press of `action` holds. Hold is a key on the action only: the player's actions
    /// file, else the shipped one, else no hold.
    pub fn default_hold(&self, action: &str) -> bool {
        self.player
            .actions
            .iter()
            .chain(&self.shipped.actions)
            .find(|a| a.name == action && a.hold.is_some())
            .and_then(|a| a.hold)
            .unwrap_or(false)
    }

    /// The action that enters `position` of a state: a toggle's own on or off action, else its
    /// flip; a mode's position's set action. Its hold is the hold of entering that state.
    pub fn entering(&self, state: &str, position: &str) -> Option<String> {
        if let Some(t) = self
            .reading_toggle(state)
            .or_else(|| self.player.toggle(state))
        {
            let own = match position {
                ON => t.on.as_ref(),
                OFF => t.off.as_ref(),
                _ => return None,
            };
            return Some(own.unwrap_or(&t.toggle).clone());
        }
        self.find_mode(state)?.position(position)?.set.clone()
    }

    /// Every action [`Self::action_in_seat`] gives, for a page that greys a seat's tiles itself.
    pub fn seat_actions(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .shipped
            .actions
            .iter()
            .chain(&self.player.actions)
            .map(|a| a.name.clone())
            .filter(|a| self.action_in_seat(a))
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Every action [`Self::default_hold`] holds, for a page that works out holds itself.
    pub fn hold_actions(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .shipped
            .actions
            .iter()
            .chain(&self.player.actions)
            .map(|a| a.name.clone())
            .filter(|a| self.default_hold(a))
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// The state a key bound to this toggle can show.
    pub fn view_toggle(&self, state: &StateModel, id: &str) -> Option<ToggleView> {
        let t = self.toggle_by_id(id)?;
        let view = |freshness| ToggleView {
            id: t.id.clone(),
            label: t.label.clone(),
            short: t.short.clone(),
            freshness,
            on: None,
            moving_to: None,
        };
        if t.seated() && !state.in_vehicle() {
            return Some(view(Freshness::Absent));
        }
        let (freshness, on, moving_to) = self.override_toggle(id).unwrap_or(t).reading(state);
        Some(ToggleView {
            on,
            moving_to,
            ..view(freshness)
        })
    }

    /// The state a key bound to this game action can show, if the core can read it.
    pub fn view_for_action(&self, state: &StateModel, action: &str) -> Option<ToggleView> {
        self.view_toggle(state, &self.toggle_for_action(action)?.id)
    }
}

/// "spaceship_movement.v_toggle_landing_system" (keybinding catalog id) to the game's action name.
pub fn game_action_name(action_id: &str) -> &str {
    action_id
        .rsplit_once('.')
        .map_or(action_id, |(_, name)| name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename = "toggle", rename_all = "camelCase")]
pub struct ToggleView {
    pub id: String,
    pub label: String,
    pub short: String,
    pub freshness: Freshness,
    /// `None` when the state is not known (absent, stale, not in a vehicle).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    /// Moving towards on (true) or off (false), e.g. gear deploying.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moving_to: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;
    use std::sync::LazyLock;

    static BUILT_IN: LazyLock<Catalog> = LazyLock::new(Catalog::built_in);
    static TOGGLES: LazyLock<&[ToggleDef]> = LazyLock::new(|| BUILT_IN.toggles());

    fn view_toggle(state: &StateModel, id: &str) -> Option<ToggleView> {
        BUILT_IN.view_toggle(state, id)
    }

    fn toggle_for_action(action: &str) -> Option<&'static ToggleDef> {
        BUILT_IN.toggle_for_action(action)
    }

    fn toggle_by_id(id: &str) -> Option<&'static ToggleDef> {
        BUILT_IN.toggle_by_id(id)
    }

    const DEPLOYED: &str = "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED";
    const DEPLOYING: &str = "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYING";
    const RETRACTING: &str = "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTING";

    fn ship(state: Value) -> Value {
        let mut s = json!({ "name": "Test ship" });
        s.as_object_mut()
            .unwrap()
            .extend(state.as_object().unwrap().clone());
        json!({ "vehicle": { "state": s } })
    }

    #[test]
    fn shows_on_off_moving_and_unknown() {
        let mut state = StateModel::default();
        let gear = view_toggle(&state, "gear").unwrap();
        assert_eq!((gear.freshness, gear.on), (Freshness::Absent, None));

        state.ingest(&ship(
            json!({ "flight": { "state": { "gear": DEPLOYED } }, "flight_extra": 1 }),
        ));
        let v = BUILT_IN
            .view_for_action(&state, "v_toggle_landing_system")
            .unwrap();
        assert_eq!((v.id.as_str(), v.on), ("gear", Some(true)));

        state.ingest(&ship(
            json!({ "flight": { "state": { "gear": RETRACTING } } }),
        ));
        let gear = view_toggle(&state, "gear").unwrap();
        assert_eq!((gear.on, gear.moving_to), (None, Some(false)));
        assert!(BUILT_IN.view_for_action(&state, "v_invoke_ping").is_none());
    }

    #[test]
    fn maps_catalog_ids_to_game_action_names_and_toggles() {
        assert_eq!(
            game_action_name("spaceship_movement.v_toggle_landing_system"),
            "v_toggle_landing_system"
        );
        assert_eq!(game_action_name("v_lights"), "v_lights");
        assert_eq!(
            toggle_for_action("v_power_set_shields_on").unwrap().id,
            "power.shields"
        );
    }

    #[test]
    fn fallbacks_read_as_off_inside_a_present_section() {
        let mut state = StateModel::default();
        state.ingest(&ship(json!({})));
        for (id, on) in [
            ("lights", false),
            ("gsafe", false),
            ("decoupled", true),
            ("coupled", false),
            ("esp", false),
            ("light_amp", false),
        ] {
            assert_eq!(view_toggle(&state, id).unwrap().on, Some(on), "{id}");
        }
        assert_eq!(view_toggle(&state, "gear").unwrap().on, None);
        assert_eq!(view_toggle(&state, "door_locks").unwrap().on, None);

        state.ingest(&ship(json!({
            "flight": { "settings": { "ifcs_coupled": { "enabled": true, "active": true }, "ifcs_g_safe": { "active": true } } },
            "doors": { "lock_state": "DOOR_LOCK_STATE_LOCKED" },
        })));
        assert_eq!(view_toggle(&state, "decoupled").unwrap().on, Some(false));
        // Coupled is Decoupled read the other way round (an old inverted Decoupled tile).
        assert_eq!(view_toggle(&state, "coupled").unwrap().on, Some(true));
        assert_eq!(view_toggle(&state, "gsafe").unwrap().on, Some(true));
        assert_eq!(view_toggle(&state, "door_locks").unwrap().on, Some(true));
    }

    #[test]
    fn toggle_view_serializes_as_the_ts_shape() {
        let mut state = StateModel::default();
        state.ingest(&ship(
            json!({ "flight": { "state": { "gear": DEPLOYING } } }),
        ));
        assert_eq!(
            serde_json::to_value(view_toggle(&state, "gear").unwrap()).unwrap(),
            json!({ "kind": "toggle", "id": "gear", "label": "Landing gear", "short": "GEAR", "freshness": "fresh", "movingTo": true }),
        );
    }

    #[test]
    fn catalog_is_consistent() {
        let ids: HashSet<_> = TOGGLES.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), TOGGLES.len());
        for t in TOGGLES.iter() {
            for a in t.actions() {
                // Coupled is Decoupled read the other way round: its presses are Decoupled's.
                let owner = if t.id == "coupled" {
                    "decoupled"
                } else {
                    t.id.as_str()
                };
                assert_eq!(toggle_for_action(a).unwrap().id, owner);
                // Only what can unlock or open the doors holds: the door-lock flip, the unlock,
                // and the doors' open and flip.
                assert_eq!(
                    BUILT_IN.default_hold(a),
                    [
                        "v_toggle_all_doorlocks",
                        "v_unlock_all_doors",
                        "v_open_all_doors",
                        "v_toggle_all_doors"
                    ]
                    .contains(&a),
                    "{a}: only the door unlocks and opens may be toggle actions set to hold"
                );
            }
        }
        assert!(BUILT_IN.default_hold("v_eject"));
        let reviewed = BUILT_IN.reviewed_actions();
        assert!(reviewed.iter().all(|a| BUILT_IN.is_reviewed(a)));
        assert!(!reviewed.iter().any(|a| a == "v_from_a_later_game"));
        assert!(reviewed.iter().any(|a| a == "v_set_guns_mode"));
        assert!(!BUILT_IN.default_hold("v_lights"));
        assert_eq!(
            MASTER_MODE.read(Some(&json!("VEHICLE_MASTER_MODE_SCM"))),
            Some(MasterMode::Scm)
        );
        assert_eq!(MASTER_MODE.read(None), None);
        assert_eq!(
            MASTER_MODE.set(MasterMode::Nav),
            Some("v_master_mode_set_nav")
        );
        assert_eq!(MASTER_MODE.set(MasterMode::Stealth), None);
    }

    /// Each toggle read over the same values before its state functions became comparisons
    /// (on: T F -, moving: t f -). The sample `{ "active": 1 }` is left out: a proto bool is never
    /// 1, and the comparison reads only true and false there.
    #[test]
    fn every_toggle_reads_as_its_state_function_did() {
        let samples = [
            json!(null),
            json!(true),
            json!(false),
            json!(0),
            json!(1),
            json!("x"),
            json!([]),
            json!({}),
            json!({ "active": true }),
            json!({ "active": false }),
            json!(DEPLOYED),
            json!("VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED"),
            json!(DEPLOYING),
            json!(RETRACTING),
            json!("DOOR_LOCK_STATE_LOCKED"),
            json!("DOOR_LOCK_STATE_UNLOCKED"),
        ];
        let code = |on: Option<bool>, moving: Option<bool>| {
            let on = match on {
                Some(true) => 'T',
                Some(false) => 'F',
                None => '-',
            };
            let moving = match moving {
                Some(true) => 't',
                Some(false) => 'f',
                None => '-',
            };
            format!("{on}{moving}")
        };
        let expected = [
            ("gear", "--------------------T-F--t-f----"),
            ("vtol", "--------------------T-F--t-f----"),
            ("transform", "--------------------T-F--t-f----"),
            ("lights", "--T-F---------------------------"),
            ("power.shields", "--T-F---------------------------"),
            ("power.thrusters", "--T-F---------------------------"),
            ("power.weapons", "--T-F---------------------------"),
            ("decoupled", "------------T-T-F-T-------------"),
            ("gsafe", "------------F-F-T-F-------------"),
            ("esp", "------------F-F-T-F-------------"),
            ("proximity", "------------F-F-T-F-------------"),
            ("light_amp", "--T-F---------------------------"),
            ("door_locks", "----------------------------T-F-"),
            ("flight.cruise", "--T-F---------------------------"),
            (
                "flight.gravity_compensation",
                "--T-F---------------------------",
            ),
            ("flight.speed_limiter", "--T-F---------------------------"),
            ("weapons.gimbals_locked", "--T-F---------------------------"),
            (
                "weapons.precision_lines",
                "--T-F---------------------------",
            ),
            ("weapons.use_lag_pips", "--T-F---------------------------"),
            (
                "weapons.use_fading_pips",
                "--T-F---------------------------",
            ),
            ("weapons.magnified_ui", "--T-F---------------------------"),
            ("weapons.staggered_fire", "--T-F---------------------------"),
            ("coupled", "------------F-F-T-F-------------"),
            // The doors read their open state, which no sample above is.
            ("ship.doors", "--------------------------------"),
        ];
        for (id, want) in expected {
            let t = toggle_by_id(id).unwrap();
            let got: String = samples
                .iter()
                .map(|s| code(t.is_on(Some(s)), t.moving_to(Some(s))))
                .collect();
            assert_eq!(got, want, "{id}");
            assert_eq!((t.is_on(None), t.moving_to(None)), (None, None));
        }
        assert_eq!(expected.len(), TOGGLES.len());
        let doors = toggle_by_id("ship.doors").unwrap();
        assert_eq!(
            doors.is_on(Some(&json!("DOOR_OPEN_STATE_OPENED"))),
            Some(true)
        );
        assert_eq!(
            doors.is_on(Some(&json!("DOOR_OPEN_STATE_CLOSED"))),
            Some(false)
        );
    }

    #[test]
    fn every_shipped_state_is_in_seat_and_the_older_vehicle_key_still_reads() {
        // The weapon settings are values too, which read on foot; their presses keep the seat on
        // their actions.
        let reads_on_foot: Vec<&str> = TOGGLES
            .iter()
            .filter(|t| !t.seated())
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(
            reads_on_foot,
            [
                "weapons.gimbals_locked",
                "weapons.precision_lines",
                "weapons.use_lag_pips",
                "weapons.use_fading_pips",
                "weapons.magnified_ui",
                "weapons.staggered_fire",
            ]
        );
        for t in TOGGLES.iter() {
            assert!(t.actions().all(|a| BUILT_IN.action_in_seat(a)), "{}", t.id);
        }
        assert!(BUILT_IN.modes().iter().all(ModeDef::seated));
        let file = r#"{ "format": 1,
            "toggles": [{ "id": "t", "label": "T", "short": "T", "toggle": "v_t", "path": "actor.t",
                          "onWhen": [true], "offWhen": [false], "vehicle": true }],
            "modes": [{ "id": "m", "label": "M", "path": "actor.m", "vehicle": true, "positions": [] }] }"#;
        let parsed = crate::engine::modes::parse_states::<String>(file).unwrap();
        assert_eq!(parsed.toggles[0].in_seat, Some(true));
        assert_eq!(parsed.modes[0].in_seat, Some(true));
        // Written back, the mode says inSeat.
        let back = serde_json::to_value(&parsed.modes[0]).unwrap();
        assert_eq!(
            (back.get("inSeat"), back.get("vehicle")),
            (Some(&json!(true)), None)
        );
    }

    #[test]
    fn a_switch_in_seat_shows_nothing_on_foot_and_one_that_is_not_shows_its_state() {
        let on_foot = {
            let mut s = StateModel::default();
            s.ingest(&json!({ "weapons": { "settings": { "gimbals_locked": true } } }));
            s
        };
        let gimbals = toggle_by_id("weapons.gimbals_locked").unwrap();
        assert_eq!(
            view_toggle(&on_foot, &gimbals.id).unwrap().freshness,
            Freshness::Fresh
        );
        assert_eq!(gimbals.view_as_mode(&on_foot).position.as_deref(), Some(ON));
        let seated = ToggleDef {
            in_seat: Some(true),
            ..gimbals.clone()
        };
        assert_eq!(seated.view_as_mode(&on_foot).position, None);
    }
}
