//! A player's catalog folder, installed once for this test binary: its states set through the
//! engine, its actions' hold options, and its actions offered only while the game gives no list.

mod common;

use std::sync::{Arc, LazyLock};

use common::{rig, ship};
use sc_core::catalog::{self, Catalog};
use sc_core::engine::player;
use sc_core::engine::{
    ActionResult, FailStatus, OkStatus, ProgressStatus, Sequence, SequenceStore, Step, TargetMode,
};
use sc_game::GameAction;
use serde_json::json;

const DONE: ActionResult = ActionResult::Ok(OkStatus::Done);
const ALREADY: ActionResult = ActionResult::Ok(OkStatus::Already);

static INSTALLED: LazyLock<()> = LazyLock::new(|| {
    let states = json!({
        "format": 1,
        "toggles": [{
            "id": "cabin_lights", "label": "Cabin lights", "short": "CABIN",
            "toggle": "v_cabin_lights_toggle", "on": "v_cabin_lights_on", "off": "v_lights_off",
            "path": "vehicle.state.cabin_lights", "onWhen": [true], "offWhen": [false]
        }, {
            "id": "hatch", "label": "Hatch", "short": "HATCH", "toggle": "v_hatch_toggle",
            "path": "vehicle.state.hatch", "onWhen": ["OPEN"], "offWhen": ["SHUT"],
            "movingOnWhen": ["OPENING"], "movingOffWhen": ["SHUTTING"]
        }],
        "modes": [{
            "id": "scanner", "label": "Scanner", "path": "vehicle.state.scanner_mode", "vehicle": true,
            "positions": [
                { "name": "wide", "label": "WIDE", "value": "SCANNER_WIDE", "set": "v_scanner_wide" },
                { "name": "narrow", "label": "NARROW", "value": "SCANNER_NARROW" }
            ]
        }]
    })
    .to_string();
    let actions = r#"{ "format": 1, "actions": [{ "name": "v_scanner_wide", "label": "Scan wide" }, { "name": "v_hatch_toggle", "hold": true }, { "name": "v_master_mode_set_scm", "hold": true }] }"#;
    let catalog = player::from_texts(None, Some(actions), Some(&states));
    assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);
    catalog::install(Arc::new(catalog::current().with_player(catalog)));
});

fn installed() -> Arc<Catalog> {
    LazyLock::force(&INSTALLED);
    catalog::current()
}

fn default_hold(action: &str) -> bool {
    installed().default_hold(action)
}

fn status(r: &ActionResult) -> Option<FailStatus> {
    match r {
        ActionResult::Ok(_) => None,
        ActionResult::Failed(f) => Some(f.status),
    }
}

#[tokio::test(start_paused = true)]
async fn a_player_toggle_sends_its_set_action_on_a_plain_press_and_only_when_not_there() {
    installed();
    let r = rig(&[]);
    r.ingest(&ship(json!({ "cabin_lights": false })));
    assert!(
        !default_hold("v_cabin_lights_on"),
        "a player's action holds only when it says so"
    );
    assert_eq!(r.engine.set_position("cabin_lights", "on").await, DONE);
    assert_eq!(r.engine.set_position("cabin_lights", "off").await, ALREADY);
    assert_eq!(r.game.actions(), ["v_cabin_lights_on"]);
}

#[tokio::test(start_paused = true)]
async fn a_player_mode_reads_and_sets_like_a_built_in_one() {
    installed();
    let r = rig(&[]);
    r.ingest(&ship(json!({ "scanner_mode": "SCANNER_NARROW" })));
    let view = r.engine.view_mode("scanner").unwrap();
    assert_eq!(view.position.as_deref(), Some("narrow"));
    assert_eq!(r.engine.set_position("scanner", "wide").await, DONE);
    let no_action = r.engine.set_position_held("scanner", "narrow", true).await;
    assert_eq!(status(&no_action), Some(FailStatus::Unknown));
    assert_eq!(r.game.actions(), ["v_scanner_wide"]);
}

#[test]
fn the_toggle_view_and_the_mode_list_carry_the_player_states() {
    let cat = installed();
    let ids: Vec<String> = cat.all_modes().into_iter().map(|m| m.id).collect();
    assert_eq!(&ids[..3], ["master_mode", "operator_mode", "gear"]);
    assert_eq!(&ids[ids.len() - 3..], ["scanner", "cabin_lights", "hatch"]);
    assert!(cat.find_mode("master_mode").is_some());
    assert!(cat.find_mode("nope").is_none());
}

#[test]
fn the_live_action_list_wins_over_the_catalog() {
    let cat = installed();
    let closed = cat.offered(Vec::new());
    let added = closed.iter().find(|a| a.name == "v_scanner_wide").unwrap();
    assert_eq!((added.category.as_str(), added.holdable), ("player", false));
    assert_eq!(cat.action_label("v_scanner_wide"), "Scan wide");

    let live = vec![GameAction {
        name: "v_lights".into(),
        category: "lights_controller".into(),
        holdable: false,
    }];
    let names: Vec<String> = cat.offered(live).into_iter().map(|a| a.name).collect();
    assert_eq!(names, ["v_lights"]);
}

#[tokio::test(start_paused = true)]
async fn a_flip_goes_only_from_a_still_fresh_report_never_mid_move() {
    installed();
    let r = rig(&[]);
    r.ingest(&ship(json!({ "hatch": "OPENING" })));
    let moving = r.engine.set_position_held("hatch", "off", true).await;
    assert_eq!(status(&moving), Some(FailStatus::Stale));
    assert!(r.game.actions().is_empty());
    r.ingest(&ship(json!({ "hatch": "OPEN" })));
    // The player's file turns the hold on for v_hatch_toggle: only a held press sends it.
    assert!(default_hold("v_hatch_toggle"));
    assert_eq!(r.engine.set_position_held("hatch", "off", true).await, DONE);
    assert_eq!(r.game.actions(), ["v_hatch_toggle"]);
}

#[tokio::test(start_paused = true)]
async fn a_sequence_step_whose_action_the_players_file_sets_to_hold_is_refused() {
    installed();
    assert!(default_hold("v_hatch_toggle"));
    let seq = Sequence {
        id: "hatch".into(),
        name: "Hatch".into(),
        built_in: None,
        steps: vec![Step::Action {
            action: "v_hatch_toggle".into(),
        }],
    };
    let store = SequenceStore::default();
    assert_eq!(
        store.save(&seq).unwrap(),
        ["Step 1: \"v_hatch_toggle\" is set to hold, so it cannot be a step"]
    );
    let r = rig(&[]);
    let p = r.engine.run_sequence(&seq).await;
    assert_eq!(p.status, ProgressStatus::Failed, "{p:?}");
    assert!(r.game.actions().is_empty());
}

/// A mode step counts as the master mode's set action: held, it is refused at save and at run.
#[tokio::test(start_paused = true)]
async fn a_mode_step_whose_action_is_set_to_hold_is_refused() {
    installed();
    assert!(default_hold("v_master_mode_set_scm"));
    let seq = Sequence {
        id: "scm".into(),
        name: "SCM".into(),
        built_in: None,
        steps: vec![Step::Mode {
            to: TargetMode::Scm,
            timeout_s: None,
        }],
    };
    assert_eq!(
        SequenceStore::default().save(&seq).unwrap(),
        ["Step 1: \"v_master_mode_set_scm\" is set to hold, so it cannot be a step"]
    );
    let r = rig(&[]);
    r.ingest(&ship(
        json!({ "master_mode": { "mode": "VEHICLE_MASTER_MODE_NAVIGATION" } }),
    ));
    let p = r.engine.run_sequence(&seq).await;
    assert_eq!(p.status, ProgressStatus::Failed, "{p:?}");
    assert!(r.game.actions().is_empty());
}
