//! Every built-in press works exactly as in 0.3.0: the toggle widgets on the
//! dashboard's own path (the click the values model gives the page, sent as the session sends it,
//! `set` to `core.set`, `press` to `core.press`), the action buttons, the mode selector and the
//! built-in sequences. The tables are 0.3.0's catalog.rs, executor.rs and sequences.rs, typed in,
//! never today's lists, so a change to the confirm group or the holds shows here.

use std::sync::Arc;

use sc_core::catalog::{self, Catalog};
use sc_core::engine::{
    ActionResult, DEFAULT_SEQUENCES, EngineOptions, FailStatus, OkStatus, OnOff, ProgressStatus,
    Sequence, Step, TargetMode, ToggleDef, validate,
};
use sc_game::GameAction;
use std::sync::LazyLock;

static BUILT_IN: LazyLock<Catalog> = LazyLock::new(Catalog::built_in);
static TOGGLES: LazyLock<&[ToggleDef]> = LazyLock::new(|| BUILT_IN.toggles());
static GAME_ACTIONS: LazyLock<&[GameAction]> = LazyLock::new(|| BUILT_IN.game_actions());
use sc_core::{ControlCore, ControlCoreOptions};
use sc_game::{GameApi, ReplayGame, ReplayOptions};
use sc_service::dashboard::build_values;
use sc_service::json::to_js_value;
use serde_json::{Map, Value, json};

/// 0.3.0's confirm group: refused without a hold, never a sequence step.
const CONFIRM_AT_0_3_0: &[&str] = &[
    "v_self_destruct",
    "v_eject",
    "v_emergency_exit",
    "v_power_set_off",
    "v_power_toggle",
    "v_open_all_doors",
    "v_toggle_all_doors",
    "v_unlock_all_doors",
    "v_unlock_all_ports",
    "v_toggle_all_doorlocks",
    "v_toggle_all_portlocks",
];

/// 0.3.0's toggles: id, flip, on, off.
const AT_0_3_0: &[(&str, &str, Option<&str>, Option<&str>)] = &[
    (
        "gear",
        "v_toggle_landing_system",
        Some("v_deploy_landing_system"),
        Some("v_retract_landing_system"),
    ),
    (
        "vtol",
        "v_vtol_toggle",
        Some("v_vtol_on"),
        Some("v_vtol_off"),
    ),
    (
        "transform",
        "v_transform_cycle",
        Some("v_transform_deploy"),
        Some("v_transform_retract"),
    ),
    (
        "lights",
        "v_lights",
        Some("v_lights_on"),
        Some("v_lights_off"),
    ),
    (
        "power.shields",
        "v_power_toggle_shields",
        Some("v_power_set_shields_on"),
        Some("v_power_set_shields_off"),
    ),
    (
        "power.thrusters",
        "v_power_toggle_thrusters",
        Some("v_power_set_thrusters_on"),
        Some("v_power_set_thrusters_off"),
    ),
    (
        "power.weapons",
        "v_power_toggle_weapons",
        Some("v_power_set_weapons_on"),
        Some("v_power_set_weapons_off"),
    ),
    (
        "decoupled",
        "v_ifcs_vector_decoupling_toggle",
        Some("v_ifcs_vector_decoupling_on"),
        Some("v_ifcs_vector_decoupling_off"),
    ),
    (
        "gsafe",
        "v_ifcs_toggle_gforce_safety",
        Some("v_ifcs_gsafe_on"),
        Some("v_ifcs_gsafe_off"),
    ),
    ("esp", "v_ifcs_toggle_esp", None, None),
    (
        "proximity",
        "v_ifcs_proximity_assist_toggle",
        Some("v_ifcs_proximity_assist_on"),
        Some("v_ifcs_proximity_assist_off"),
    ),
    (
        "light_amp",
        "v_light_amplification_toggle",
        Some("v_light_amplification_on"),
        Some("v_light_amplification_off"),
    ),
    (
        "door_locks",
        "v_toggle_all_doorlocks",
        Some("v_lock_all_doors"),
        None,
    ),
];

/// What 0.3.0 sent for a click: the set action, else the flip. 0.3.0 refused the confirm group
/// without a hold; since decision J the surface holds it by default and the engine sends it.
fn sent_at_0_3_0(click: &Value) -> (Vec<String>, Option<FailStatus>) {
    let action = match click["type"].as_str().unwrap() {
        "press" => click["action"].as_str().unwrap().to_owned(),
        "set" => {
            let id = click["toggle"].as_str().unwrap();
            let &(_, flip, on, off) = AT_0_3_0.iter().find(|t| t.0 == id).unwrap();
            let set = if click["to"] == "on" { on } else { off };
            let at_0_3_0 = set.unwrap_or(flip);
            if CONFIRM_AT_0_3_0.contains(&at_0_3_0) {
                // 0.3.0 sent nothing here without a hold, so the press follows today's catalog.
                let t = BUILT_IN.toggle_by_id(id).unwrap();
                let now = if click["to"] == "on" { &t.on } else { &t.off };
                now.clone().unwrap_or_else(|| t.toggle.clone())
            } else {
                at_0_3_0.to_owned()
            }
        }
        other => panic!("{other}"),
    };
    let holds = BUILT_IN.default_hold(&action);
    assert_eq!(
        holds,
        CONFIRM_AT_0_3_0.contains(&action.as_str()),
        "{action} holds exactly where 0.3.0 held"
    );
    // As in 0.3.0, an action set to hold sends nothing on a plain press.
    if holds {
        (Vec::new(), Some(FailStatus::NeedsConfirm))
    } else {
        (vec![action], None)
    }
}

fn frame(t: &ToggleDef, reading: Option<&Value>) -> Value {
    let mut leaf = match (reading, &t.field) {
        (None, _) => return json!({ "vehicle": { "state": { "name": "Ship" } } }),
        (Some(v), Some(field)) => json!({ field: v }),
        (Some(v), None) => v.clone(),
    };
    for part in t.path.split('.').rev() {
        let mut m = Map::new();
        m.insert(part.to_owned(), leaf);
        leaf = Value::Object(m);
    }
    leaf["vehicle"]["state"]["name"] = json!("Ship");
    leaf
}

fn status(r: &ActionResult) -> Option<FailStatus> {
    match r {
        ActionResult::Ok(OkStatus::Done) => None,
        ActionResult::Ok(other) => panic!("{other:?}"),
        ActionResult::Failed(f) => Some(f.status),
    }
}

#[tokio::test]
async fn every_built_in_toggle_widget_presses_as_in_0_3_0() {
    // The toggles 0.3.0 had come first; the settings switches added since have no 0.3.0 form.
    let then: Vec<&str> = AT_0_3_0.iter().map(|t| t.0).collect();
    let now: Vec<&str> = TOGGLES
        .iter()
        .take(then.len())
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(now, then);
    for t in TOGGLES.iter().take(then.len()) {
        let first = |list: &[Value]| list.iter().find(|v| !v.is_null()).cloned();
        let readings = [first(&t.on_when), first(&t.off_when), None];
        for reading in readings {
            let game = Arc::new(ReplayGame::new(Vec::new(), ReplayOptions::default()).unwrap());
            let core = ControlCore::new(ControlCoreOptions {
                game: Some(Arc::clone(&game) as Arc<dyn GameApi>),
                ..ControlCoreOptions::default()
            });
            core.state()
                .lock()
                .unwrap()
                .ingest(&frame(t, reading.as_ref()));
            let model = to_js_value(&build_values(&core, &catalog::current()));
            let tile = &model["toggles"][t.id.as_str()];
            let click = tile["click"].clone();
            // The page's click is the 0.3.0 rule: the opposite of a known state, else the flip.
            let expected_click = match tile["on"].as_bool() {
                Some(on) => {
                    json!({ "type": "set", "toggle": t.id, "to": if on { "off" } else { "on" } })
                }
                None => json!({ "type": "press", "action": t.toggle }),
            };
            assert_eq!(click, expected_click, "{} {reading:?}", t.id);

            let result = match click["type"].as_str().unwrap() {
                "set" => {
                    let to = if click["to"] == "on" {
                        OnOff::On
                    } else {
                        OnOff::Off
                    };
                    core.set(&t.id, to).await
                }
                _ => core.press(click["action"].as_str().unwrap(), false).await,
            };
            let sent: Vec<String> = game.trigger_calls().into_iter().map(|c| c.name).collect();
            let (want_sent, want_status) = sent_at_0_3_0(&click);
            assert_eq!(sent, want_sent, "{} {reading:?}", t.id);
            assert_eq!(status(&result), want_status, "{} {reading:?}", t.id);
        }
    }
}

fn core_on(game: &Arc<ReplayGame>) -> ControlCore {
    ControlCore::new(ControlCoreOptions {
        game: Some(Arc::clone(game) as Arc<dyn GameApi>),
        // No spacing between sends: a few hundred presses would take a minute otherwise.
        engine: EngineOptions {
            spacing: std::time::Duration::ZERO,
            ..EngineOptions::default()
        },
        ..ControlCoreOptions::default()
    })
}

fn sent(game: &ReplayGame) -> Vec<String> {
    game.trigger_calls().into_iter().map(|c| c.name).collect()
}

#[test]
fn the_actions_set_to_hold_are_0_3_0s_confirm_group() {
    let mut now = sc_core::catalog::current().hold_actions();
    let mut then = CONFIRM_AT_0_3_0.to_vec();
    now.sort_unstable();
    then.sort_unstable();
    assert_eq!(now, then);
}

#[tokio::test]
async fn every_action_button_presses_as_in_0_3_0() {
    let game = Arc::new(ReplayGame::new(Vec::new(), ReplayOptions::default()).unwrap());
    let core = core_on(&game);
    let actions: Vec<&str> = GAME_ACTIONS
        .iter()
        .map(|a| a.name.as_str())
        .chain(CONFIRM_AT_0_3_0.iter().copied())
        .collect();
    let mut want = Vec::new();
    for &action in &actions {
        let result = core.press(action, false).await;
        // 0.3.0 refused a plain press of the confirm group, as an action set to hold is now.
        let holds = BUILT_IN.default_hold(action);
        assert_eq!(holds, CONFIRM_AT_0_3_0.contains(&action), "{action}");
        if holds {
            assert_eq!(status(&result), Some(FailStatus::NeedsConfirm), "{action}");
        } else {
            assert_eq!(status(&result), None, "{action}");
            want.push(action.to_owned());
        }
        // After the hold, 0.3.0 sent every one.
        assert_eq!(status(&core.press(action, true).await), None, "{action}");
        want.push(action.to_owned());
    }
    assert_eq!(sent(&game), want);
}

#[tokio::test]
async fn the_mode_selector_sets_nav_and_scm_as_in_0_3_0() {
    let ship = |mode: Option<&str>| match mode {
        Some(m) => {
            json!({ "vehicle": { "state": { "name": "Ship", "master_mode": { "mode": m } } } })
        }
        None => json!({ "vehicle": { "state": { "name": "Ship" } } }),
    };
    // The frame, the target, what 0.3.0 sent and how it failed.
    type Case<'a> = (
        Option<Value>,
        TargetMode,
        Option<&'a str>,
        Option<FailStatus>,
    );
    let cases: &[Case] = &[
        (None, TargetMode::Nav, None, Some(FailStatus::NotInVehicle)),
        (
            Some(ship(None)),
            TargetMode::Scm,
            None,
            Some(FailStatus::Stale),
        ),
        (
            Some(ship(Some("VEHICLE_MASTER_MODE_NAVIGATION"))),
            TargetMode::Nav,
            None,
            None,
        ),
        (
            Some(ship(Some("VEHICLE_MASTER_MODE_NAVIGATION"))),
            TargetMode::Scm,
            Some("v_master_mode_set_scm"),
            None,
        ),
        (
            Some(ship(Some("VEHICLE_MASTER_MODE_SCM"))),
            TargetMode::Nav,
            Some("v_master_mode_set_nav"),
            None,
        ),
        (
            Some(ship(Some("VEHICLE_MASTER_MODE_SCM"))),
            TargetMode::Scm,
            None,
            None,
        ),
    ];
    for (frame, to, want_sent, want_status) in cases {
        let game = Arc::new(ReplayGame::new(Vec::new(), ReplayOptions::default()).unwrap());
        let core = core_on(&game);
        if let Some(frame) = frame {
            core.state().lock().unwrap().ingest(frame);
        }
        let result = core.set_mode(*to).await;
        let got = match &result {
            ActionResult::Ok(OkStatus::Done | OkStatus::Already) => None,
            ActionResult::Ok(other) => panic!("{other:?}"),
            ActionResult::Failed(f) => Some(f.status),
        };
        assert_eq!(got, *want_status, "{frame:?} {to:?}");
        let want: Vec<String> = want_sent.iter().map(|&a| a.to_owned()).collect();
        assert_eq!(sent(&game), want, "{frame:?} {to:?}");
    }
}

#[tokio::test]
async fn the_built_in_sequences_and_their_holds_are_as_in_0_3_0() {
    // 0.3.0's DEFAULT_SEQUENCES, typed in.
    let at_0_3_0 = json!([
        { "id": "flight_ready", "steps": [
            { "kind": "action", "action": "v_flightready" },
            { "kind": "pause", "seconds": 3 },
            { "kind": "set", "toggle": "door_locks", "to": "on" },
            { "kind": "set", "toggle": "lights", "to": "on" },
        ] },
        { "id": "landing_prep", "steps": [
            { "kind": "mode", "to": "SCM" },
            { "kind": "set", "toggle": "gear", "to": "on" },
            { "kind": "set", "toggle": "proximity", "to": "on" },
            { "kind": "set", "toggle": "lights", "to": "on" },
        ] },
        { "id": "combat_ready", "steps": [
            { "kind": "mode", "to": "SCM" },
            { "kind": "set", "toggle": "power.shields", "to": "on" },
            { "kind": "set", "toggle": "power.weapons", "to": "on" },
        ] },
        { "id": "shutdown", "steps": [ { "kind": "set", "toggle": "lights", "to": "off" } ] },
    ]);
    let now: Vec<Value> = DEFAULT_SEQUENCES
        .iter()
        .map(|s| json!({ "id": s.id, "steps": to_js_value(&s.steps) }))
        .collect();
    assert_eq!(Value::Array(now), at_0_3_0);
    for s in DEFAULT_SEQUENCES.iter() {
        assert!(validate(s).is_empty(), "{}", s.id);
    }

    // A confirm-group action is never a step: refused at save, and at run sends nothing.
    let game = Arc::new(ReplayGame::new(Vec::new(), ReplayOptions::default()).unwrap());
    let core = core_on(&game);
    for &action in CONFIRM_AT_0_3_0 {
        let seq = Sequence {
            id: "held".into(),
            name: "Held".into(),
            built_in: None,
            steps: vec![Step::Action {
                action: action.into(),
            }],
        };
        assert!(!validate(&seq).is_empty(), "{action}");
        let run = core.engine().run_sequence(&seq).await;
        assert_eq!(run.status, ProgressStatus::Failed, "{action}");
    }
    assert!(sent(&game).is_empty());
}
