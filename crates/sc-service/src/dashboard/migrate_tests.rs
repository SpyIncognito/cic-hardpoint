//! Boards saved by 0.4.1 holding any of the five: each widget becomes the widget and the look
//! it was, in its place and size, and the file goes to version 5 after a dated copy.

use std::fs;

use serde_json::{Value, json};

use super::store::utc_date;
use super::*;
use crate::json::to_js_value;

fn w(id: &str, kind: &str, x: u32, w: u32, h: u32, bind: Value, look: &str) -> Value {
    json!({ "id": id, "kind": kind, "x": x, "y": 0, "w": w, "h": h, "bind": bind, "look": look })
}

fn file(id: &str) -> Value {
    json!({ "kind": "file", "id": id })
}

/// A board as 0.4.1 saved it: pulse sweep, both NAV/SCM rockers, the round ATC push, and a
/// sequence named weapons.
fn board_0_4_1() -> Value {
    json!({ "id": "main", "name": "Ship", "rows": 4, "widgets": [
        w("hr", "file", 0, 4, 3, file("pulse-sweep"), "file"),
        w("r2", "file", 4, 2, 2, file("nav-scm-rocker"), "file"),
        w("r3", "file", 6, 3, 2, file("nav-scm-rocker-3"), "file"),
        w("atc", "file", 9, 2, 2, file("push-round"), "file"),
        w("wpn", "sequence", 11, 3, 3, json!({ "kind": "sequence", "id": "weapons" }), "push"),
        w("lev", "toggle", 14, 2, 4, json!({ "kind": "toggle", "id": "gear" }), "lever"),
    ] })
}

#[test]
fn a_0_4_1_board_opens_as_the_same_widgets_and_looks_in_the_same_places() {
    let check = check_tab(&board_0_4_1(), &Known::default(), true);
    assert_eq!(check.problems, Vec::<String>::new());
    let tab = to_js_value(&check.tab.unwrap());
    let widgets = tab["widgets"].as_array().unwrap();
    let as_stored = |i: usize| {
        let w = &widgets[i];
        (
            w["widget"].as_str(),
            w["look"].as_str(),
            w["x"].as_u64(),
            w["w"].as_u64(),
            w["h"].as_u64(),
        )
    };
    assert_eq!(
        as_stored(0),
        (
            Some("actor.heart_rate"),
            Some("pulse-sweep"),
            Some(0),
            Some(4),
            Some(3)
        )
    );
    assert_eq!(
        as_stored(1),
        (
            Some("master_mode"),
            Some("rocker"),
            Some(4),
            Some(2),
            Some(2)
        )
    );
    assert_eq!(
        as_stored(2),
        (
            Some("master_mode"),
            Some("rocker-3"),
            Some(6),
            Some(3),
            Some(2)
        )
    );
    assert_eq!(
        as_stored(3),
        (
            Some("v_atc_request"),
            Some("push-round"),
            Some(9),
            Some(2),
            Some(2)
        )
    );
    assert_eq!(widgets[3]["boxes"], json!({ "word": { "text": "ATC" } }));
    assert!(
        widgets[3].get("options").is_none(),
        "the word is the word box's text now"
    );
    assert_eq!(
        as_stored(5),
        (Some("gear"), Some("lever"), Some(14), Some(2), Some(4))
    );
    assert_eq!(widgets[0]["kind"], WIDGET_KIND);
    assert!(widgets[0].get("bind").is_none());
}

#[test]
fn a_migrated_widget_keeps_the_title_its_old_form_showed() {
    let check = check_tab(&board_0_4_1(), &Known::default(), true);
    let tab = to_js_value(&check.tab.unwrap());
    let label = |i: usize| {
        assert!(tab["widgets"][i].get("label").is_none());
        tab["widgets"][i]["boxes"]["title"]["text"]
            .as_str()
            .map(str::to_owned)
    };
    assert_eq!(label(0).as_deref(), Some("Pulse"), "the pulse sweep file");
    assert_eq!(label(1).as_deref(), Some("Flight mode"));
    assert_eq!(label(2).as_deref(), Some("Flight mode"));
    assert_eq!(
        label(5),
        None,
        "the lever showed Landing gear, the widget's own name"
    );
    // A label the player gave is kept over the old title.
    let mut mine = board_0_4_1();
    mine["widgets"][1]["label"] = json!("Mine");
    let tab = to_js_value(&check_tab(&mine, &Known::default(), true).tab.unwrap());
    assert_eq!(tab["widgets"][1]["boxes"]["title"]["text"], "Mine");
}

#[test]
fn an_old_board_with_a_sequence_named_weapons_keeps_it() {
    let check = check_tab(&board_0_4_1(), &Known::default(), true);
    let tab = to_js_value(&check.tab.unwrap());
    assert_eq!(tab["widgets"][4], board_0_4_1()["widgets"][4]);
}

#[test]
fn a_widget_and_look_is_kept_as_stored_whatever_its_widget_file_says() {
    // Its file may be missing or refused at load: the board keeps it, the page shows why.
    let gone = json!({ "id": "mine", "kind": "widget", "widget": "my.gone_widget", "x": 0, "y": 0,
        "w": 2, "h": 2, "look": "my-look", "options": { "positions": ["a", "b"] },
        "boxes": { "word": { "text": "HI" } } });
    let tab = json!({ "id": "t", "name": "T", "rows": 4, "widgets": [gone] });
    let check = check_tab(&tab, &Known::default(), true);
    assert_eq!(check.problems, Vec::<String>::new());
    assert_eq!(
        to_js_value(&check.tab.unwrap())["widgets"][0],
        tab["widgets"][0]
    );

    let mut bad = tab.clone();
    bad["widgets"][0]["boxes"] = json!({ "word": { "text": "<b>" } });
    assert!(!check_tab(&bad, &Known::default(), true).problems.is_empty());
}

#[test]
fn a_widget_and_looks_text_box_choices_are_kept_and_bounded() {
    let boxes = json!({ "title": { "text": "Pulse", "size": 14, "offset": [3, -2] }, "value": { "size": 30.5 } });
    let tab = |boxes: Value| {
        json!({ "id": "t", "name": "T", "rows": 4, "widgets": [{ "id": "hr", "kind": "widget",
            "widget": "actor.heart_rate", "x": 0, "y": 0, "w": 3, "h": 2, "look": "readout", "boxes": boxes }] })
    };
    let check = check_tab(&tab(boxes.clone()), &Known::default(), true);
    assert_eq!(check.problems, Vec::<String>::new());
    assert_eq!(
        to_js_value(&check.tab.unwrap())["widgets"][0]["boxes"],
        boxes
    );
    for bad in [
        json!({ "title": { "text": "<b>" } }),
        json!({ "title": { "text": "x".repeat(41) } }),
        json!({ "title": { "size": 2 } }),
        json!({ "title": { "size": "big" } }),
        json!({ "title": { "offset": [201, 0] } }),
        json!({ "title": { "offset": [1] } }),
        json!({ "title": { "colour": "red" } }),
        json!({ "9lives": { "size": 12 } }),
        json!({ "title": 12 }),
        json!([]),
    ] {
        assert!(
            !check_tab(&tab(bad.clone()), &Known::default(), true)
                .problems
                .is_empty(),
            "{bad}"
        );
    }
    let empty = check_tab(&tab(json!({ "title": {} })), &Known::default(), true);
    assert!(
        to_js_value(&empty.tab.unwrap())["widgets"][0]
            .get("boxes")
            .is_none()
    );
}

#[test]
fn a_format_3_types_numbered_text_boxes_keep_their_choices() {
    let tab = |boxes: Value| {
        json!({ "id": "t", "name": "T", "rows": 4, "widgets": [{ "id": "hr", "kind": "widget",
            "widget": "actor.heart_rate", "x": 0, "y": 0, "w": 3, "h": 2, "look": "readout", "boxes": boxes }] })
    };
    let boxes = json!({ "1": { "size": 14, "offset": [0, 3] }, "12": { "text": "BPM" } });
    let check = check_tab(&tab(boxes.clone()), &Known::default(), true);
    assert_eq!(check.problems, Vec::<String>::new());
    assert_eq!(
        to_js_value(&check.tab.unwrap())["widgets"][0]["boxes"],
        boxes
    );
    for bad in ["0", "01", "1000", "-1", "1.5"] {
        let check = check_tab(
            &tab(json!({ bad: { "size": 12 } })),
            &Known::default(),
            true,
        );
        assert!(!check.problems.is_empty(), "{bad}");
    }
}

#[test]
fn the_first_version_5_write_keeps_a_dated_copy_of_the_version_4_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dashboards.json");
    let mut v4 = json!({ "schemaVersion": 4, "active": "generic", "switchOnShipChange": false,
        "dashboards": [{ "id": "generic", "name": "Generic", "tabs": [board_0_4_1()] }] });
    v4["dashboards"][0]["tabs"][0]["widgets"]
        .as_array_mut()
        .unwrap()
        .retain(|w| w["kind"] == "file");
    let text = crate::json::to_pretty_text(&v4);
    fs::write(&path, &text).unwrap();
    let store = DashboardStore::new(Some(path.clone()));
    assert_eq!(store.file_problem(), None);
    store.add_tab(None).unwrap();
    let written: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["schemaVersion"], WIDGET_FILE_SCHEMA_VERSION);
    let copy = versioned_bak_path(&path, 4, &utc_date(std::time::SystemTime::now()));
    assert_eq!(fs::read_to_string(copy).unwrap(), text);
    assert_eq!(
        to_js_value(&store.get())["schemaVersion"],
        WIDGET_SCHEMA_VERSION
    );
}

#[test]
fn the_retire_table_is_the_shipped_slice_file_and_the_ship_list_names_it() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let list = fs::read_to_string(root.join("tools/shipped-files.txt")).unwrap();
    assert!(
        list.lines()
            .any(|l| l.split_whitespace().eq(["pages/retire/*.json", "retire/"])),
        "tools/shipped-files.txt does not ship pages/retire/*.json"
    );
    let slice = fs::read(root.join("pages/retire/retire-slice.json")).unwrap();
    let rows = migrate::parse_rows([("retire-slice.json", &slice[..])]).unwrap();
    assert_eq!(rows.len(), 38);
    let mut names: Vec<String> = fs::read_dir(root.join("pages/retire"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("retire-") && n.ends_with(".json"))
        .collect();
    names.sort();
    let files: Vec<(String, Vec<u8>)> = names
        .into_iter()
        .map(|n| {
            let bytes = fs::read(root.join("pages/retire").join(&n)).unwrap();
            (n, bytes)
        })
        .collect();
    let all = migrate::parse_rows(files.iter().map(|(n, b)| (n.as_str(), &b[..]))).unwrap();
    assert_eq!(migrate::retire().rows, all);
}

#[test]
fn retire_files_merge_in_name_order_and_refuse_an_old_entry_retired_twice() {
    let one = br#"{ "format": 1, "rows": [{ "kind": "lamp", "look": "*", "of": "gear", "widget": "gear", "to": "lamp" }] }"#;
    let two = br#"{ "format": 1, "rows": [{ "kind": "lamp", "look": "*", "of": "lights", "widget": "lights", "to": "lamp", "title": "Lights" }] }"#;
    let rows =
        migrate::parse_rows([("retire-a.json", &one[..]), ("retire-b.json", &two[..])]).unwrap();
    let ofs: Vec<&str> = rows.iter().map(|r| r.of.as_str()).collect();
    assert_eq!(ofs, ["gear", "lights"]);
    assert_eq!(rows[1].title.as_deref(), Some("Lights"));

    let again = migrate::parse_rows([("retire-a.json", &one[..]), ("retire-c.json", &one[..])]);
    assert_eq!(
        again.unwrap_err(),
        "retire/retire-c.json: the old entry kind \"lamp\", look \"*\", of \"gear\" is already retired by retire/retire-a.json"
    );
    let newer = br#"{ "format": 2, "rows": [] }"#;
    assert!(
        migrate::parse_rows([("retire-n.json", &newer[..])])
            .unwrap_err()
            .contains("format 2")
    );
    let unknown = br#"{ "format": 1, "rows": [{ "kind": "lamp", "look": "*", "of": "x", "widget": "x", "to": "lamp", "colour": 1 }] }"#;
    assert!(
        migrate::parse_rows([("retire-u.json", &unknown[..])])
            .unwrap_err()
            .contains("unknown field `colour`")
    );
}

#[test]
fn a_hand_written_widget_with_no_look_opens_in_the_look_its_widget_starts_with() {
    // A board written by hand left the look out of g-force and body temperature at 2 x 2, and
    // both were left out on load. Every catalog widget has a look to start with.
    let cat = std::sync::Arc::new(crate::widgets::read_all(None, None, None, 0));
    sc_core::catalog::reading(&cat, || {
        let placed = |id: &str, widget: &str, x: u32| json!({ "id": id, "kind": "widget", "widget": widget, "x": x, "y": 0, "w": 2, "h": 2 });
        let tab = json!({ "id": "t", "name": "T", "rows": 4, "widgets": [
            placed("gf", "ship.g_force", 0),
            placed("bt", "actor.body_temperature", 2),
            placed("gone", "my.gone_widget", 4),
        ] });
        // As the service reads its own file: the widget with no widget to start with is skipped.
        let check = check_tab(&tab, &Known::default(), false);
        assert_eq!(
            check.skipped,
            [
                "Tab \"T\", widget 3 (\"gone\"): skipped, it has no look, and its widget has none to start with"
            ]
        );
        let tab = to_js_value(&check.tab.unwrap());
        let looks: Vec<(&str, &str, u64)> = tab["widgets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    w["widget"].as_str().unwrap(),
                    w["look"].as_str().unwrap(),
                    w["w"].as_u64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            looks,
            [
                ("ship.g_force", "readout", 2),
                ("actor.body_temperature", "readout", 2)
            ]
        );
    });
}

/// The binds an old board saved with `"invert": true` that a row takes: Decoupled read the other
/// way round is the Coupled toggle. Any other inverted bind keeps its 0.4.1 form, since no widget
/// reads it the other way round; a player's own sequence keeps its form too (its id is the
/// player's, so no shipped row can name it).
const INVERTED_RETIRED: &[&str] = &["decoupled"];

fn bind_name(bind: BindKind) -> &'static str {
    match bind {
        BindKind::Value => "value",
        BindKind::Toggle => "toggle",
        BindKind::Action => "action",
        BindKind::Sequence => "sequence",
        BindKind::Mode => "mode",
        BindKind::Status => "status",
        BindKind::Shields => "shields",
        BindKind::Power => "power",
        BindKind::Weapons => "weapons",
        BindKind::Fuel => "fuel",
        BindKind::Config => "config",
        BindKind::Quantum => "quantum",
        BindKind::Contract => "contract",
        BindKind::Ports => "ports",
        BindKind::File => "file",
    }
}

/// Every id a saved board could give this kind and look's bind, as validation lets it: "" for a
/// bind with no id.
fn bind_ids(kind: &str, look: &str, bind: BindKind) -> Vec<String> {
    let cat = sc_core::catalog::current();
    let only = |all: Vec<String>, some: Option<&[&str]>| match some {
        Some(some) => all
            .into_iter()
            .filter(|id| some.contains(&id.as_str()))
            .collect(),
        None => all,
    };
    match bind {
        BindKind::Value if kind == "lamp" => lamp_values(),
        BindKind::Value => only(
            cat.values().iter().map(|v| v.id.clone()).collect(),
            look_values(look).filter(|_| kind == "readout"),
        ),
        BindKind::Toggle => {
            let all = cat.toggles().iter().map(|t| t.id.clone()).collect();
            match look_only_for(look) {
                Some(toggle) => only(all, Some(&[toggle])),
                None => all,
            }
        }
        BindKind::Action => only(
            crate::portal::known_actions()
                .into_iter()
                .map(|a| a.name)
                .collect(),
            look_actions(look).filter(|_| kind == "action"),
        ),
        BindKind::Sequence => sc_core::engine::DEFAULT_SEQUENCES
            .iter()
            .map(|s| s.id.clone())
            .collect(),
        BindKind::File => Vec::new(),
        _ => vec![String::new()],
    }
}

#[test]
fn every_old_kind_look_and_bind_has_a_retire_row_to_a_look_its_widget_offers() {
    let cat = std::sync::Arc::new(crate::widgets::read_all(None, None, None, 0));
    let loaded = crate::widgets::loaded_of(&cat).unwrap();
    sc_core::catalog::reading(&cat, || {
        let offers = |widget: &str, look: &str| loaded.v3.board_choice(widget, look).is_some();
        let (mut missing, mut checked) = (Vec::new(), 0);
        for def in WIDGET_KINDS {
            for &look in def.looks {
                for &bind in def.binds {
                    let invertible = matches!(bind, BindKind::Value | BindKind::Toggle);
                    let shapes = bind_ids(def.kind, look, bind).into_iter().flat_map(|id| {
                        let inverted = invertible.then(|| (id.clone(), true));
                        std::iter::once((id, false)).chain(inverted)
                    });
                    for (id, invert) in shapes {
                        let mut b = json!({ "kind": bind_name(bind) });
                        if !id.is_empty() {
                            b["id"] = json!(id);
                        }
                        if invert {
                            if !INVERTED_RETIRED.contains(&id.as_str()) {
                                continue;
                            }
                            b["invert"] = json!(true);
                        }
                        let old = json!({ "kind": def.kind, "look": look, "bind": b });
                        checked += 1;
                        match migrate::row_of(old.as_object().unwrap()) {
                            Some(r) if offers(&r.widget, &r.to) => {}
                            Some(r) => missing.push(format!(
                                "{} {look} {id}: {} offers no look {}",
                                def.kind, r.widget, r.to
                            )),
                            None => missing.push(format!("{} {look} {id}", def.kind)),
                        }
                    }
                }
            }
        }
        assert!(checked > 750, "{checked} old forms walked");
        assert_eq!(missing, Vec::<String>::new());
    });
}

#[test]
fn an_inverted_bind_but_decoupleds_and_a_players_own_sequence_keep_their_old_look() {
    let lamp = json!({ "kind": "lamp", "look": "square", "bind": { "kind": "toggle", "id": "gear", "invert": true } });
    assert_eq!(migrate::row_of(lamp.as_object().unwrap()), None);
    let coupled = json!({ "kind": "toggle", "look": "switch", "label": "Coupled", "bind": { "kind": "toggle", "id": "decoupled", "invert": true } });
    let row = migrate::row_of(coupled.as_object().unwrap()).unwrap();
    assert_eq!(
        (row.widget.as_str(), row.to.as_str()),
        ("coupled", "light-switch")
    );
    let plain = json!({ "kind": "toggle", "look": "switch", "bind": { "kind": "toggle", "id": "decoupled" } });
    assert_eq!(
        migrate::row_of(plain.as_object().unwrap()).unwrap().widget,
        "decoupled"
    );
    let mine = json!({ "kind": "sequence", "look": "push", "bind": { "kind": "sequence", "id": "weapons" } });
    assert_eq!(migrate::row_of(mine.as_object().unwrap()), None);
}

/// Tiles as a real 0.4.1 board holds them: a Wing transform switch and inverted Coupled
/// switch, beside a spread of the other old kinds.
fn board_as_0_4_1_saved_it() -> Value {
    let t = |id: &str, kind: &str, x: u32, bind: Value, look: &str| json!({ "id": id, "kind": kind, "x": x, "y": 0, "w": 2, "h": 2, "bind": bind, "look": look });
    let value = |id: &str| json!({ "kind": "value", "id": id });
    let toggle = |id: &str| json!({ "kind": "toggle", "id": id });
    let mut coupled = t(
        "coupled",
        "toggle",
        2,
        json!({ "kind": "toggle", "id": "decoupled", "invert": true }),
        "switch",
    );
    coupled["label"] = json!("Coupled");
    json!({ "id": "main", "name": "Ship", "rows": 8, "widgets": [
        t("toggle-1", "toggle", 0, toggle("transform"), "switch"),
        coupled,
        t("lights", "toggle", 4, toggle("lights"), "button"),
        t("gear-lamp", "lamp", 6, toggle("gear"), "round"),
        t("landed", "lamp", 8, value("ship.landed"), "square"),
        t("speed", "readout", 10, value("ship.speed"), "number"),
        t("hydrogen", "readout", 12, value("ship.hydrogen_fuel"), "bar"),
        t("ping", "action", 14, json!({ "kind": "action", "id": "v_invoke_ping" }), "round"),
        t("mobi", "action", 16, json!({ "kind": "action", "id": "mobiglas" }), "square"),
        t("seq", "sequence", 18, json!({ "kind": "sequence", "id": "flight_ready" }), "push"),
        t("mode", "mode", 20, json!({ "kind": "mode" }), "selector"),
    ] })
}

#[test]
fn every_tile_of_a_real_0_4_1_board_opens_as_a_widget() {
    let check = check_tab(
        &board_as_0_4_1_saved_it(),
        &super::tests::game_known(),
        true,
    );
    assert_eq!(check.problems, Vec::<String>::new());
    let tab = to_js_value(&check.tab.unwrap());
    let widgets = tab["widgets"].as_array().unwrap();
    let old: Vec<&Value> = widgets
        .iter()
        .filter(|w| w["kind"] != WIDGET_KIND)
        .collect();
    assert!(old.is_empty(), "{old:#?}");
    let of = |id: &str| widgets.iter().find(|w| w["id"] == id).unwrap();
    assert_eq!(
        (&of("toggle-1")["widget"], &of("toggle-1")["look"]),
        (&json!("transform"), &json!("light-switch"))
    );
    assert_eq!(
        (&of("coupled")["widget"], &of("coupled")["look"]),
        (&json!("coupled"), &json!("light-switch"))
    );
    assert_eq!(of("coupled")["boxes"]["title"]["text"], "Coupled");
    assert!(of("coupled").get("label").is_none());
}

#[test]
fn a_0_4_2_test_boards_label_and_word_move_into_the_text_boxes_the_text_rows_name() {
    let saved = |extra: Value| {
        let mut w = json!({ "id": "atc", "kind": "widget", "widget": "v_atc_request", "x": 0, "y": 0,
            "w": 3, "h": 3, "look": "atc-framed", "label": "Tower", "options": { "word": "CALL" } });
        w.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        json!({ "id": "t", "name": "T", "rows": 4, "widgets": [w] })
    };
    let read = |tab: &Value| {
        let check = check_tab(tab, &super::tests::game_known(), true);
        assert_eq!(check.problems, Vec::<String>::new());
        to_js_value(&check.tab.unwrap())["widgets"][0].clone()
    };
    let w = read(&saved(json!({})));
    assert_eq!(
        w["boxes"],
        json!({ "title": { "text": "Tower" }, "word": { "text": "CALL" } })
    );
    assert!(w.get("label").is_none() && w.get("options").is_none());
    // A box the board already gives a text keeps it; its size and place stay too.
    let w = read(&saved(
        json!({ "boxes": { "title": { "text": "Mine", "size": 14 } } }),
    ));
    assert_eq!(w["boxes"]["title"], json!({ "text": "Mine", "size": 14 }));
    assert_eq!(w["boxes"]["word"], json!({ "text": "CALL" }));
    // A blank label moves nothing, and goes.
    let w = read(&saved(json!({ "label": "  ", "options": {} })));
    assert!(w.get("boxes").is_none() && w.get("label").is_none(), "{w}");
}

#[test]
fn a_text_row_names_label_or_word_and_a_box_id() {
    let file = |text: Value| serde_json::to_vec(&json!({ "format": 1, "text": [text] })).unwrap();
    let bad = file(json!({ "from": "tip", "box": "title" }));
    assert!(
        migrate::parse_rows([("retire-x.json", &bad[..])])
            .unwrap_err()
            .contains("moves label or word")
    );
    let bad = file(json!({ "from": "label", "box": "no box" }));
    assert!(
        migrate::parse_rows([("retire-x.json", &bad[..])])
            .unwrap_err()
            .contains("is not a text box id")
    );
    let good = file(json!({ "from": "label", "box": "title" }));
    assert_eq!(
        migrate::parse_rows([("retire-x.json", &good[..])]),
        Ok(vec![])
    );
    assert_eq!(
        migrate::retire()
            .text
            .iter()
            .map(|r| (r.from.as_str(), r.to_box.as_str()))
            .collect::<Vec<_>>(),
        [("label", "title"), ("word", "word")]
    );
}
