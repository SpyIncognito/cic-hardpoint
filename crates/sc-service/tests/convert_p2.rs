//! The p2 conversion (flight, weapons and quantum): operator mode, Configuration (wings), the radar
//! ping, G-force, Heading, and the Boost, Fuel and Quantum travel panels load as widgets with
//! their looks; every old entry they took in opens as its new widget and look, and presses what
//! it pressed.

mod support;

use std::collections::HashSet;

use sc_core::catalog;
use sc_service::dashboard::{Known, check_tab, migrate};
use sc_service::json::to_js_value;
use sc_service::widgets::format3::Assigned;
use serde_json::{Value, json};
use support::widgets3::{action_of, default_of, look_names, send, shipped};

/// The p2 rows: the retire rows whose new widget is one of this part's.
fn p2_rows() -> Vec<migrate::Row> {
    let file: Value =
        serde_json::from_str(include_str!("../../../pages/retire/retire-p2.json")).unwrap();
    let mine: Vec<(String, String, String)> = file["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["kind"].as_str().unwrap().to_owned(),
                r["of"].as_str().unwrap().to_owned(),
                r["to"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let rows: Vec<migrate::Row> = migrate::retire()
        .rows
        .iter()
        .filter(|r| mine.contains(&(r.kind.clone(), r.of.clone(), r.to.clone())))
        .cloned()
        .collect();
    assert_eq!(rows.len(), mine.len(), "every p2 row is read");
    rows
}

#[test]
fn the_shipped_files_load_with_no_refusal() {
    let loaded = shipped();
    let errors: Vec<String> = loaded
        .errors
        .iter()
        .map(|e| format!("{}: {} {}", e.file, e.key, e.reason))
        .chain(loaded.v3.refused().map(|f| f.line()))
        .collect();
    assert_eq!(errors, Vec::<String>::new());
}

#[test]
fn each_widget_offers_its_looks_in_order_with_its_default() {
    let loaded = shipped();
    let first = [
        (
            "operator_mode",
            "rocker-qtm-flt",
            &[
                "rocker-qtm-flt",
                "rocker-qtm-flt-horizontal",
                "rocker-qtm-scan-flt",
                "rocker-gun-msl",
                "rocker-gun-centre-msl",
                "set-qtm-button",
                "set-scan-button",
                "set-flt-button",
                "set-gun-button",
            ][..],
        ),
        (
            "transform",
            "button",
            &[
                "button",
                "deploy-button",
                "retract-button",
                "push",
                "action-button",
                "lamp",
                "light-switch",
                "rocker",
                "rocker-vertical",
                "push-square",
                "push-wide",
                "readout",
                // Inherited from definitions.children, after the widget's own and its `*` looks.
                "push-square-latching",
                "push-wide-latching",
                "push-square-momentary",
                "push-wide-momentary",
                "push-momentary",
            ][..],
        ),
        (
            "v_invoke_ping",
            "push-round",
            &["action-button", "push-round", "push-square", "push-wide"][..],
        ),
        ("ship.g_force", "readout", &["readout", "g-force-peak"][..]),
        ("ship.heading", "compass", &["compass", "compass-tape"][..]),
        ("panel.boost", "boost-meter", &["boost-meter"][..]),
        ("panel.fuel", "bars", &["bars", "low-warn"][..]),
        ("panel.quantum", "card", &["card"][..]),
    ];
    for (id, default, looks) in first {
        assert_eq!(default_of(&loaded, id).as_deref(), Some(default), "{id}");
        let names = look_names(&loaded, id);
        assert_eq!(&names[..looks.len()], looks, "{id}: {names:?}");
    }
}

#[test]
fn no_look_strip_repeats_a_name() {
    let loaded = shipped();
    for id in [
        "operator_mode",
        "transform",
        "v_invoke_ping",
        "ship.g_force",
        "ship.heading",
        "panel.boost",
        "panel.fuel",
        "panel.quantum",
        "list.weapons",
    ] {
        let w = loaded.v3.widget(id).unwrap();
        let mut seen = HashSet::new();
        for c in &w.choices {
            assert!(seen.insert(c.name.clone()), "{id} shows {} twice", c.name);
        }
    }
}

#[test]
fn every_p2_row_lands_on_a_look_its_widget_offers() {
    let loaded = shipped();
    for row in p2_rows() {
        let names = look_names(&loaded, &row.widget);
        assert!(names.contains(&row.to), "{row:?} in {names:?}");
    }
}

/// An old saved form of a row: its kind, look and bind, as 0.4.1 saved it.
fn old_form(row: &migrate::Row) -> Value {
    let look = if row.look == "*" { "square" } else { &row.look };
    let mut w =
        json!({ "id": "k", "kind": row.kind, "x": 0, "y": 0, "w": 3, "h": 3, "look": look });
    match row.kind.as_str() {
        "widget" => {
            w["widget"] = json!(row.of);
            w["look"] = json!("action-button");
            w["options"] = json!({ "does": row.does });
        }
        "file" => w["bind"] = json!({ "kind": "file", "id": row.of }),
        "action" => w["bind"] = json!({ "kind": "action", "id": row.of }),
        "readout" => w["bind"] = json!({ "kind": "value", "id": row.of }),
        kind => w["bind"] = json!({ "kind": kind }),
    }
    w
}

fn opened(saved: Value) -> Value {
    let tab = json!({ "id": "t", "name": "T", "rows": 12, "widgets": [saved] });
    let check = check_tab(&tab, &Known::default(), true);
    assert_eq!(check.problems, Vec::<String>::new());
    to_js_value(&check.tab.unwrap())["widgets"][0].clone()
}

#[test]
fn a_saved_board_with_each_old_entry_opens_as_its_widget_and_look() {
    for row in p2_rows() {
        let now = opened(old_form(&row));
        assert_eq!(now["kind"], "widget", "{row:?}: {now}");
        assert_eq!(now["widget"], row.widget.as_str(), "{row:?}: {now}");
        assert_eq!(now["look"], row.to.as_str(), "{row:?}: {now}");
        if let Some(word) = &row.word {
            assert_eq!(
                now["boxes"]["word"]["text"],
                word.as_str(),
                "{row:?}: {now}"
            );
        }
        if let Some(title) = &row.title {
            assert_eq!(
                now["boxes"]["title"]["text"],
                title.as_str(),
                "{row:?}: {now}"
            );
        }
    }
    // The fuel low warning keeps the level a board set.
    let low = opened(
        json!({ "id": "k", "kind": "file", "x": 0, "y": 0, "w": 5, "h": 2, "look": "file",
        "bind": { "kind": "file", "id": "fuel-low-warn" }, "options": { "warnBelow": 40 } }),
    );
    assert_eq!(
        (&low["widget"], &low["look"], &low["options"]["warnBelow"]),
        (&json!("panel.fuel"), &json!("low-warn"), &json!(40))
    );
}

#[test]
fn each_absorbed_action_is_pressed_by_its_look_with_the_same_hold() {
    let loaded = shipped();
    let cat = catalog::current();
    for (action, id, look, state) in [
        (
            "v_set_quantum_mode",
            "operator_mode",
            "set-qtm-button",
            "qtm",
        ),
        (
            "v_set_scan_mode",
            "operator_mode",
            "set-scan-button",
            "scan",
        ),
        (
            "v_set_flight_mode",
            "operator_mode",
            "set-flt-button",
            "flt",
        ),
        ("v_set_guns_mode", "operator_mode", "set-gun-button", "gun"),
        ("v_transform_deploy", "transform", "deploy-button", "on"),
        ("v_transform_retract", "transform", "retract-button", "off"),
    ] {
        let (sent, hold) = send(&loaded, id, look, "main", state);
        assert_eq!(
            (action_of(&sent), hold),
            (Some(action.to_owned()), cat.default_hold(action)),
            "{action}"
        );
    }
    // The cycle was a flip: the Action key flips the reported side.
    assert_eq!(
        send(&loaded, "transform", "action-button", "main", "pressed").0,
        Assigned::Flip {
            data: "transform".into()
        }
    );
    // Each PING push sends the ping, as the old files did.
    for look in ["push-round", "push-square", "push-wide", "action-button"] {
        assert_eq!(
            send(&loaded, "v_invoke_ping", look, "main", "pressed").0,
            Assigned::Action {
                action: "v_invoke_ping".into()
            },
            "{look}"
        );
    }
}

fn position(position: &str) -> Assigned {
    Assigned::Set {
        data: "operator_mode".into(),
        position: position.into(),
        action: catalog::current().entering("operator_mode", position),
    }
}

#[test]
fn the_rockers_set_the_positions_the_old_files_set() {
    let loaded = shipped();
    let r = |look: &str, state: &str| send(&loaded, "operator_mode", look, "main", state).0;
    // QTM/FLT is the shared rocker on a rocker-2, upright, each side its set position.
    assert_eq!(r("rocker-qtm-flt", "left"), position("qtm"));
    assert_eq!(r("rocker-qtm-flt", "right"), position("flt"));
    for (look, state, at) in [
        ("rocker-qtm-scan-flt", "qtm", "qtm"),
        ("rocker-qtm-scan-flt", "scan", "scan"),
        ("rocker-qtm-scan-flt", "flt", "flt"),
        ("rocker-gun-msl", "gun", "gun"),
        ("rocker-gun-centre-msl", "gun", "gun"),
    ] {
        assert_eq!(r(look, state), position(at), "{look} {state}");
    }
    // MSL is read only: the gun rockers have no state that sets it.
    for look in ["rocker-gun-msl", "rocker-gun-centre-msl"] {
        let c = support::widgets3::control(&loaded, "operator_mode", look, "main");
        assert!(c.state("msl").is_none_or(|s| !s.can), "{look}");
    }
}

#[test]
fn transform_and_operator_mode_offer_no_look_drawn_for_another_switch_or_two_positions() {
    let loaded = shipped();
    let transform = look_names(&loaded, "transform");
    for gear_only in ["gear-key", "gear-tile", "lever"] {
        assert!(!transform.contains(&gear_only.to_owned()), "{transform:?}");
    }
    let op = look_names(&loaded, "operator_mode");
    assert!(
        !op.contains(&"selector".to_owned()) && !op.contains(&"switch".to_owned()),
        "{op:?}"
    );
}
