//! The settings switches: each on or off value the game reports with its own enable, disable and
//! toggle actions is one switch widget under its value id, and the four IFCS sets it does not
//! report are one action widget each. Every old action key opens as the look that presses the
//! same action, with the same hold.

mod support;

use sc_core::catalog;
use sc_service::dashboard::{Known, check_tab, migrate};
use sc_service::json::to_js_value;
use serde_json::{Value, json};
use support::widgets3::{actions, default_of, look_names, shipped};

const SWITCHES: &[&str] = &[
    "flight.cruise",
    "flight.gravity_compensation",
    "flight.speed_limiter",
    "weapons.gimbals_locked",
    "weapons.precision_lines",
    "weapons.use_lag_pips",
    "weapons.use_fading_pips",
    "weapons.magnified_ui",
    "weapons.staggered_fire",
    "ship.doors",
];
const UNREPORTED: &[&str] = &[
    "v_ifcs_core_toggle",
    "v_ifcs_stability_toggle",
    "v_ifcs_wind_compensation_toggle",
    "v_ifcs_command_toggle",
];

fn rows() -> Vec<migrate::Row> {
    let file: Value =
        serde_json::from_str(include_str!("../../../pages/retire/retire-settings.json")).unwrap();
    let mine: Vec<(String, String, String)> = file["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let s = |k: &str| r[k].as_str().unwrap_or_default().to_owned();
            (s("kind"), s("look"), s("of"))
        })
        .collect();
    let rows: Vec<migrate::Row> = migrate::retire()
        .rows
        .iter()
        .filter(|r| mine.contains(&(r.kind.clone(), r.look.clone(), r.of.clone())))
        .cloned()
        .collect();
    assert_eq!(rows.len(), mine.len(), "every settings row is read");
    rows
}

#[test]
fn each_setting_is_one_switch_under_its_value_id_with_its_keys() {
    let loaded = shipped();
    let errors: Vec<String> = loaded
        .errors
        .iter()
        .map(|e| format!("{}: {} {}", e.file, e.key, e.reason))
        .collect();
    assert_eq!(errors, Vec::<String>::new());
    let cat = catalog::current();
    for id in SWITCHES {
        let w = loaded.v3.widget(id).unwrap();
        assert_eq!(w.data_kind, "switch", "{id}");
        assert!(cat.toggle_by_id(id).is_some(), "{id} is a switch");
        // The value stays, so sharing, the Configuration panel and saved lamps read it as before.
        assert!(cat.is_value(id), "{id} is still a value");
        let names = look_names(&loaded, id);
        for want in [
            "lamp",
            "button",
            "action-button",
            "on-key",
            "off-key",
            "readout",
        ] {
            assert!(names.iter().any(|n| n == want), "{id}: {names:?}");
        }
        // The generated value widget does not stand beside it.
        assert_eq!(
            loaded.v3.widgets.iter().filter(|w| &w.id == id).count(),
            1,
            "{id} is one widget"
        );
    }
    for id in UNREPORTED {
        assert_eq!(default_of(&loaded, id).as_deref(), Some("latch"), "{id}");
        // Nothing reports it, so its next goes round its states from the last press.
        let c = support::widgets3::control(&loaded, id, "latch", "main");
        assert_eq!(c.next_send(), None, "{id}");
    }
}

#[test]
fn a_saved_board_with_each_old_action_key_opens_as_the_look_that_presses_it() {
    let loaded = shipped();
    let cat = catalog::current();
    let mut checked = 0;
    for row in rows().into_iter().filter(|r| r.kind != "config") {
        let names = look_names(&loaded, &row.widget);
        assert!(names.contains(&row.to), "{row:?} in {names:?}");
        let bind = match row.kind.as_str() {
            "action" => json!({ "kind": "action", "id": row.of }),
            _ => json!({ "kind": "value", "id": row.of }),
        };
        let old = json!({ "id": "k", "kind": row.kind, "look": if row.look == "*" { "square" } else { &row.look },
            "bind": bind, "x": 0, "y": 0, "w": 3, "h": 3 });
        let tab = json!({ "id": "t", "name": "T", "rows": 12, "widgets": [old] });
        let check = check_tab(&tab, &Known::default(), true);
        assert_eq!(check.problems, Vec::<String>::new(), "{row:?}");
        let now = to_js_value(&check.tab.unwrap())["widgets"][0].clone();
        assert_eq!(now["widget"], row.widget.as_str(), "{row:?}");
        assert_eq!(now["look"], row.to.as_str(), "{row:?}");
        if row.kind != "action" {
            continue;
        }
        // Its look presses the old action, with the old hold.
        let sends: Vec<(Option<String>, bool)> = actions(&loaded, &row.widget, &row.to)
            .into_iter()
            .map(|(a, hold, _)| (Some(a), hold))
            .collect();
        let is_toggle = cat
            .toggle_by_id(&row.widget)
            .is_some_and(|t| t.toggle == row.of);
        assert!(
            sends.contains(&(Some(row.of.clone()), cat.default_hold(&row.of)))
                || (is_toggle && row.to == "action-button"),
            "{row:?}: {sends:?}"
        );
        checked += 1;
    }
    assert_eq!(checked, 42, "every action row");
}

#[test]
fn the_status_grid_is_one_panel_of_its_22_tiles_and_an_old_grid_opens_as_it() {
    let loaded = shipped();
    let w = loaded.v3.widget("panel.status-grid").unwrap();
    assert_eq!(w.name, "Status grid");
    assert_eq!(w.default.as_deref(), Some("tiles"));
    let slots = w.data.as_object().unwrap().len();
    assert_eq!(
        slots, 22,
        "more than the 16 a panel could name before 0.4.2"
    );
    let old = json!({ "id": "g", "kind": "config", "look": "tiles", "bind": { "kind": "config" },
        "x": 0, "y": 0, "w": 8, "h": 6, "label": "Ship status" });
    let tab = json!({ "id": "t", "name": "T", "rows": 12, "widgets": [old] });
    let check = check_tab(&tab, &Known::default(), true);
    assert_eq!(check.problems, Vec::<String>::new());
    let now = to_js_value(&check.tab.unwrap())["widgets"][0].clone();
    assert_eq!(now["kind"], "widget");
    assert_eq!(now["widget"], "panel.status-grid");
    assert_eq!(now["look"], "tiles");
    assert_eq!(now["boxes"]["title"]["text"], "Ship status");
    assert_eq!((now["w"].as_u64(), now["h"].as_u64()), (Some(8), Some(6)));
}
