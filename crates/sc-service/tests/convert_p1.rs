//! The p1 conversion (ship systems): the Ship and Power switches, the power flags and cautions,
//! the power, doors and configuration panels and port locks load as widgets with their looks;
//! every old entry they took in opens as its new widget and look, and presses what it pressed.

mod support;

use std::collections::HashSet;

use sc_core::catalog;
use sc_service::dashboard::{Known, check_tab, migrate};
use sc_service::json::to_js_value;
use sc_service::widgets::format3::Assigned;
use serde_json::{Value, json};
use support::widgets3::{actions, default_of, look_names, send, shipped};

const SWITCHES: &[&str] = &[
    "lights",
    "decoupled",
    "door_locks",
    "esp",
    "gsafe",
    "light_amp",
    "proximity",
    "vtol",
    "power.shields",
    "power.thrusters",
    "power.weapons",
];

const PANELS: &[&str] = &[
    "panel.power",
    "panel.doors",
    "panel.configuration",
    "v_lock_all_ports",
];

/// The p1 rows as the service read them.
fn p1_rows() -> Vec<migrate::Row> {
    let file: Value =
        serde_json::from_str(include_str!("../../../pages/retire/retire-p1.json")).unwrap();
    let mine: Vec<(String, String, String, String)> = file["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let s = |k: &str| r[k].as_str().unwrap_or_default().to_owned();
            (s("kind"), s("look"), s("of"), s("does"))
        })
        .collect();
    let rows: Vec<migrate::Row> = migrate::retire()
        .rows
        .iter()
        .filter(|r| {
            mine.contains(&(
                r.kind.clone(),
                r.look.clone(),
                r.of.clone(),
                r.does.clone().unwrap_or_default(),
            ))
        })
        .cloned()
        .collect();
    assert_eq!(rows.len(), mine.len(), "every p1 row is read");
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
    let switch: &[&str] = &[
        "lamp",
        "button",
        "light-switch",
        "push",
        "action-button",
        "on-button",
        "off-button",
    ];
    let first: &[(&str, &str, &[&str])] = &[
        ("lights", "light-switch", switch),
        ("vtol", "button", switch),
        ("door_locks", "button", switch),
        (
            "esp",
            "action-button",
            &["lamp", "action-button", "push-round", "push-square"],
        ),
        ("power.shields", "button", switch),
        ("power.gravity_generators", "lamp", &["lamp", "readout"]),
        ("caution.pwr", "lamp", &["lamp", "readout"]),
        ("panel.power", "columns", &["columns", "pip-stack"]),
        ("panel.doors", "selector", &["selector"]),
        ("panel.configuration", "list", &["list"]),
        (
            "v_lock_all_ports",
            "switch",
            &[
                "switch",
                "action-button",
                "lock-push",
                "unlock-push",
                "toggle-push",
            ],
        ),
    ];
    for (id, default, looks) in first {
        assert_eq!(default_of(&loaded, id).as_deref(), Some(*default), "{id}");
        let names = look_names(&loaded, id);
        assert_eq!(&names[..looks.len()], *looks, "{id}: {names:?}");
    }
    let door_locks = look_names(&loaded, "door_locks");
    for n in ["push-round-lock", "push-square-lock", "push-wide-lock"] {
        assert!(door_locks.contains(&n.to_owned()), "{door_locks:?}");
    }
    for id in ["power.shields", "power.thrusters"] {
        assert!(look_names(&loaded, id).contains(&"rocker-window".to_owned()));
    }
}

#[test]
fn no_look_strip_repeats_a_name_or_offers_the_gear_looks() {
    let loaded = shipped();
    for id in SWITCHES.iter().chain(PANELS) {
        let w = loaded.v3.widget(id).unwrap();
        let mut seen = HashSet::new();
        for c in &w.choices {
            assert!(seen.insert(c.name.clone()), "{id} shows {} twice", c.name);
        }
        let names = look_names(&loaded, id);
        for gear_only in ["gear-key", "gear-tile", "lever"] {
            assert!(!names.contains(&gear_only.to_owned()), "{id}: {names:?}");
        }
    }
}

#[test]
fn every_p1_row_lands_on_a_look_its_widget_offers() {
    let loaded = shipped();
    for row in p1_rows() {
        let names = look_names(&loaded, &row.widget);
        assert!(names.contains(&row.to), "{row:?} in {names:?}");
    }
}

/// An old saved form of a row, as 0.4.1 saved it.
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
        "toggle" => w["bind"] = json!({ "kind": "toggle", "id": row.of }),
        "readout" | "lamp" => w["bind"] = json!({ "kind": "value", "id": row.of }),
        kind => w["bind"] = json!({ "kind": kind }),
    }
    if row.invert {
        w["bind"]["invert"] = json!(true);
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
    for row in p1_rows() {
        let now = opened(old_form(&row));
        assert_eq!(now["kind"], "widget", "{row:?}: {now}");
        assert_eq!(now["widget"], row.widget.as_str(), "{row:?}: {now}");
        assert_eq!(now["look"], row.to.as_str(), "{row:?}: {now}");
        if let Some(title) = &row.title {
            assert_eq!(
                now["boxes"]["title"]["text"],
                title.as_str(),
                "{row:?}: {now}"
            );
        }
    }
}

#[test]
fn each_absorbed_action_is_pressed_by_its_look_with_the_same_hold() {
    let loaded = shipped();
    let cat = catalog::current();
    let mut checked = 0;
    for row in p1_rows().iter().filter(|r| r.kind == "action") {
        let sent = actions(&loaded, &row.widget, &row.to);
        let found = sent.iter().find(|(a, _, _)| *a == row.of);
        let Some((_, hold, follows)) = found else {
            panic!("{row:?} sends {sent:?}");
        };
        assert!(*follows || *hold == cat.default_hold(&row.of), "{row:?}");
        checked += 1;
    }
    assert_eq!(checked, 34, "every action row");
}

#[test]
fn the_panels_press_their_switch_slots_and_port_locks_press_lock_and_unlock() {
    let loaded = shipped();
    let cat = catalog::current();
    for (id, look, ctl, state, action) in [
        (
            "panel.power",
            "columns",
            "weapons_switch",
            "on",
            "v_power_set_weapons_on",
        ),
        (
            "panel.power",
            "columns",
            "thrusters",
            "off",
            "v_power_set_thrusters_off",
        ),
        (
            "panel.power",
            "columns",
            "shields_switch",
            "on",
            "v_power_set_shields_on",
        ),
        (
            "panel.power",
            "pip-stack",
            "thrusters",
            "on",
            "v_power_set_thrusters_on",
        ),
        (
            "panel.power",
            "pip-stack",
            "shields_switch",
            "off",
            "v_power_set_shields_off",
        ),
        (
            "v_lock_all_ports",
            "switch",
            "main",
            "left",
            "v_lock_all_ports",
        ),
        (
            "v_lock_all_ports",
            "switch",
            "main",
            "right",
            "v_unlock_all_ports",
        ),
    ] {
        let (sent, hold) = send(&loaded, id, look, ctl, state);
        assert_eq!(
            (support::widgets3::action_of(&sent), hold),
            (Some(action.to_owned()), cat.default_hold(action)),
            "{id} {look} {ctl} {state}"
        );
    }
    // A configuration line flips its switch from the game's reading, as the old toggle area did.
    for data in ["decoupled", "gsafe"] {
        let c = support::widgets3::control(&loaded, "panel.configuration", "list", data);
        assert_eq!(
            c.next_send(),
            Some(Assigned::Flip { data: data.into() }),
            "{data}"
        );
    }
}
