//! Part 3 of the mass conversion: the actor, location and session widgets that were format 1
//! files or native panels load as format 2 widgets with their looks in order, and a board saved
//! with any old entry they replace opens as that widget and look.

mod support;

use sc_service::dashboard::migrate;
use serde_json::{Map, Value, json};
use support::widgets3::{look_names, shipped};

#[test]
fn the_p3_widgets_load_with_their_own_looks_first() {
    let loaded = shipped();
    let errors: Vec<String> = loaded
        .errors
        .iter()
        .map(|e| format!("{}: {} {}", e.file, e.key, e.reason))
        .collect();
    assert_eq!(errors, Vec::<String>::new());
    for (id, first) in [
        ("actor.gravity", &["readout", "bar", "gravity-key"][..]),
        ("panel.atmosphere", &["air-key"]),
        ("panel.zones", &["chips"]),
        ("panel.session", &["rows"]),
    ] {
        let looks = look_names(&loaded, id);
        assert_eq!(&looks[..first.len()], first, "{id}: {looks:?}");
        let mut seen = looks.clone();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), looks.len(), "{id}: no look twice");
    }
}

fn saved(kind: &str, look: &str, bind: Value) -> Map<String, Value> {
    json!({ "id": "w", "kind": kind, "look": look, "bind": bind, "x": 2, "y": 3, "w": 4, "h": 3 })
        .as_object()
        .unwrap()
        .clone()
}

#[test]
fn a_board_with_each_old_entry_opens_as_its_widget_and_look() {
    let file = |id: &str| json!({ "kind": "file", "id": id });
    let value = |id: &str| json!({ "kind": "value", "id": id });
    let cases = [
        (
            saved("file", "file", file("state-gravity")),
            "actor.gravity",
            "gravity-key",
        ),
        (
            saved("readout", "state-tile", value("actor.gravity")),
            "actor.gravity",
            "gravity-key",
        ),
        (
            saved("readout", "number", value("actor.gravity")),
            "actor.gravity",
            "readout",
        ),
        (
            saved("readout", "bar", value("actor.gravity")),
            "actor.gravity",
            "bar",
        ),
        (
            saved("file", "file", file("state-atmosphere")),
            "panel.atmosphere",
            "air-key",
        ),
        (
            saved("readout", "state-tile", value("actor.breathable")),
            "panel.atmosphere",
            "air-key",
        ),
        (
            saved("file", "file", file("zone-chips")),
            "panel.zones",
            "chips",
        ),
        (
            saved("readout", "zone-chips", value("location.armistice")),
            "panel.zones",
            "chips",
        ),
        (
            saved("file", "file", file("session")),
            "panel.session",
            "rows",
        ),
        (
            saved("status", "session", json!({ "kind": "status" })),
            "panel.session",
            "rows",
        ),
    ];
    let loaded = shipped();
    for (old, widget, look) in cases {
        let what = format!("{} {}", old["kind"], old["look"]);
        let now = migrate::migrate(&old).unwrap_or_else(|| panic!("{what} migrates"));
        assert_eq!(now["kind"], "widget", "{what}");
        assert_eq!(now["widget"], widget, "{what}");
        assert_eq!(now["look"], look, "{what}");
        for key in ["x", "y", "w", "h"] {
            assert_eq!(now[key], old[key], "{what} keeps its {key}");
        }
        assert!(
            look_names(&loaded, widget).iter().any(|l| l == look),
            "{what}: {widget} offers {look}"
        );
    }
}

#[test]
fn the_entries_p3_held_back_open_as_the_shared_panel_looks() {
    // A column or dial opens as its widget's look of the same name (retire-coverage.json); the
    // status strip and contract card, held back by p3, open as the shared panel looks that landed
    // on the main branch.
    for (look, id) in [
        ("column", "actor.body_temperature"),
        ("dial", "actor.external_temperature"),
    ] {
        let old = saved("readout", look, json!({ "kind": "value", "id": id }));
        let now = migrate::migrate(&old).unwrap_or_else(|| panic!("readout {look} migrates"));
        assert_eq!((&now["widget"], &now["look"]), (&json!(id), &json!(look)));
    }
    for (kind, look, widget, to) in [
        ("status", "strip", "panel.status", "strip"),
        ("contract", "card", "panel.contract", "card"),
    ] {
        let old = saved(kind, look, json!({ "kind": kind }));
        let now = migrate::migrate(&old).unwrap_or_else(|| panic!("{kind} {look} migrates"));
        assert_eq!(now["widget"], widget, "{kind} {look}");
        assert_eq!(now["look"], to, "{kind} {look}");
    }
}
