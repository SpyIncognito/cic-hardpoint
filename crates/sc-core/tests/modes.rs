//! Modes from the states file, set through the engine, and the holds every press keeps.

mod common;

use common::{rig, ship};
use sc_core::catalog::current;
use sc_core::engine::{ActionResult, FailStatus, OkStatus, ProgressStatus, Sequence, Step};
use serde_json::json;

fn default_hold(action: &str) -> bool {
    current().default_hold(action)
}

fn is_reviewed(action: &str) -> bool {
    current().is_reviewed(action)
}

const DONE: ActionResult = ActionResult::Ok(OkStatus::Done);
const ALREADY: ActionResult = ActionResult::Ok(OkStatus::Already);

fn status(r: &ActionResult) -> Option<FailStatus> {
    match r {
        ActionResult::Ok(_) => None,
        ActionResult::Failed(f) => Some(f.status),
    }
}

/// Operator mode is a seat's (inSeat), so it reads and sets only in a ship.
fn operator(mode: &str) -> serde_json::Value {
    json!({ "vehicle": { "state": { "name": "Ship" } }, "actor": { "state": { "operator_mode": mode } } })
}

#[tokio::test(start_paused = true)]
async fn each_master_mode_half_sends_only_its_own_set_action() {
    let r = rig(&[]);
    r.ingest(&ship(
        json!({ "master_mode": { "mode": "VEHICLE_MASTER_MODE_SCM" } }),
    ));
    assert_eq!(r.engine.set_position("master_mode", "scm").await, ALREADY);
    assert_eq!(r.engine.set_position("master_mode", "nav").await, DONE);
    assert_eq!(r.game.actions(), ["v_master_mode_set_nav"]);

    r.ingest(&ship(
        json!({ "master_mode": { "mode": "VEHICLE_MASTER_MODE_STEALTH" } }),
    ));
    assert_eq!(r.engine.set_position("master_mode", "scm").await, DONE);
    assert_eq!(
        r.game.actions(),
        ["v_master_mode_set_nav", "v_master_mode_set_scm"]
    );
}

#[tokio::test(start_paused = true)]
async fn each_operator_mode_position_sends_only_its_own_set_action() {
    for (from, to, action) in [
        ("ACTOR_OPERATOR_MODE_FLIGHT", "qtm", "v_set_quantum_mode"),
        ("ACTOR_OPERATOR_MODE_SCANNING", "flt", "v_set_flight_mode"),
        ("ACTOR_OPERATOR_MODE_FLIGHT", "scan", "v_set_scan_mode"),
        ("ACTOR_OPERATOR_MODE_MISSILE", "scan", "v_set_scan_mode"),
        ("ACTOR_OPERATOR_MODE_MISSILE", "gun", "v_set_guns_mode"),
    ] {
        let r = rig(&[]);
        r.ingest(&operator(from));
        assert_eq!(r.engine.set_position("operator_mode", to).await, DONE);
        assert_eq!(r.game.actions(), [action]);
    }
    let r = rig(&[]);
    r.ingest(&operator("ACTOR_OPERATOR_MODE_COMBAT"));
    assert_eq!(r.engine.set_position("operator_mode", "gun").await, ALREADY);
    assert!(r.game.actions().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_mode_not_known_or_a_position_without_an_action_sends_nothing() {
    let r = rig(&[]);
    let on_foot = r.engine.set_position("operator_mode", "flt").await;
    assert_eq!(status(&on_foot), Some(FailStatus::NotInVehicle));
    r.ingest(&ship(json!({})));
    let stale = r.engine.set_position("operator_mode", "flt").await;
    assert_eq!(status(&stale), Some(FailStatus::Stale));
    let r = rig(&[]);
    for (mode, position) in [("operator_mode", "msl"), ("nope", "flt")] {
        let r2 = r.engine.set_position(mode, position).await;
        assert_eq!(status(&r2), Some(FailStatus::Unknown), "{mode} {position}");
    }
    let off_ship = r.engine.set_position("master_mode", "nav").await;
    assert_eq!(status(&off_ship), Some(FailStatus::NotInVehicle));
    assert!(r.game.actions().is_empty());
}

#[tokio::test(start_paused = true)]
async fn an_action_nobody_reviewed_has_no_hold_by_default_and_sends_on_a_plain_press() {
    let r = rig(&[]);
    assert!(!is_reviewed("v_new_in_a_later_game"));
    assert!(!default_hold("v_new_in_a_later_game"));
    assert_eq!(r.engine.press("v_new_in_a_later_game", false).await, DONE);

    let seq = Sequence {
        id: "s".into(),
        name: "S".into(),
        built_in: None,
        steps: vec![Step::Action {
            action: "v_new_in_a_later_game".into(),
        }],
    };
    let p = r.engine.run_sequence(&seq).await;
    assert_eq!(p.status, ProgressStatus::Done);
    assert_eq!(
        r.game.actions(),
        ["v_new_in_a_later_game", "v_new_in_a_later_game"]
    );
}

#[tokio::test(start_paused = true)]
async fn an_action_set_to_hold_is_sent_only_held() {
    let r = rig(&[]);
    assert!(default_hold("v_self_destruct"));
    assert!(!default_hold("v_lights"));
    let plain = r.engine.press("v_self_destruct", false).await;
    assert!(
        matches!(plain, ActionResult::Failed(ref f) if f.status == FailStatus::NeedsConfirm),
        "{plain:?}"
    );
    assert!(r.game.actions().is_empty());
    assert_eq!(r.engine.press("v_self_destruct", true).await, DONE);
    assert_eq!(r.game.actions(), ["v_self_destruct"]);
}

#[tokio::test(start_paused = true)]
async fn push_to_talk_is_never_sent_even_confirmed() {
    let r = rig(&[]);
    for a in [
        "foip_pushtotalk",
        "foip_pushtotalk_proximity",
        "FOIP_PushToTalk",
    ] {
        assert_eq!(
            status(&r.engine.press(a, true).await),
            Some(FailStatus::Unknown)
        );
    }
    assert!(r.game.actions().is_empty());
}

#[test]
fn every_toggle_and_mode_action_is_reviewed() {
    let cat = current();
    for t in cat.toggles() {
        for a in t.actions() {
            assert!(is_reviewed(a), "{a}");
        }
    }
    for m in cat.modes() {
        for a in m.set_actions() {
            assert!(is_reviewed(a) && !default_hold(a), "{a}");
        }
    }
}

/// A sequence widget's set to any position of a mode, and its next, run and wait for the game.
#[tokio::test(start_paused = true)]
async fn a_sequence_sets_any_mode_position_and_goes_to_the_next() {
    let r = rig(&[]);
    r.ingest(&operator("ACTOR_OPERATOR_MODE_FLIGHT"));
    let state = r.state.clone();
    r.game.on_send(move |a| {
        let to = match a {
            "v_set_scan_mode" => "ACTOR_OPERATOR_MODE_SCANNING",
            "v_set_flight_mode" => "ACTOR_OPERATOR_MODE_FLIGHT",
            _ => return,
        };
        state.lock().unwrap().ingest(&operator(to));
    });
    let seq = Sequence {
        id: "my.modes".into(),
        name: "My modes".into(),
        built_in: None,
        steps: vec![
            Step::Position {
                data: "operator_mode".into(),
                position: "scan".into(),
            },
            Step::Next {
                data: "operator_mode".into(),
            },
        ],
    };
    let p = r.engine.run_sequence(&seq).await;
    assert_eq!(
        (p.status, p.step),
        (ProgressStatus::Done, 2),
        "{:?}",
        p.message
    );
    // After scan comes flt, in the mode's order.
    assert_eq!(r.game.actions(), ["v_set_scan_mode", "v_set_flight_mode"]);
}
