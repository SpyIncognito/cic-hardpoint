//! Every built-in toggle as a state of two positions, as a file's `mode` bind reads and sets it:
//! a position sends the toggle's own on or off action, else its flip, and the flip only while the
//! game reports the other position, fresh and not moving.

mod common;

use common::rig;
use sc_core::catalog::Catalog;
use sc_core::engine::{ActionResult, FailStatus, OkStatus, ToggleDef};
use sc_game::TriggerStatus;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;
use std::time::Duration;

static BUILT_IN: LazyLock<Catalog> = LazyLock::new(Catalog::built_in);
static TOGGLES: LazyLock<&[ToggleDef]> = LazyLock::new(|| BUILT_IN.toggles());

const DONE: ActionResult = ActionResult::Ok(OkStatus::Done);
const ALREADY: ActionResult = ActionResult::Ok(OkStatus::Already);

fn status(r: &ActionResult) -> Option<FailStatus> {
    match r {
        ActionResult::Ok(_) => None,
        ActionResult::Failed(f) => Some(f.status),
    }
}

/// A frame where the toggle reads `reading` (the first listed value that is not null).
fn frame(t: &ToggleDef, reading: &[Value]) -> Value {
    let v = reading.iter().find(|v| !v.is_null()).unwrap().clone();
    let mut leaf = match &t.field {
        Some(field) => json!({ field: v }),
        None => v,
    };
    for part in t.path.split('.').rev() {
        let mut m = Map::new();
        m.insert(part.to_owned(), leaf);
        leaf = Value::Object(m);
    }
    // Every built-in toggle is a seat's (inSeat): the frame is from a ship.
    if !t.path.starts_with("vehicle.") {
        leaf["vehicle"] = json!({ "state": { "name": "Ship" } });
    }
    leaf
}

#[test]
fn every_toggle_is_a_mode_set_by_its_own_actions_else_its_flip() {
    for t in TOGGLES.iter() {
        let m = t.as_mode();
        assert_eq!(m.id, t.id);
        let names: Vec<&str> = m.positions.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["on", "off"], "{}", t.id);
        let set = |name| m.position(name).unwrap().set.clone();
        assert_eq!(
            set("on").as_deref(),
            Some(t.on.as_deref().unwrap_or(&t.toggle)),
            "{}",
            t.id
        );
        assert_eq!(
            set("off").as_deref(),
            Some(t.off.as_deref().unwrap_or(&t.toggle)),
            "{}",
            t.id
        );
    }
    let esp = TOGGLES.iter().find(|t| t.id == "esp").unwrap();
    assert_eq!(
        (&esp.on, &esp.off),
        (&None, &None),
        "ESP has only its flip in 5.0"
    );
    let doors = TOGGLES.iter().find(|t| t.id == "door_locks").unwrap();
    assert_eq!(
        (doors.on.as_deref(), doors.off.as_deref()),
        (Some("v_lock_all_doors"), Some("v_unlock_all_doors"))
    );
}

#[tokio::test(start_paused = true)]
async fn every_toggle_position_reaches_the_other_on_a_plain_press_unless_its_action_holds() {
    for t in TOGGLES.iter() {
        for (position, from, to, own) in [
            ("on", &t.off_when, &t.on_when, t.on.as_deref()),
            ("off", &t.on_when, &t.off_when, t.off.as_deref()),
        ] {
            let action = own.unwrap_or(&t.toggle);
            let r = rig(&[]);
            r.ingest(&frame(t, from));
            let view = BUILT_IN.view_mode(&r.state.lock().unwrap(), &t.id).unwrap();
            assert_ne!(view.position.as_deref(), Some(position), "{}", t.id);
            // Entering a state whose action is set to hold needs the hold (the door unlock).
            if BUILT_IN.default_hold(action) {
                let plain = r.engine.set_position(&t.id, position).await;
                let refused = matches!(&plain, ActionResult::Failed(f) if f.status == FailStatus::NeedsConfirm);
                assert!(refused, "{} {position}: {plain:?}", t.id);
                assert!(r.game.actions().is_empty(), "{} {position}", t.id);
            }
            let sent = r.engine.set_position_held(&t.id, position, true).await;
            assert_eq!(sent, DONE, "{} {position}", t.id);
            assert_eq!(r.game.actions(), [action], "{} {position}", t.id);

            let r = rig(&[]);
            r.ingest(&frame(t, to));
            let view = BUILT_IN.view_mode(&r.state.lock().unwrap(), &t.id).unwrap();
            assert_eq!(view.position.as_deref(), Some(position), "{}", t.id);
            let there = r.engine.set_position_held(&t.id, position, true).await;
            assert_eq!(there, ALREADY, "{} {position}", t.id);
            assert!(r.game.actions().is_empty(), "{} {position}", t.id);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn esp_flips_only_from_a_fresh_report_of_the_other_position() {
    let esp = TOGGLES.iter().find(|t| t.id == "esp").unwrap();
    let r = rig(&[]);
    r.ingest(&frame(esp, &esp.off_when));
    assert_eq!(r.engine.set_position("esp", "on").await, DONE);
    // Until the next report the game still says off, so off is already there.
    assert_eq!(r.engine.set_position("esp", "off").await, ALREADY);
    r.ingest(&frame(esp, &esp.on_when));
    assert_eq!(r.engine.set_position("esp", "off").await, DONE);
    assert_eq!(r.game.actions(), ["v_ifcs_toggle_esp", "v_ifcs_toggle_esp"]);

    // Stale: the report is older than the engine's fresh window.
    let r = rig(&[]);
    r.ingest(&frame(esp, &esp.off_when));
    tokio::time::advance(std::time::Duration::from_secs(10)).await;
    let stale = r.engine.set_position("esp", "on").await;
    // The whole ship section is old by then, so it reads as not in a vehicle: refused either way.
    assert!(matches!(
        status(&stale),
        Some(FailStatus::Stale | FailStatus::NotInVehicle)
    ));
    // Unknown: in a ship that does not report it.
    let r2 = rig(&[]);
    r2.ingest(&json!({ "vehicle": { "state": { "name": "Ship" } } }));
    let unknown = r2.engine.set_position("esp", "on").await;
    // Off only from its fallback: the flip is refused and the player is told why.
    let view = BUILT_IN
        .view_mode(&r2.state.lock().unwrap(), "esp")
        .unwrap();
    assert_eq!(view.position.as_deref(), Some("off"));
    let ActionResult::Failed(refused) = &unknown else {
        panic!("{unknown:?}")
    };
    assert_eq!(refused.status, FailStatus::Stale);
    assert_eq!(
        refused.message,
        format!(
            "{}: the game has not reported it, so its flip is not sent; the game leaves out an \
             off value, so OFF here is only assumed",
            esp.label
        )
    );
    assert!(r.game.actions().is_empty() && r2.game.actions().is_empty());
}

fn flip_refused(r: &ActionResult) -> bool {
    match r {
        ActionResult::Failed(f) => {
            f.status == FailStatus::Stale && f.message.contains("a flip was just sent")
        }
        ActionResult::Ok(_) => false,
    }
}

/// The rig's step timeout, which the flip's settle window is.
const SETTLE: Duration = Duration::from_millis(2000);

#[tokio::test(start_paused = true)]
async fn a_second_flip_waits_for_the_first_to_land_or_settle() {
    let esp = TOGGLES.iter().find(|t| t.id == "esp").unwrap();
    const FLIP: &str = "v_ifcs_toggle_esp";

    // On, then on again inside one interval: the game still says off, but the flip went.
    let r = rig(&[]);
    r.ingest(&frame(esp, &esp.off_when));
    assert_eq!(r.engine.set_position("esp", "on").await, DONE);
    let again = r.engine.set_position("esp", "on").await;
    assert!(flip_refused(&again), "{again:?}");
    assert_eq!(r.game.actions(), [FLIP]);

    // A report made before the game applied the flip, arriving after the send, still says off.
    tokio::time::advance(Duration::from_millis(100)).await;
    r.ingest(&frame(esp, &esp.off_when));
    let again = r.engine.set_position("esp", "on").await;
    assert!(flip_refused(&again), "{again:?}");
    // Even late in the window.
    tokio::time::advance(SETTLE - Duration::from_millis(300)).await;
    r.ingest(&frame(esp, &esp.off_when));
    let again = r.engine.set_position("esp", "on").await;
    assert!(flip_refused(&again), "{again:?}");
    assert_eq!(r.game.actions(), [FLIP]);

    // Past the window with no report of the flip landing, the game did not apply it.
    tokio::time::advance(Duration::from_millis(300)).await;
    r.ingest(&frame(esp, &esp.off_when));
    assert_eq!(r.engine.set_position("esp", "on").await, DONE);
    assert_eq!(r.game.actions(), [FLIP, FLIP]);
}

#[tokio::test(start_paused = true)]
async fn a_report_of_the_flip_landing_frees_the_toggle_at_once() {
    let esp = TOGGLES.iter().find(|t| t.id == "esp").unwrap();
    let r = rig(&[]);
    r.ingest(&frame(esp, &esp.off_when));
    assert_eq!(r.engine.set_position("esp", "on").await, DONE);
    tokio::time::advance(Duration::from_millis(100)).await;
    r.ingest(&frame(esp, &esp.on_when));
    assert_eq!(r.engine.set_position("esp", "on").await, ALREADY);
    assert_eq!(r.engine.set_position("esp", "off").await, DONE);
    assert_eq!(r.game.actions(), ["v_ifcs_toggle_esp", "v_ifcs_toggle_esp"]);
}

#[tokio::test(start_paused = true)]
async fn two_clients_flip_once_on_one_report_and_wait_alike() {
    let esp = TOGGLES.iter().find(|t| t.id == "esp").unwrap();
    let r = rig(&[]);
    r.ingest(&frame(esp, &esp.off_when));
    let (a, b) = tokio::join!(
        r.engine.set_position("esp", "on"),
        r.engine.set_position_held("esp", "on", true)
    );
    assert!(
        (a == DONE && flip_refused(&b)) || (b == DONE && flip_refused(&a)),
        "{a:?} {b:?}"
    );
    assert_eq!(r.game.actions(), ["v_ifcs_toggle_esp"]);

    // A stale report frees neither client.
    tokio::time::advance(Duration::from_millis(100)).await;
    r.ingest(&frame(esp, &esp.off_when));
    let (a, b) = tokio::join!(
        r.engine.set_position("esp", "on"),
        r.engine.set_position_held("esp", "on", true)
    );
    assert!(flip_refused(&a) && flip_refused(&b), "{a:?} {b:?}");
    assert_eq!(r.game.actions(), ["v_ifcs_toggle_esp"]);
}

#[tokio::test(start_paused = true)]
async fn a_flip_the_game_refused_may_be_asked_again_at_once() {
    let esp = TOGGLES.iter().find(|t| t.id == "esp").unwrap();
    let r = rig(&[TriggerStatus::Failed]);
    r.ingest(&frame(esp, &esp.off_when));
    assert!(status(&r.engine.set_position("esp", "on").await).is_some());
    assert_eq!(r.engine.set_position("esp", "on").await, DONE);
}

#[tokio::test(start_paused = true)]
async fn a_flip_is_never_sent_while_the_toggle_moves() {
    // Gear has its own actions; a file toggle with only a flip shows the rule on a moving state.
    let gear = TOGGLES.iter().find(|t| t.id == "gear").unwrap();
    let r = rig(&[]);
    r.ingest(&frame(gear, &gear.moving_on_when));
    let view = BUILT_IN
        .view_mode(&r.state.lock().unwrap(), "gear")
        .unwrap();
    assert_eq!(view.position, None);
    assert_eq!(view.moving_to.as_deref(), Some("on"));
    assert_eq!(r.engine.set_position("gear", "on").await, ALREADY);
    // Its own retract action may go mid-move, as 0.3.0's set did.
    assert_eq!(r.engine.set_position("gear", "off").await, DONE);
    assert_eq!(r.game.actions(), ["v_retract_landing_system"]);
}

#[tokio::test(start_paused = true)]
async fn a_toggle_not_reported_is_never_set_blind() {
    let r = rig(&[]);
    r.ingest(&json!({ "vehicle": { "state": { "name": "Ship" } } }));
    let sent = r.engine.set_position_held("door_locks", "on", true).await;
    assert_eq!(status(&sent), Some(FailStatus::Stale));
    let off_foot = rig(&[]);
    let sent = off_foot.engine.set_position("gear", "on").await;
    assert_eq!(status(&sent), Some(FailStatus::NotInVehicle));
    assert!(r.game.actions().is_empty() && off_foot.game.actions().is_empty());
}
