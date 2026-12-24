//! Every value and toggle the core can show, keyed by id, so a dashboard widget binds to any of
//! them by id without the service knowing the layout. Absent data stays a dash.

use std::collections::BTreeMap;

use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};
use serde_json::Value;

use sc_core::ControlCore;
use sc_core::catalog::Catalog;
use sc_core::engine::overrides::Mark;
use sc_core::engine::{ModeView, SequenceProgress};
use sc_core::js;
use sc_core::state::values::DASH;
use sc_core::state::{Freshness, ValueView};
use sc_game::LinkStatus;

use super::model::OnOff;
use crate::fleet::card::{LIFE_VALUE, Life, life_reading};
use crate::json::js_string;
use crate::portal::status::{Reading, ToggleTile, Tone, shield_faces, tile, tone_of_text};

/// How a lamp draws: the game's annunciator states for cautions, on and off for the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LampState {
    Nominal,
    Off,
    Minor,
    MinorFlash,
    Major,
    MajorFlash,
    On,
    Unknown,
}

impl LampState {
    fn of_on(on: Option<bool>) -> Self {
        match on {
            Some(true) => Self::On,
            Some(false) => Self::Off,
            None => Self::Unknown,
        }
    }

    fn of_annunciator(state: &str) -> Self {
        match state {
            "ANNUNCIATOR_STATE_NOMINAL" => Self::Nominal,
            "ANNUNCIATOR_STATE_OFF" => Self::Off,
            "ANNUNCIATOR_STATE_MINOR_ON" => Self::Minor,
            "ANNUNCIATOR_STATE_MINOR_FLASHING" => Self::MinorFlash,
            "ANNUNCIATOR_STATE_MAJOR_ON" => Self::Major,
            "ANNUNCIATOR_STATE_MAJOR_FLASHING" => Self::MajorFlash,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ValueEntry<'a> {
    #[serde(flatten)]
    pub view: ValueView<'a>,
    pub tone: Tone,
    pub lamp: LampState,
    /// Read through the player's catalog entry: `override` and its note.
    #[serde(flatten)]
    pub mark: Option<Mark>,
}

/// What a click on a widget sends: set-to-state when the state is known, else the game's own
/// toggle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Click<'a> {
    Set { toggle: &'a str, to: OnOff },
    Press { action: &'a str },
}

impl<'a> Click<'a> {
    fn toggle(id: &'a str, action: &'a str, on: Option<bool>) -> Self {
        match on {
            None => Self::Press { action },
            Some(on) => Self::Set {
                toggle: id,
                to: if on { OnOff::Off } else { OnOff::On },
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleEntry<'a> {
    #[serde(flatten)]
    pub tile: ToggleTile<'a>,
    pub lamp: LampState,
    /// Deploying (true) or retracting (false) while the game reports it moving.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moving_to: Option<bool>,
    pub click: Click<'a>,
    /// The action the click sends, when it is set to hold: the click holds, timed by it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<String>,
    /// By position, the action that enters it when that one is set to hold: a set to that
    /// position holds, timed by it.
    #[serde(rename = "holdTo", skip_serializing_if = "BTreeMap::is_empty")]
    pub hold_to: BTreeMap<&'static str, String>,
    #[serde(flatten)]
    pub mark: Option<Mark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WeaponRow {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub powered: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Countermeasure {
    #[serde(rename = "type")]
    pub kind: String,
    pub amount: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WeaponsEntry {
    pub preset: String,
    pub rows: Vec<WeaponRow>,
    pub countermeasures: Vec<Countermeasure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ConfigGroup {
    Flight,
    #[serde(rename = "HUD")]
    Hud,
    Gunnery,
}

/// One row of the in-game Configuration pages; `click` only where the game has an action for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConfigRow<'a> {
    pub id: &'a str,
    pub group: ConfigGroup,
    pub label: &'a str,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub click: Option<Click<'a>>,
}

/// Entries keyed by id, in catalog order.
#[derive(Debug, Clone, PartialEq)]
pub struct ById<'a, T>(pub Vec<(&'a str, T)>);

impl<T: Serialize> Serialize for ById<'_, T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.0.len()))?;
        for (id, entry) in &self.0 {
            map.serialize_entry(id, entry)?;
        }
        map.end()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValuesModel<'a> {
    pub link: LinkStatus,
    pub in_ship: bool,
    /// The game reports the player not in a ship's seat: an `"inSeat"` tile is greyed and its
    /// press refused. False with no report of the player, so then every tile works.
    pub out_of_seat: bool,
    pub running: Option<SequenceProgress>,
    pub values: ById<'a, ValueEntry<'a>>,
    pub toggles: ById<'a, ToggleEntry<'a>>,
    /// The modes of the shipped states file: the reported position, or none of these with the
    /// game's own name for what it reports.
    pub modes: ById<'a, ModeView>,
    /// Shield faces by index; which side each index is has not been checked in game.
    pub shield_faces: Vec<Reading>,
    /// `None` (null) while the game sends no weapons section.
    pub weapons: Option<WeaponsEntry>,
    pub config: Vec<ConfigRow<'a>>,
    /// The catalog's lists (actions.json data) the game sends fresh, by list id; none, no key.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub lists: std::collections::BTreeMap<String, Vec<serde_json::Map<String, Value>>>,
}

/// Names as the game sends them, cut to a length a row can show.
const MAX_NAME: usize = 40;

/// `String(v ?? '')`, cut to [`MAX_NAME`].
fn name_of(v: Option<&Value>) -> String {
    js::utf16_prefix(&name_of_uncut(v), MAX_NAME)
}

fn name_of_uncut(v: Option<&Value>) -> String {
    v.filter(|v| !v.is_null())
        .map(|v| js_string(Some(v)))
        .unwrap_or_default()
}

fn read_weapons(core: &ControlCore) -> Option<WeaponsEntry> {
    let state = core
        .state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let section = state.read("weapons", None);
    let w = section
        .value
        .filter(|v| section.freshness == Freshness::Fresh && js::truthy(v))?;
    let list = |name| {
        w.get(name)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
    };
    let flag = |v: &Value, name| v.get(name).and_then(Value::as_bool);
    Some(WeaponsEntry {
        preset: name_of(w.get("preset_name")),
        rows: list("weapons")
            .iter()
            .map(|r| WeaponRow {
                name: name_of(r.get("name")),
                powered: flag(r, "is_powered"),
                ready: flag(r, "ready_to_fire"),
            })
            .collect(),
        countermeasures: list("countermeasures")
            .iter()
            .map(|c| {
                let full = name_of_uncut(c.get("type"));
                let short = full.strip_prefix("COUNTERMEASURE_TYPE_").unwrap_or(&full);
                let amount = c.get("amount").map_or(f64::NAN, js::to_number);
                Countermeasure {
                    kind: js::utf16_prefix(short, MAX_NAME),
                    amount: if amount.is_nan() || amount == 0.0 {
                        0.0
                    } else {
                        amount
                    },
                }
            })
            .collect(),
    })
}

/// The game's advanced HUD action; which of SCM, NAV and labels it changes is not checked in game.
pub const ADVANCED_HUD_TOGGLE: &str = "v_flight_advanced_hud_toggle";

const CONFIG_VALUES: &[(ConfigGroup, &str)] = &[
    (ConfigGroup::Flight, "flight.cruise"),
    (ConfigGroup::Flight, "flight.gravity_compensation"),
    (ConfigGroup::Flight, "flight.speed_limiter"),
    (ConfigGroup::Flight, "flight.boost_disables_gsafe"),
    (ConfigGroup::Hud, "hud.advanced_scm"),
    (ConfigGroup::Hud, "hud.advanced_nav"),
    (ConfigGroup::Hud, "hud.advanced_labels"),
    (ConfigGroup::Gunnery, "weapons.gimbals_locked"),
    (ConfigGroup::Gunnery, "weapons.precision_lines"),
    (ConfigGroup::Gunnery, "weapons.use_lag_pips"),
    (ConfigGroup::Gunnery, "weapons.use_fading_pips"),
    (ConfigGroup::Gunnery, "weapons.use_single_pips"),
    (ConfigGroup::Gunnery, "weapons.magnified_ui"),
    (ConfigGroup::Gunnery, "weapons.staggered_fire"),
];
const HUD_CLICKABLE: &[&str] = &["hud.advanced_scm", "hud.advanced_nav"];

/// A row whose value or toggle a shipped file beside the exe left out is left out too.
fn build_config<'a>(
    values: &ById<'a, ValueEntry<'a>>,
    toggles: &ById<'a, ToggleEntry<'a>>,
) -> Vec<ConfigRow<'a>> {
    let find = |id| toggles.0.iter().find(|(t, _)| *t == id).map(|(_, e)| e);
    let from_toggle = |id, label, on: Option<bool>, click: &Click<'a>| ConfigRow {
        id,
        group: ConfigGroup::Flight,
        label,
        text: match on {
            None => DASH.to_owned(),
            Some(true) => "ON".to_owned(),
            Some(false) => "OFF".to_owned(),
        },
        on,
        click: Some(click.clone()),
    };
    let mut rows = Vec::new();
    if let Some(decoupled) = find("decoupled") {
        let on = decoupled.tile.on.map(|on| !on);
        rows.push(from_toggle("coupled", "Coupled", on, &decoupled.click));
    }
    if let Some(gsafe) = find("gsafe") {
        rows.push(from_toggle("gsafe", "G-safe", gsafe.tile.on, &gsafe.click));
    }
    for &(group, id) in CONFIG_VALUES {
        let Some((id, v)) = values.0.iter().find(|(v, _)| *v == id) else {
            continue;
        };
        rows.push(ConfigRow {
            id,
            group,
            label: v.view.label,
            text: v.view.text.clone(),
            on: v.view.on,
            click: HUD_CLICKABLE.contains(id).then_some(Click::Press {
                action: ADVANCED_HUD_TOGGLE,
            }),
        });
    }
    rows
}

/// The caution's own state: its display text folds steady and flashing together.
fn caution_lamp(core: &ControlCore, cat: &Catalog, view: &ValueView) -> LampState {
    let Some(def) = cat.read_def(view.id) else {
        return LampState::Unknown;
    };
    if view.freshness != Freshness::Fresh || view.text == DASH {
        return LampState::Unknown;
    }
    let state = core
        .state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state
        .read(&def.path, None)
        .value
        .map_or(LampState::Unknown, |v| {
            LampState::of_annunciator(&js::to_display_string(v))
        })
}

pub fn build_values<'a>(core: &ControlCore, cat: &'a Catalog) -> ValuesModel<'a> {
    build_values_with(core, cat, |_| false, None)
}

fn life_entry(life: Life, link: LinkStatus) -> ValueEntry<'static> {
    let (text, tone) = life_reading(life);
    let live = link == LinkStatus::Live;
    ValueEntry {
        view: ValueView {
            id: LIFE_VALUE,
            label: "Life",
            short: "LIFE",
            freshness: if live {
                Freshness::Fresh
            } else {
                Freshness::Stale
            },
            text: if live { text } else { DASH }.to_owned(),
            fraction: None,
            unit: None,
            on: None,
        },
        tone: if live { tone } else { Tone::Unknown },
        lamp: LampState::Unknown,
        mark: None,
    }
}

/// As [`build_values`], with `greyed` telling which toggles the ship lacks: a click on one of
/// them sends the game's own toggle, never set-to-state, since the state the game would confirm
/// is not reported. `life`, when given, is added as [`LIFE_VALUE`].
pub fn build_values_with<'a>(
    core: &ControlCore,
    cat: &'a Catalog,
    greyed: impl Fn(&str) -> bool,
    life: Option<Life>,
) -> ValuesModel<'a> {
    let link = core.link_status();
    let mut values: Vec<_> = cat
        .values()
        .iter()
        .filter_map(|def| core.value(cat, &def.id))
        .map(|view| {
            let lamp = if view.id.starts_with("caution.") {
                caution_lamp(core, cat, &view)
            } else {
                LampState::of_on(view.on)
            };
            let tone = tone_of_text(&view.text, view.fraction, view.on);
            let mark = cat.mark(view.id);
            let entry = ValueEntry {
                view,
                tone,
                lamp,
                mark,
            };
            (entry.view.id, entry)
        })
        .collect();
    if let Some(life) = life {
        values.push((LIFE_VALUE, life_entry(life, link)));
    }
    let toggles = cat
        .toggles()
        .iter()
        .map(|t| {
            let view = core.view_toggle(&t.id);
            let tile = tile(&t.id, &t.label, &t.toggle, view.as_ref());
            let click = if greyed(&t.id) {
                Click::Press { action: &t.toggle }
            } else {
                Click::toggle(&t.id, &t.toggle, tile.on)
            };
            let sends = match &click {
                Click::Press { action } => Some((*action).to_owned()),
                Click::Set {
                    toggle,
                    to: OnOff::On,
                } => cat.entering(toggle, "on"),
                Click::Set {
                    toggle,
                    to: OnOff::Off,
                } => cat.entering(toggle, "off"),
            };
            let hold_to = ["on", "off"]
                .into_iter()
                .filter_map(|p| Some((p, cat.entering(&t.id, p).filter(|a| cat.default_hold(a))?)))
                .collect();
            let entry = ToggleEntry {
                lamp: LampState::of_on(tile.on),
                moving_to: view.and_then(|v| v.moving_to),
                hold: sends.filter(|a| cat.default_hold(a)),
                hold_to,
                click,
                tile,
                mark: cat.mark(&t.id),
            };
            (t.id.as_str(), entry)
        })
        .collect();
    let (in_ship, out_of_seat, shield_faces) = {
        let state = core
            .state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (
            state.in_vehicle(),
            state.out_of_seat(),
            shield_faces(&state),
        )
    };
    let modes = cat
        .modes()
        .iter()
        .filter_map(|m| Some((m.id.as_str(), core.view_mode(&m.id)?)))
        .collect();
    let values = ById(values);
    let toggles = ById(toggles);
    let config = build_config(&values, &toggles);
    ValuesModel {
        link,
        in_ship,
        out_of_seat,
        running: core.running(),
        values,
        toggles,
        modes: ById(modes),
        shield_faces,
        weapons: read_weapons(core),
        config,
        lists: read_lists(core, cat),
    }
}

fn read_lists(
    core: &ControlCore,
    cat: &Catalog,
) -> std::collections::BTreeMap<String, Vec<serde_json::Map<String, Value>>> {
    let state = core
        .state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cat.lists()
        .iter()
        .filter_map(|l| Some((l.id.clone(), sc_core::engine::lists::read_list(&state, l)?)))
        .collect()
}
