//! Shields is one panel widget over the shield total and the faces and countermeasures lists: it
//! loads with its looks in order, and a board saved with any old shields entry or file opens as
//! that widget and look.

mod support;

use sc_service::dashboard::migrate;
use serde_json::{Map, Value, json};
use support::widgets3::{look_names, shipped};

#[test]
fn shields_loads_with_its_own_looks_first_and_the_lists_it_reads() {
    let loaded = shipped();
    let errors: Vec<String> = loaded
        .errors
        .iter()
        .map(|e| format!("{}: {} {}", e.file, e.key, e.reason))
        .collect();
    assert_eq!(errors, Vec::<String>::new());
    let looks = look_names(&loaded, "panel.shields");
    assert_eq!(
        looks[..4],
        ["plan", "combat", "ring", "face-bars"],
        "{looks:?}"
    );
    let mut seen = looks.clone();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), looks.len(), "no look twice: {looks:?}");
    let cat = sc_core::catalog::current();
    for id in ["shields.faces", "countermeasures"] {
        assert!(cat.list_by_id(id).is_some(), "{id} is a catalog list");
    }
}

fn saved(kind: &str, look: &str, bind: Value) -> Map<String, Value> {
    json!({ "id": "w", "kind": kind, "look": look, "bind": bind, "x": 2, "y": 3, "w": 6, "h": 6, "label": "Mine" })
        .as_object()
        .unwrap()
        .clone()
}

#[test]
fn a_board_with_each_old_shields_entry_opens_as_its_look() {
    let shields = || json!({ "kind": "shields" });
    let file = |id: &str| json!({ "kind": "file", "id": id });
    let cases = [
        (saved("shields", "outline", shields()), "plan"),
        (saved("shields", "combat", shields()), "combat"),
        (saved("shields", "ring", shields()), "ring"),
        (saved("shields", "facebars", shields()), "face-bars"),
        (saved("file", "file", file("combat-shields")), "combat"),
        (saved("file", "file", file("shield-ring")), "ring"),
        (saved("file", "file", file("shield-face-bars")), "face-bars"),
    ];
    let loaded = shipped();
    let offered = look_names(&loaded, "panel.shields");
    for (old, look) in cases {
        let what = format!("{} {}", old["kind"], old["look"]);
        let now = migrate::migrate(&old).unwrap_or_else(|| panic!("{what} migrates"));
        assert_eq!(now["kind"], "widget", "{what}");
        assert_eq!(now["widget"], "panel.shields", "{what}");
        assert_eq!(now["look"], look, "{what}");
        for key in ["x", "y", "w", "h", "label"] {
            assert_eq!(now[key], old[key], "{what} keeps its {key}");
        }
        assert!(offered.iter().any(|l| l == look), "{what}: offers {look}");
    }
    // The keybind controls look stays removed, not migrated.
    assert_eq!(
        migrate::migrate(&saved("shields", "controls", shields())),
        None
    );
}

#[test]
fn shields_is_one_entry_whose_level_looks_draw_the_shield_total() {
    let loaded = shipped();
    let looks = look_names(&loaded, "panel.shields");
    assert_eq!(
        looks,
        [
            "plan",
            "combat",
            "ring",
            "face-bars",
            "outline-bars",
            "arc",
            "readout",
            "bar"
        ],
        "the level's arc, readout and bar are looks of Shields"
    );
    let w = loaded.v3.widget("panel.shields").unwrap();
    assert_eq!(w.name, "Shields");
    for name in ["arc", "readout", "bar"] {
        let c = w.choice(name).unwrap();
        assert_eq!(c.slot.as_deref(), Some("total"), "{name}");
        assert_eq!(w.data["total"], "ship.shields", "{name}");
    }
    // The level and the face list it took in are its looks now, as a retire row says.
    let rows = &migrate::retire().rows;
    for of in ["ship.shields", "list.shields.faces"] {
        assert!(
            rows.iter()
                .any(|r| r.kind == "widget" && r.of == of && r.widget == "panel.shields"),
            "{of} moves into Shields"
        );
    }
}

#[test]
fn a_board_with_the_old_level_or_face_list_opens_as_shields_in_the_matching_look() {
    let widget = |id: &str, look: &str| {
        json!({ "id": "w", "kind": "widget", "widget": id, "look": look, "x": 1, "y": 2, "w": 3, "h": 2, "label": "Mine", "options": { "scale": [0, 1] } })
            .as_object()
            .unwrap()
            .clone()
    };
    let value = || json!({ "kind": "value", "id": "ship.shields" });
    let cases = [
        (widget("ship.shields", "readout"), "readout"),
        (widget("ship.shields", "bar"), "bar"),
        (widget("list.shields.faces", "rows"), "face-bars"),
        (saved("readout", "number", value()), "readout"),
        (saved("readout", "bar", value()), "bar"),
        (saved("readout", "arc", value()), "arc"),
    ];
    let loaded = shipped();
    let offered = look_names(&loaded, "panel.shields");
    for (old, look) in cases {
        let what = serde_json::Value::Object(old.clone()).to_string();
        let now = migrate::migrate(&old).unwrap_or_else(|| panic!("{what} migrates"));
        assert_eq!(now["kind"], "widget", "{what}");
        assert_eq!(now["widget"], "panel.shields", "{what}");
        assert_eq!(now["look"], look, "{what}");
        for key in ["x", "y", "w", "h", "label"] {
            assert_eq!(now[key], old[key], "{what} keeps its {key}");
        }
        assert!(offered.iter().any(|l| l == look), "{what}: offers {look}");
    }
    // A level that reads a crewmate moves too, and keeps whose card it reads: the panel's level
    // looks draw its one value slot. A look that draws the faces list would not keep it. Which
    // widgets read values comes from the widget set the catalog carries, as in the service.
    let library = sc_service::widgets::WidgetLibrary::reading(None, None);
    sc_core::catalog::reading(&library.current(), || {
        let mut crewmate = widget("ship.shields", "readout");
        crewmate.insert("reads".into(), json!("m1"));
        let mut native = saved("readout", "number", value());
        native.insert("reads".into(), json!("m1"));
        for old in [crewmate, native] {
            let what = serde_json::Value::Object(old.clone()).to_string();
            let now = migrate::migrate(&old).unwrap_or_else(|| panic!("{what} migrates"));
            assert_eq!(now["widget"], "panel.shields", "{what}");
            assert_eq!(now["look"], "readout", "{what}");
            assert_eq!(now["reads"], "m1", "{what}");
        }
        let mut faces = widget("list.shields.faces", "rows");
        faces.insert("reads".into(), json!("m1"));
        let now = migrate::migrate(&faces).expect("the faces list migrates");
        assert_eq!(now["look"], "face-bars");
        assert!(now.get("reads").is_none(), "{now:?}");
    });
}
