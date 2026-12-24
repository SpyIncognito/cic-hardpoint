//! The TS dashboard.test.ts validation and store cases, against the port.

use serde_json::{Value, json};

use super::*;

/// An older dashboards file with each widget 0.4.2 stores as widget and look (migrate.rs) swapped
/// for an old form no retire row takes, an inverted lamp, in the same place: what the version
/// tests from before 0.4.2 test is the version ladder of boards without them.
pub(super) fn without_the_five(text: &str) -> String {
    let mut v: Value = serde_json::from_str(text).unwrap();
    let tabs = v["dashboards"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|b| {
            b["tabs"]
                .as_array_mut()
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    for tab in tabs {
        for w in tab["widgets"].as_array_mut().into_iter().flatten() {
            if super::migrate::row_of(w.as_object().unwrap()).is_some() {
                let mut plain = json!({ "id": w["id"], "kind": "lamp", "x": w["x"], "y": w["y"],
                    "w": w["w"], "h": w["h"], "bind": { "kind": "toggle", "id": "gear", "invert": true }, "look": "square" });
                if let Some(label) = w.get("label") {
                    plain["label"] = label.clone();
                }
                *w = plain;
            }
        }
    }
    crate::json::to_pretty_text(&v)
}

fn known() -> Known {
    Known {
        actions: Some(
            ["v_lights", "v_power_set_off", "v_eject"]
                .map(String::from)
                .into(),
        ),
        sequences: Some(["landing_prep".to_owned()].into()),
        themes: Some(["rsi", "drake", "theme-1"].map(String::from).into()),
        widget_numbers: None,
        widget_not_values: None,
    }
}

/// An action a newer game offers that this build has not reviewed; it holds only if marked.
const UNREVIEWED: &str = "v_from_a_newer_game";

/// [`known`] with [`UNREVIEWED`] among the game's actions.
fn with_unreviewed() -> Known {
    let mut k = known();
    k.actions.as_mut().unwrap().insert(UNREVIEWED.to_owned());
    k
}

/// [`known`] with every action the game offers, as the service checks a saved tab.
pub(super) fn game_known() -> Known {
    let mut k = known();
    let actions = k.actions.as_mut().unwrap();
    actions.extend(crate::portal::known_actions().into_iter().map(|a| a.name));
    k.themes = Some(built_in_themes().iter().map(|t| t.id.clone()).collect());
    k
}

/// A plain tab "main" for the tab verbs: the shipped layout has more tabs and its own names.
pub(super) fn main_tab() -> Tab {
    let widgets = vec![Widget {
        id: "pwr".into(),
        kind: "lamp",
        widget: None,
        x: 0,
        y: 0,
        w: 2,
        h: 1,
        bind: Bind::Value {
            id: "ship.landed".into(),
            invert: true,
        },
        look: "square".into(),
        label: Some("PWR".into()),
        hide_unsupported: false,
        reads: None,
        options: None,
        boxes: Default::default(),
    }];
    Tab {
        id: "main".into(),
        name: "Main".into(),
        rows: fitted_rows(&widgets),
        widgets,
        ..Tab::default()
    }
}

/// A store whose generic dashboard is [`main_tab`] alone, with no theme.
pub(super) fn one_tab_store(file: Option<std::path::PathBuf>) -> DashboardStore {
    let store = DashboardStore::new(file);
    store
        .replace(Dashboard {
            theme: None,
            cell: None,
            tabs: vec![main_tab()],
        })
        .unwrap();
    store
}

fn lamp(id: &str, x: i64, y: i64, extra: Value) -> Value {
    // Inverted, so no retire row takes it and the old kind's own checks run.
    let mut w = json!({ "id": id, "kind": "lamp", "x": x, "y": y, "w": 2, "h": 1, "bind": { "kind": "value", "id": "ship.landed", "invert": true }, "look": "square" });
    w.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    w
}

fn tab(widgets: Vec<Value>, extra: Value) -> Value {
    let mut t = json!({ "id": "test", "name": "Test", "rows": 14, "widgets": widgets });
    t.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    t
}

/// A tab as the service keeps it: its rows follow its widgets.
fn fitted(t: &Value) -> Value {
    let mut t = t.clone();
    let reach = t["widgets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["y"].as_u64().unwrap() + w["h"].as_u64().unwrap())
        .max()
        .unwrap_or(0);
    t["rows"] = json!(reach.clamp(MIN_ROWS.into(), MAX_ROWS.into()));
    t
}

fn strict(t: &Value) -> String {
    check_tab(t, &known(), true).problems.join(",")
}

#[test]
fn accepts_the_starter_tab_and_every_kind_with_a_good_bind() {
    let starter = check_tab(
        &crate::json::to_js_value(&starter_tab()),
        &game_known(),
        true,
    );
    assert_eq!(starter.problems, Vec::<String>::new());
    let all = vec![
        json!({ "id": "a", "kind": "action", "x": 0, "y": 0, "w": 2, "h": 2, "bind": { "kind": "action", "id": "v_lights" }, "look": "round" }),
        json!({ "id": "b", "kind": "sequence", "x": 2, "y": 0, "w": 2, "h": 2, "bind": { "kind": "sequence", "id": "landing_prep" }, "look": "square" }),
        json!({ "id": "c", "kind": "readout", "x": 4, "y": 0, "w": 3, "h": 2, "bind": { "kind": "value", "id": "actor.oxygen" }, "look": "bar", "label": "O2 & air" }),
        json!({ "id": "d", "kind": "lamp", "x": 7, "y": 0, "w": 1, "h": 1, "bind": { "kind": "value", "id": "power.engines" }, "look": "round" }),
    ];
    assert_eq!(strict(&tab(all, json!({}))), "");
}

#[test]
fn refuses_binds_not_on_the_known_lists_and_keybinds() {
    let bad = |bind: Value, kind: &str, look: &str| {
        strict(&tab(
            vec![
                json!({ "id": "x", "kind": kind, "x": 0, "y": 0, "w": 2, "h": 2, "bind": bind, "look": look }),
            ],
            json!({}),
        ))
    };
    assert!(
        bad(
            json!({ "kind": "value", "id": "ship.warp_core" }),
            "lamp",
            "square"
        )
        .contains("unknown value \"ship.warp_core\"")
    );
    assert!(
        bad(
            json!({ "kind": "value", "id": "ship.speed" }),
            "lamp",
            "square"
        )
        .contains("a lamp shows a caution or an on/off value")
    );
    assert!(
        bad(json!({ "kind": "toggle", "id": "cloak" }), "lamp", "square")
            .contains("unknown toggle")
    );
    // An action the game does not list is kept and sent as written (spec decision C); only
    // the form of the id is checked.
    assert!(
        !bad(
            json!({ "kind": "action", "id": "v_self_destruct_now" }),
            "action",
            "square"
        )
        .contains("unknown game action")
    );
    assert!(
        bad(
            json!({ "kind": "action", "id": "not an id" }),
            "action",
            "square"
        )
        .contains("unknown game action")
    );
    assert!(
        bad(
            json!({ "kind": "action", "id": "javascript:alert(1)" }),
            "action",
            "square"
        )
        .contains("unknown game action")
    );
    assert!(
        bad(
            json!({ "kind": "sequence", "id": "nope" }),
            "sequence",
            "square"
        )
        .contains("unknown sequence")
    );
    assert!(
        bad(
            json!({ "kind": "keybind", "fn": "pips-engine-up" }),
            "action",
            "square"
        )
        .contains("cannot bind to \"keybind\"")
    );
    assert!(
        bad(
            json!({ "kind": "action", "id": "v_lights" }),
            "readout",
            "number"
        )
        .contains("a readout cannot bind to \"action\"")
    );
    assert!(
        bad(
            json!({ "kind": "value", "id": "ship.landed", "invert": true, "url": "http://x" }),
            "lamp",
            "square"
        )
        .contains("bind field \"url\" is not allowed")
    );
}

#[test]
fn keeps_widgets_inside_the_grid_and_apart() {
    let one = |w: Value| strict(&tab(vec![w], json!({})));
    assert!(one(lamp("a", 23, 0, json!({}))).contains("does not fit the 24 x 48 grid"));
    assert!(one(lamp("a", 0, 48, json!({}))).contains("does not fit"));
    assert_eq!(one(lamp("a", 0, 47, json!({}))), "");
    assert!(one(lamp("a", -1, 0, json!({}))).contains("does not fit"));
    assert!(one(lamp("a", 0, 0, json!({ "w": 1.5 }))).contains("does not fit"));
    assert!(
        strict(&tab(
            vec![lamp("a", 0, 0, json!({})), lamp("b", 1, 0, json!({}))],
            json!({})
        ))
        .contains("overlaps")
    );
    assert!(
        strict(&tab(
            vec![lamp("a", 0, 0, json!({})), lamp("a", 4, 0, json!({}))],
            json!({})
        ))
        .contains("used twice")
    );
    // Rows follow the widgets; a saved value, 0.2's Min rows, is not read.
    assert_eq!(strict(&tab(vec![], json!({ "rows": 100 }))), "");
    let t = check_tab(
        &tab(vec![lamp("a", 0, 9, json!({}))], json!({ "rows": 40 })),
        &known(),
        true,
    );
    assert_eq!(t.tab.unwrap().rows, 10);
}

#[test]
fn caps_widgets_per_tab_and_tabs_per_file() {
    let many: Vec<Value> = (0..MAX_WIDGETS as i64 + 5)
        .map(|i| lamp(&format!("w{i}"), (i % 12) * 2, i / 12, json!({})))
        .collect();
    assert!(strict(&tab(many.clone(), json!({ "rows": 48 }))).contains("at most 200 widgets"));
    let lenient = check_tab(&tab(many, json!({ "rows": 48 })), &known(), false);
    assert_eq!(lenient.tab.unwrap().widgets.len(), MAX_WIDGETS);
    assert!(
        lenient
            .skipped
            .join(",")
            .contains("5 widgets over the cap of 200 left out")
    );

    let tabs: Vec<Value> = (0..MAX_TABS + 3).map(|i| json!({ "id": format!("t{i}"), "name": format!("T {i}"), "rows": 14, "widgets": [] })).collect();
    let (dashboard, summary) =
        read_dashboard(Some(&json!({ "schemaVersion": 1, "tabs": tabs })), &known());
    assert_eq!(dashboard.unwrap().tabs.len(), MAX_TABS);
    assert!(
        summary
            .skipped
            .contains(&"3 tabs over the cap of 20 left out".to_owned())
    );
}

#[test]
fn takes_plain_text_only_and_nothing_beyond_the_known_fields() {
    let one = |w: Value, extra: Value| strict(&tab(vec![w], extra));
    assert!(
        one(
            lamp(
                "a",
                0,
                0,
                json!({ "label": "<img src=x onerror=alert(1)>" })
            ),
            json!({})
        )
        .contains("plain text")
    );
    assert!(
        one(
            lamp("a", 0, 0, json!({ "label": "x".repeat(41) })),
            json!({})
        )
        .contains("at most 40")
    );
    assert!(strict(&tab(vec![], json!({ "name": "<b>Main</b>" }))).contains("plain text"));
    assert!(
        one(lamp("a", 0, 0, json!({ "style": "color:red" })), json!({}))
            .contains("field \"style\" is not allowed")
    );
    assert!(
        strict(&tab(vec![], json!({ "svg": "<svg/>" }))).contains("field \"svg\" is not allowed")
    );
    assert!(
        one(
            lamp("a", 0, 0, json!({ "look": "url(http://x)" })),
            json!({})
        )
        .contains("is not one of square, round")
    );

    let lenient = check_tab(
        &tab(
            vec![lamp("a", 0, 0, json!({ "style": "color:red" }))],
            json!({ "css": "x" }),
        ),
        &known(),
        false,
    );
    let text = crate::json::to_text(&lenient.tab.unwrap());
    assert!(!text.contains("style") && !text.contains("css"));
    assert_eq!(
        lenient.skipped,
        [
            "Tab \"Test\": ignored field \"css\"",
            "Tab \"Test\", widget 1 (\"a\"): ignored \"style\""
        ]
    );
}

#[test]
fn imports_a_newer_or_odd_file_leniently() {
    let file = json!({
        "schemaVersion": 6,
        "theme": "neon",
        "tabs": [
            tab(vec![
                lamp("ok", 0, 0, json!({})),
                json!({ "id": "faces", "kind": "shieldFaces", "x": 0, "y": 2, "w": 6, "h": 6, "bind": { "kind": "value", "id": "ship.shields" }, "look": "outline" }),
                lamp("evil", 4, 0, json!({ "label": "<script>alert(1)</script>" })),
                json!({ "id": "off", "kind": "action", "x": 6, "y": 0, "w": 2, "h": 2, "bind": { "kind": "action", "id": "v_power_set_off" }, "look": "square" }),
                json!({ "id": "eject", "kind": "action", "x": 8, "y": 0, "w": 2, "h": 2, "bind": { "kind": "action", "id": "v_eject" }, "look": "round" }),
                json!({ "id": "new", "kind": "action", "x": 10, "y": 0, "w": 2, "h": 2, "bind": { "kind": "action", "id": UNREVIEWED }, "look": "square" }),
                json!({ "id": "lights", "kind": "action", "x": 12, "y": 0, "w": 2, "h": 2, "bind": { "kind": "action", "id": "v_lights" }, "look": "square" }),
            ], json!({})),
            { "id": "broken", "name": "", "widgets": [] },
        ],
    });
    let (dashboard, summary) = read_dashboard(Some(&file), &with_unreviewed());
    assert_eq!(
        crate::json::to_js_value(&summary),
        json!({
            "ok": true, "tabs": 1, "widgets": 5,
            "skipped": [
                "Dashboard theme left out, unknown theme \"neon\"",
                "Tab \"Test\", widget 2 (\"faces\"): skipped, unknown widget kind \"shieldFaces\"",
                "Tab \"Test\", widget 3 (\"evil\"): skipped, its label must be plain text (no < or >)",
                "Tab \"broken\": the name must be 1 to 40 characters; tab skipped",
            ],
            "unknownKinds": ["shieldFaces"], "holdButtons": 2,
            "bezelButtons": 0, "holdBezelButtons": 0, "newerVersion": 6,
        })
    );
    let dashboard = dashboard.unwrap();
    let ids: Vec<&str> = dashboard.tabs[0]
        .widgets
        .iter()
        .map(|w| w.id.as_str())
        .collect();
    assert_eq!(ids, ["ok", "off", "eject", "new", "lights"]);
    let text = crate::json::to_text(&dashboard);
    assert!(!text.contains("script") && !text.contains("neon") && !text.contains("shieldFaces"));
}

#[test]
fn refuses_what_is_not_a_dashboard_file() {
    let read = |v: Value| read_dashboard(Some(&v), &known()).1;
    assert!(
        read(json!("hello"))
            .problem
            .unwrap()
            .contains("not a dashboard file")
    );
    assert!(!read(json!({ "tabs": [] })).ok);
    assert!(
        read(json!({ "schemaVersion": 1, "tabs": [{ "id": "x" }] }))
            .problem
            .unwrap()
            .contains("No tab")
    );
    assert!(
        read_dashboard(None, &known())
            .1
            .problem
            .unwrap()
            .contains("not a dashboard file")
    );
}

#[test]
fn persists_every_change_and_reads_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("dashboards.json");
    let a = one_tab_store(Some(file.clone()));
    assert_eq!(
        a.get()
            .tabs
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        ["main"]
    );
    let added = a.add_tab(Some(&json!("Combat"))).unwrap().tab.unwrap();
    let mut saved = crate::json::to_js_value(&added);
    saved["widgets"] = json!([lamp("l1", 0, 0, json!({}))]);
    assert_eq!(a.save_tab(&saved, &known()).unwrap(), Vec::<String>::new());
    let copy = a.duplicate_tab("main").unwrap().tab.unwrap();
    assert_eq!(
        (copy.id.as_str(), copy.name.as_str()),
        ("main-copy", "Main copy")
    );
    assert!(
        a.move_tab(&added.id, Some(&json!(0)))
            .unwrap()
            .problems
            .is_empty()
    );
    assert!(!dir.path().join("dashboards.json.tmp").exists());

    let b = DashboardStore::new(Some(file.clone()));
    assert_eq!(b.get(), a.get());
    assert_eq!(
        b.get()
            .tabs
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["Combat", "Main", "Main copy"]
    );
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(written["schemaVersion"], 2);
    assert_eq!(written["dashboards"][0]["id"], "generic");
}

#[test]
fn refuses_a_bad_save_keeps_one_tab_and_resets_the_starter() {
    let s = one_tab_store(None);
    let main = crate::json::to_js_value(&s.tab("main").unwrap());
    let mut bad = main.clone();
    bad["widgets"] = json!([lamp("a", 30, 0, json!({}))]);
    assert!(!s.save_tab(&bad, &known()).unwrap().is_empty());
    assert_eq!(
        s.remove_tab("main").unwrap().problems,
        ["The last tab cannot be removed"]
    );
    let mut mine = main;
    mine["name"] = json!("Mine");
    mine["widgets"] = json!([]);
    assert!(s.save_tab(&mine, &known()).unwrap().is_empty());
    s.reset_starter().unwrap();
    assert_eq!(s.tab("main").unwrap(), starter_tab());
    s.add_tab(None).unwrap();
    assert!(s.remove_tab("main").unwrap().problems.is_empty());
    s.reset_starter().unwrap();
    assert_eq!(s.get().tabs[0].id, "main");
}

#[test]
fn stops_at_the_tab_cap() {
    let s = one_tab_store(None);
    for _ in 1..MAX_TABS {
        assert!(s.add_tab(None).unwrap().problems.is_empty());
    }
    assert_eq!(s.add_tab(None).unwrap().problems, ["At most 20 tabs"]);
    assert_eq!(
        s.duplicate_tab("main").unwrap().problems,
        ["At most 20 tabs"]
    );
}

#[test]
fn the_kind_table_is_what_the_page_gets() {
    let kinds = crate::json::to_js_value(&KindTable);
    assert_eq!(
        kinds["lamp"],
        json!({ "name": "Lamp", "looks": ["square", "round"], "binds": ["value", "toggle"], "size": { "w": 2, "h": 1 }, "min": { "w": 1, "h": 1 } })
    );
    assert_eq!(
        kinds["shields"],
        json!({ "name": "Shield faces", "looks": ["outline", "combat", "ring", "facebars"], "binds": ["shields"], "size": { "w": 6, "h": 6 }, "min": { "w": 6, "h": 6 } })
    );
    assert_eq!(kinds["power"]["looks"], json!(["columns", "pip-stack"]));
    assert_eq!(
        kinds["toggle"]["looks"],
        json!(["button", "switch", "lever", "gear-tile", "doors"])
    );
    assert_eq!(
        kinds["sequence"]["looks"],
        json!(["push", "square", "round"])
    );
    let names: Vec<&String> = kinds.as_object().unwrap().keys().collect();
    assert_eq!(
        names,
        [
            "lamp", "readout", "toggle", "action", "sequence", "mode", "status", "shields",
            "power", "weapons", "fuel", "config", "quantum", "contract", "ports"
        ]
    );
    assert_eq!(
        kinds["readout"]["looks"],
        json!([
            "number",
            "bar",
            "arc",
            "dial",
            "compass",
            "column",
            "trace",
            "sweep",
            "tape",
            "state-tile",
            "boost-meter",
            "silhouette",
            "zone-chips"
        ])
    );
    assert_eq!(
        kinds["quantum"],
        json!({ "name": "Quantum", "looks": ["card"], "binds": ["quantum"], "size": { "w": 5, "h": 2 }, "min": { "w": 4, "h": 2 } })
    );
    assert_eq!(
        kinds["contract"],
        json!({ "name": "Contract", "looks": ["card"], "binds": ["contract"], "size": { "w": 5, "h": 3 }, "min": { "w": 4, "h": 3 } })
    );
}

#[test]
fn the_gauge_looks_and_their_values_are_what_the_page_gets() {
    let looks = crate::json::to_js_value(&LookValues);
    assert_eq!(
        looks,
        json!({
            "arc": { "size": { "w": 3, "h": 3 }, "values": ["actor.health", "actor.oxygen", "actor.hunger", "actor.thirst", "ship.hull", "ship.shields"] },
            "dial": { "size": { "w": 3, "h": 3 }, "values": ["ship.g_force", "actor.pressure", "actor.external_temperature"] },
            "compass": { "size": { "w": 4, "h": 4 }, "values": ["ship.heading"] },
            "column": { "size": { "w": 2, "h": 4 }, "values": ["actor.body_temperature"] },
            "trace": { "size": { "w": 4, "h": 3 }, "values": ["actor.heart_rate"] },
            "sweep": { "size": { "w": 4, "h": 3 }, "values": ["actor.heart_rate"] },
            "tape": { "size": { "w": 8, "h": 2 }, "values": ["ship.heading"] },
            "state-tile": { "size": { "w": 3, "h": 2 }, "values": ["actor.breathable", "actor.gravity"] },
            "boost-meter": { "size": { "w": 6, "h": 3 }, "values": ["ship.boost_reserves"] },
            "silhouette": { "size": { "w": 6, "h": 8 }, "values": ["actor.health"] },
            "zone-chips": { "size": { "w": 6, "h": 2 }, "values": ["location.armistice"] },
        })
    );
    // Every gauge value is one the core shows.
    for (_, _, values) in LOOK_VALUES {
        for id in *values {
            assert!(sc_core::catalog::current().value_def(id).is_some(), "{id}");
        }
    }
}

// ---------------------------------------------------------------- 0.2 board: gauges and cards

fn readout(id: &str, value: &str, look: &str, w: i64, h: i64) -> Value {
    json!({ "id": id, "kind": "readout", "x": 0, "y": 0, "w": w, "h": h, "bind": { "kind": "value", "id": value }, "look": look })
}

#[test]
fn takes_the_gauge_looks_for_the_values_they_fit() {
    let board = vec![
        json!({ "id": "hdg", "kind": "readout", "x": 0, "y": 0, "w": 4, "h": 4, "bind": { "kind": "value", "id": "ship.heading" }, "look": "compass" }),
        json!({ "id": "hp", "kind": "readout", "x": 4, "y": 0, "w": 3, "h": 3, "bind": { "kind": "value", "id": "actor.health" }, "look": "arc", "label": "Health" }),
        json!({ "id": "o2", "kind": "readout", "x": 7, "y": 0, "w": 3, "h": 3, "bind": { "kind": "value", "id": "actor.oxygen" }, "look": "arc" }),
        json!({ "id": "g", "kind": "readout", "x": 10, "y": 0, "w": 3, "h": 3, "bind": { "kind": "value", "id": "ship.g_force" }, "look": "dial" }),
        json!({ "id": "p", "kind": "readout", "x": 13, "y": 0, "w": 3, "h": 3, "bind": { "kind": "value", "id": "actor.pressure" }, "look": "dial" }),
        json!({ "id": "qt", "kind": "quantum", "x": 0, "y": 4, "w": 6, "h": 3, "bind": { "kind": "quantum" }, "look": "card" }),
        json!({ "id": "ct", "kind": "contract", "x": 6, "y": 4, "w": 6, "h": 4, "bind": { "kind": "contract" }, "look": "card", "label": "Job" }),
    ];
    let t = tab(board, json!({}));
    assert_eq!(strict(&t), "");
    let saved = crate::json::to_js_value(&check_tab(&t, &known(), true).tab.unwrap());
    // The contract card opens as the contract panel's card look, its label kept.
    let mut want = fitted(&t);
    // The compass, the arcs and the dials are their widgets' looks now (retire-coverage.json),
    // the arc's label kept as its title box's text (retire-text.json).
    want["widgets"][1] = json!({ "id": "hp", "kind": "widget", "widget": "actor.health", "x": 4, "y": 0, "w": 3, "h": 3, "look": "gauge-arc", "boxes": { "title": { "text": "Health" } } });
    want["widgets"][2] = json!({ "id": "o2", "kind": "widget", "widget": "actor.oxygen", "x": 7, "y": 0, "w": 3, "h": 3, "look": "gauge-arc" });
    want["widgets"][0] = json!({ "id": "hdg", "kind": "widget", "widget": "ship.heading", "x": 0, "y": 0, "w": 4, "h": 4, "look": "compass" });
    want["widgets"][3] = json!({ "id": "g", "kind": "widget", "widget": "ship.g_force", "x": 10, "y": 0, "w": 3, "h": 3, "look": "dial" });
    want["widgets"][4] = json!({ "id": "p", "kind": "widget", "widget": "actor.pressure", "x": 13, "y": 0, "w": 3, "h": 3, "look": "dial" });
    want["widgets"][6] = json!({ "id": "ct", "kind": "widget", "widget": "panel.contract", "x": 6, "y": 4, "w": 6, "h": 4, "look": "card", "boxes": { "title": { "text": "Job" } } });
    // The quantum card is now the Quantum travel panel's card look (retire-p2.json).
    want["widgets"][5] = json!({ "id": "qt", "kind": "widget", "widget": "panel.quantum", "x": 0, "y": 4, "w": 6, "h": 3, "look": "card" });
    assert_eq!(saved, want);
}

#[test]
fn a_saved_status_strip_or_contract_card_opens_as_its_panel_look() {
    let board = vec![
        json!({ "id": "st", "kind": "status", "x": 0, "y": 0, "w": 24, "h": 1, "bind": { "kind": "status" }, "look": "strip" }),
        json!({ "id": "ct", "kind": "contract", "x": 0, "y": 1, "w": 6, "h": 4, "bind": { "kind": "contract" }, "look": "card" }),
    ];
    let t = tab(board, json!({}));
    let saved = crate::json::to_js_value(&check_tab(&t, &known(), true).tab.unwrap());
    assert_eq!(
        saved["widgets"],
        json!([
            { "id": "st", "kind": "widget", "widget": "panel.status", "x": 0, "y": 0, "w": 24, "h": 1, "look": "strip" },
            { "id": "ct", "kind": "widget", "widget": "panel.contract", "x": 0, "y": 1, "w": 6, "h": 4, "look": "card" },
        ])
    );
}

#[test]
fn refuses_a_gauge_look_on_a_value_it_does_not_fit() {
    let one = |w: Value| strict(&tab(vec![w], json!({})));
    assert!(
        one(readout("x", "ship.speed", "compass", 4, 4))
            .contains("the compass look is for ship.heading only")
    );
    assert!(one(readout("x", "ship.heading", "arc", 3, 3)).contains("the arc look is for actor.health, actor.oxygen, actor.hunger, actor.thirst, ship.hull, ship.shields only"));
    assert!(one(readout("x", "actor.health", "dial", 3, 3)).contains(
        "the dial look is for ship.g_force, actor.pressure, actor.external_temperature only"
    ));
    assert!(one(readout("x", "ship.g_force_max", "dial", 3, 3)).contains("the dial look is for"));
    // The gauge looks are readout looks only, and the cards bind to their own part alone.
    assert!(one(json!({ "id": "x", "kind": "lamp", "x": 0, "y": 0, "w": 3, "h": 3, "bind": { "kind": "value", "id": "ship.landed" }, "look": "arc" })).contains("is not one of square, round"));
    assert!(one(json!({ "id": "x", "kind": "quantum", "x": 0, "y": 0, "w": 6, "h": 3, "bind": { "kind": "value", "id": "quantum.state" }, "look": "card" })).contains("a quantum cannot bind to \"value\""));
    // The contract card is the contract panel's card look now (retire-panels.json), whatever it bound.
    assert_eq!(
        one(
            json!({ "id": "x", "kind": "contract", "x": 0, "y": 0, "w": 6, "h": 4, "bind": { "kind": "quantum" }, "look": "card" })
        ),
        ""
    );
    // Under its old minimum the quantum card opens as the panel's card: its size is the page's.
    assert_eq!(
        one(
            json!({ "id": "x", "kind": "quantum", "x": 0, "y": 0, "w": 3, "h": 2, "bind": { "kind": "quantum" }, "look": "card" })
        ),
        ""
    );
    assert!(one(json!({ "id": "x", "kind": "contract", "x": 0, "y": 0, "w": 6, "h": 4, "bind": { "kind": "contract" }, "look": "list" })).contains("is not one of card"));
    // The looks every value had before stay open to every value.
    assert_eq!(one(readout("x", "ship.heading", "number", 3, 2)), "");
    assert_eq!(one(readout("x", "actor.health", "bar", 3, 2)), "");
}

#[test]
fn a_saved_dashboard_from_before_the_gauges_loads_as_widgets_and_looks() {
    let saved = json!({ "schemaVersion": 1, "theme": "drake", "cell": 64, "tabs": [crate::json::to_js_value(&starter_tab()), tab(vec![
        readout("hdg", "ship.heading", "number", 3, 2),
        json!({ "id": "hp", "kind": "readout", "x": 3, "y": 0, "w": 3, "h": 2, "bind": { "kind": "value", "id": "actor.health" }, "look": "bar" }),
        json!({ "id": "fu", "kind": "fuel", "x": 4, "y": 2, "w": 2, "h": 3, "bind": { "kind": "fuel" }, "look": "bars" }),
    ], json!({ "rows": 5 }))] });
    let (dashboard, summary) = read_dashboard(Some(&saved), &game_known());
    assert!(summary.skipped.is_empty(), "{:?}", summary.skipped);
    // The starter holds widgets stored as widget and look, so the export is 0.4.2's version.
    let mut want = saved.clone();
    want["schemaVersion"] = json!(WIDGET_SCHEMA_VERSION);
    // The heading and health readouts are their widgets' looks (retire-coverage.json).
    want["tabs"][1]["widgets"][0] = json!({ "id": "hdg", "kind": "widget", "widget": "ship.heading", "x": 0, "y": 0, "w": 3, "h": 2, "look": "readout" });
    want["tabs"][1]["widgets"][1] = json!({ "id": "hp", "kind": "widget", "widget": "actor.health", "x": 3, "y": 0, "w": 3, "h": 2, "look": "bar" });
    // The fuel bars are now the Fuel panel's bars look (retire-p2.json).
    want["tabs"][1]["widgets"][2] = json!({ "id": "fu", "kind": "widget", "widget": "panel.fuel", "x": 4, "y": 2, "w": 2, "h": 3, "look": "bars" });
    assert_eq!(crate::json::to_js_value(&dashboard.unwrap()), want);
}

#[test]
fn a_file_with_a_misplaced_gauge_loads_the_rest() {
    let file = json!({ "schemaVersion": 1, "tabs": [tab(vec![
        readout("ok", "ship.heading", "compass", 4, 4),
        json!({ "id": "bad", "kind": "readout", "x": 4, "y": 0, "w": 3, "h": 3, "bind": { "kind": "value", "id": "ship.speed" }, "look": "dial" }),
    ], json!({}))] });
    let (dashboard, summary) = read_dashboard(Some(&file), &known());
    let ids: Vec<String> = dashboard.unwrap().tabs[0]
        .widgets
        .iter()
        .map(|w| w.id.clone())
        .collect();
    assert_eq!(ids, ["ok"]);
    assert_eq!(summary.skipped.len(), 1);
    assert!(summary.skipped[0].contains(
        "the dial look is for ship.g_force, actor.pressure, actor.external_temperature only"
    ));
}

// ---------------------------------------------------------------- D2 kinds and looks

#[test]
fn accepts_the_d2_kinds_and_looks_with_their_own_binds() {
    let d2 = vec![
        json!({ "id": "sh", "kind": "shields", "x": 0, "y": 0, "w": 6, "h": 6, "bind": { "kind": "shields" }, "look": "outline" }),
        json!({ "id": "pw", "kind": "power", "x": 6, "y": 0, "w": 6, "h": 4, "bind": { "kind": "power" }, "look": "columns" }),
        json!({ "id": "wp", "kind": "weapons", "x": 12, "y": 0, "w": 6, "h": 4, "bind": { "kind": "weapons" }, "look": "list" }),
        json!({ "id": "fu", "kind": "fuel", "x": 18, "y": 0, "w": 2, "h": 3, "bind": { "kind": "fuel" }, "look": "bars" }),
        json!({ "id": "cf", "kind": "config", "x": 20, "y": 0, "w": 4, "h": 4, "bind": { "kind": "config" }, "look": "list" }),
        json!({ "id": "gear", "kind": "toggle", "x": 6, "y": 4, "w": 2, "h": 4, "bind": { "kind": "toggle", "id": "gear" }, "look": "lever" }),
        json!({ "id": "sw", "kind": "toggle", "x": 8, "y": 4, "w": 2, "h": 2, "bind": { "kind": "toggle", "id": "lights", "invert": true }, "look": "switch" }),
        json!({ "id": "pb", "kind": "sequence", "x": 10, "y": 4, "w": 2, "h": 2, "bind": { "kind": "sequence", "id": "landing_prep" }, "look": "push" }),
        json!({ "id": "rb", "kind": "action", "x": 12, "y": 4, "w": 2, "h": 2, "bind": { "kind": "action", "id": "v_lights" }, "look": "round" }),
    ];
    let t = tab(d2, json!({}));
    assert_eq!(strict(&t), "");
    let saved = crate::json::to_js_value(&check_tab(&t, &known(), true).tab.unwrap());
    // The gear lever is now the Landing gear widget's lever look (migrate.rs).
    let mut want = fitted(&t);
    want["widgets"][5] = json!({ "id": "gear", "kind": "widget", "widget": "gear", "x": 6, "y": 4, "w": 2, "h": 4, "look": "lever" });
    // Landing prep's push is its sequence widget's push (retire-sequences.json).
    want["widgets"][7] = json!({ "id": "pb", "kind": "widget", "widget": "seq.landing_prep", "x": 10, "y": 4, "w": 2, "h": 2, "look": "push" });
    // The power columns and configuration list are their panels' looks, and the Lights action
    // is the Lights switch's action button (retire-p1.json).
    want["widgets"][1] = json!({ "id": "pw", "kind": "widget", "widget": "panel.power", "x": 6, "y": 0, "w": 6, "h": 4, "look": "columns" });
    want["widgets"][4] = json!({ "id": "cf", "kind": "widget", "widget": "panel.configuration", "x": 20, "y": 0, "w": 4, "h": 4, "look": "list" });
    // The shield faces are the Shields panel's plan look (retire-shields.json).
    want["widgets"][0] = json!({ "id": "sh", "kind": "widget", "widget": "panel.shields", "x": 0, "y": 0, "w": 6, "h": 6, "look": "plan" });
    // The weapons panel retires into the Weapons list, and the fuel bars are the Fuel panel's (retire-p2.json).
    want["widgets"][2] = json!({ "id": "wp", "kind": "widget", "widget": "list.weapons", "x": 12, "y": 0, "w": 6, "h": 4, "look": "rows" });
    want["widgets"][3] = json!({ "id": "fu", "kind": "widget", "widget": "panel.fuel", "x": 18, "y": 0, "w": 2, "h": 3, "look": "bars" });
    want["widgets"][8] = json!({ "id": "rb", "kind": "widget", "widget": "lights", "x": 12, "y": 4, "w": 2, "h": 2, "look": "action-button", "boxes": { "title": { "text": "Lights" } } });
    assert_eq!(saved, want);
}

#[test]
fn keeps_the_d2_kinds_to_their_minimum_sizes_binds_and_looks() {
    let one = |w: Value| {
        let mut base = json!({ "id": "x", "x": 0, "y": 0 });
        base.as_object_mut()
            .unwrap()
            .extend(w.as_object().unwrap().clone());
        strict(&tab(vec![base], json!({})))
    };
    let cases = [
        (
            json!({ "kind": "weapons", "w": 6, "h": 4, "bind": { "kind": "value", "id": "weapons.preset" }, "look": "list" }),
            "cannot bind to \"value\"",
        ),
        (
            json!({ "kind": "fuel", "w": 2, "h": 3, "bind": { "kind": "fuel" }, "look": "outline" }),
            "is not one of bars",
        ),
        (
            json!({ "kind": "toggle", "w": 2, "h": 4, "bind": { "kind": "toggle", "id": "vtol" }, "look": "lever" }),
            "the lever look is for the gear toggle only",
        ),
        (
            json!({ "kind": "action", "w": 2, "h": 2, "bind": { "kind": "action", "id": "v_eject" }, "look": "push" }),
            "is not one of square, round",
        ),
        (
            json!({ "kind": "toggle", "w": 2, "h": 2, "bind": { "kind": "toggle", "id": "gear" }, "look": "constructor" }),
            "is not one of button, switch, lever",
        ),
        (
            json!({ "kind": "lamp", "w": 2, "h": 1, "bind": { "kind": "toggle", "id": "gear", "invert": true, "url": "x" }, "look": "square" }),
            "bind field \"url\" is not allowed",
        ),
    ];
    for (w, want) in cases {
        let got = one(w);
        assert!(got.contains(want), "{got} lacks {want}");
    }
    // A converted kind opens as its panel widget's look, under its old minimum too: the look's
    // own size rules are the page's, and its bind is the widget's data, so nothing is refused.
    for (w, widget, look) in [
        (
            json!({ "kind": "power", "w": 6, "h": 3, "bind": { "kind": "power" }, "look": "columns" }),
            "panel.power",
            "columns",
        ),
        (
            json!({ "kind": "config", "w": 4, "h": 4, "bind": { "kind": "config", "url": "x" }, "look": "list" }),
            "panel.configuration",
            "list",
        ),
        (
            json!({ "kind": "weapons", "w": 5, "h": 4, "bind": { "kind": "weapons" }, "look": "list" }),
            "list.weapons",
            "rows",
        ),
        (
            json!({ "kind": "shields", "w": 5, "h": 6, "bind": { "kind": "shields" }, "look": "outline" }),
            "panel.shields",
            "plan",
        ),
        // A shields entry saved with another fixed bind still opens as the panel: the panel reads
        // its own data, never the bind.
        (
            json!({ "kind": "shields", "w": 6, "h": 6, "bind": { "kind": "power" }, "look": "outline" }),
            "panel.shields",
            "plan",
        ),
        (
            json!({ "kind": "fuel", "w": 1, "h": 3, "bind": { "kind": "fuel" }, "look": "bars" }),
            "panel.fuel",
            "bars",
        ),
    ] {
        let mut base = json!({ "id": "x", "x": 0, "y": 0 });
        base.as_object_mut()
            .unwrap()
            .extend(w.as_object().unwrap().clone());
        let t = tab(vec![base], json!({}));
        assert_eq!(strict(&t), "", "{widget}");
        let saved = crate::json::to_js_value(&check_tab(&t, &known(), true).tab.unwrap());
        assert_eq!(saved["widgets"][0]["widget"], widget);
        assert_eq!(saved["widgets"][0]["look"], look);
        assert_eq!(
            saved["widgets"][0].get("bind"),
            None,
            "{widget}: its old bind is not kept"
        );
    }

    let file = json!({ "schemaVersion": 1, "tabs": [tab(vec![
        json!({ "id": "ok", "kind": "toggle", "x": 0, "y": 0, "w": 2, "h": 4, "bind": { "kind": "toggle", "id": "gear" }, "look": "lever" }),
        json!({ "id": "bad", "kind": "toggle", "x": 2, "y": 0, "w": 2, "h": 4, "bind": { "kind": "toggle", "id": "vtol" }, "look": "lever" }),
    ], json!({}))] });
    let (dashboard, summary) = read_dashboard(Some(&file), &known());
    let ids: Vec<String> = dashboard.unwrap().tabs[0]
        .widgets
        .iter()
        .map(|w| w.id.clone())
        .collect();
    assert_eq!(ids, ["ok"]);
    assert_eq!(
        summary.skipped,
        ["Tab \"Test\", widget 2 (\"bad\"): skipped, the lever look is for the gear toggle only"]
    );
}

// ---------------------------------------------------------------- D3 placement and bezel

const PAD: &str = "Winwing MIP left (Vendor: 4098 Product: be62)";

fn btn(button: Value, bind: Value, extra: Value) -> Value {
    let mut b = json!({ "button": button, "bind": bind });
    b.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    b
}

fn bezel_problems(bezel: &Value) -> String {
    check_bezel(Some(bezel), &known(), true).problems.join(",")
}

#[test]
fn keeps_a_placement_by_display_name_only_as_plain_text_within_the_cap() {
    let p = |v: Value| check_placement(Some(&v));
    let good = p(json!({ "displayLabel": " DELL U2720Q ", "fullscreen": true }));
    assert_eq!(
        good.placement,
        Some(Placement {
            display_label: "DELL U2720Q".into(),
            fullscreen: true
        })
    );
    let problems = |v: Value| p(v).problems.join(",");
    let long = "x".repeat(101);
    assert_eq!(
        problems(json!({ "displayLabel": "", "fullscreen": true })),
        "the display name must be 1 to 100 characters"
    );
    assert_eq!(
        problems(json!({ "displayLabel": long, "fullscreen": true })),
        "the display name must be 1 to 100 characters"
    );
    assert_eq!(
        problems(json!({ "displayLabel": "<img src=x>", "fullscreen": true })),
        "the display name must be plain text (no < or >)"
    );
    assert_eq!(
        problems(json!({ "displayLabel": "A\u{7}B", "fullscreen": true })),
        "the display name must be plain text (no < or >)"
    );
    assert_eq!(
        problems(json!({ "displayLabel": "MIP", "fullscreen": "yes" })),
        "full screen must be true or false"
    );
    assert_eq!(
        problems(json!("MIP")),
        "the placement is not a display placement"
    );
    assert_eq!(
        strict(&tab(
            vec![],
            json!({ "placement": { "displayLabel": "MIP", "fullscreen": true, "index": 2 } })
        )),
        "Tab \"Test\": placement field \"index\" is not allowed"
    );
    assert_eq!(
        strict(&tab(
            vec![],
            json!({ "placement": { "displayLabel": "MIP", "fullscreen": false } })
        )),
        ""
    );
}

#[test]
fn maps_bezel_buttons_to_known_binds_only() {
    let good = check_bezel(
        Some(&json!({ "gamepadId": PAD, "buttons": [
            btn(json!(0), json!({ "kind": "toggle", "id": "gear" }), json!({})),
            btn(json!(1), json!({ "kind": "toggle", "id": "lights", "to": "on" }), json!({ "label": " Lights on " })),
            btn(json!(2), json!({ "kind": "mode", "to": "NAV" }), json!({})),
            btn(json!(3), json!({ "kind": "sequence", "id": "landing_prep" }), json!({})),
            btn(json!(4), json!({ "kind": "action", "id": "v_power_set_off" }), json!({})),
        ] })),
        &known(),
        true,
    );
    assert_eq!(good.problems, Vec::<String>::new());
    assert_eq!(
        crate::json::to_js_value(&good.bezel.unwrap()),
        json!({ "gamepadId": PAD, "buttons": [
            { "button": 0, "bind": { "kind": "toggle", "id": "gear" } },
            { "button": 1, "bind": { "kind": "toggle", "id": "lights", "to": "on" }, "label": "Lights on" },
            { "button": 2, "bind": { "kind": "mode", "to": "NAV" } },
            { "button": 3, "bind": { "kind": "sequence", "id": "landing_prep" } },
            { "button": 4, "bind": { "kind": "action", "id": "v_power_set_off" } },
        ] })
    );
    let bad = |bind: Value| {
        bezel_problems(&json!({ "gamepadId": PAD, "buttons": [btn(json!(0), bind, json!({}))] }))
    };
    let cases = [
        (
            json!({ "kind": "action", "id": "not an id" }),
            "button 1 (index 0): unknown game action \"not an id\"",
        ),
        (
            json!({ "kind": "sequence", "id": "nope" }),
            "button 1 (index 0): unknown sequence \"nope\"",
        ),
        (
            json!({ "kind": "toggle", "id": "cloak" }),
            "button 1 (index 0): unknown toggle \"cloak\"",
        ),
        (
            json!({ "kind": "toggle", "id": "gear", "to": "up" }),
            "button 1 (index 0): to must be on or off, on a toggle",
        ),
        (
            json!({ "kind": "action", "id": "v_lights", "to": "on" }),
            "button 1 (index 0): to must be on or off, on a toggle",
        ),
        (
            json!({ "kind": "mode", "to": "QT" }),
            "button 1 (index 0): master mode must be set to NAV or SCM",
        ),
        (
            json!({ "kind": "mode", "to": "NAV", "id": "x" }),
            "button 1 (index 0): a master mode bind has no id",
        ),
        (
            json!({ "kind": "value", "id": "ship.speed" }),
            "button 1 (index 0): a bezel button cannot bind to \"value\"",
        ),
        (
            json!({ "kind": "shields" }),
            "button 1 (index 0): a bezel button cannot bind to \"shields\"",
        ),
        (
            json!({ "kind": "keybind", "fn": "pips-reset" }),
            "button 1 (index 0): the keybind bind was removed, the app is API only (keybinds stay on the Stream Deck plugin)",
        ),
        (
            json!({ "kind": "action", "id": "v_lights", "url": "x" }),
            "button 1 (index 0): bind field \"url\" is not allowed",
        ),
        (
            json!({ "kind": "action" }),
            "button 1 (index 0): the bind has no id",
        ),
    ];
    for (bind, want) in cases {
        assert_eq!(bad(bind), want);
    }
}

#[test]
fn keeps_button_indices_in_bounds_and_unique_and_checks_the_controller_id() {
    let lights = || json!({ "kind": "action", "id": "v_lights" });
    let one = |b: Value| bezel_problems(&json!({ "gamepadId": PAD, "buttons": [b] }));
    let range = "the button index must be a whole number from 0 to 127";
    assert_eq!(
        one(btn(json!(-1), lights(), json!({}))),
        format!("button 1 (index -1): {range}")
    );
    assert_eq!(
        one(btn(json!(128), lights(), json!({}))),
        format!("button 1 (index 128): {range}")
    );
    assert_eq!(
        one(btn(json!(1.5), lights(), json!({}))),
        format!("button 1: {range}")
    );
    assert_eq!(
        bezel_problems(
            &json!({ "gamepadId": PAD, "buttons": [btn(json!(3), lights(), json!({})), btn(json!(3), lights(), json!({}))] })
        ),
        "button 2 (index 3): its index is mapped twice"
    );
    assert_eq!(
        one(btn(json!(3), lights(), json!({ "label": "<b>x</b>" }))),
        "button 1 (index 3): its label must be plain text (no < or >)"
    );
    assert_eq!(
        one(btn(json!(3), lights(), json!({ "onpress": "x" }))),
        "button 1 (index 3): field \"onpress\" is not allowed"
    );
    assert_eq!(one(json!("x")), "button 1: it is not a button");
    let id = "the controller id must be 1 to 200 characters";
    assert_eq!(
        bezel_problems(&json!({ "gamepadId": "", "buttons": [] })),
        id
    );
    assert_eq!(
        bezel_problems(&json!({ "gamepadId": "x".repeat(201), "buttons": [] })),
        id
    );
    assert_eq!(
        bezel_problems(&json!({ "gamepadId": "<script>", "buttons": [] })),
        "the controller id must be plain text (no < or >)"
    );
    assert_eq!(
        bezel_problems(&json!({ "gamepadId": PAD })),
        "it has no button list"
    );
    assert_eq!(
        bezel_problems(&json!(null)),
        "the bezel mapping is not a mapping"
    );
    assert_eq!(
        bezel_problems(&json!({ "gamepadId": PAD, "buttons": [], "x": 1 })),
        "field \"x\" is not allowed"
    );
    let many: Vec<Value> = (0..66)
        .map(|i| btn(json!(i), lights(), json!({})))
        .collect();
    let many = json!({ "gamepadId": PAD, "buttons": many });
    assert_eq!(bezel_problems(&many), "at most 64 bezel buttons");
    let lenient = check_bezel(Some(&many), &known(), false);
    assert_eq!(lenient.bezel.unwrap().buttons.len(), MAX_BEZEL_BUTTONS);
    assert_eq!(lenient.skipped, ["2 buttons over the cap of 64 left out"]);
}

#[test]
fn a_bezel_mapping_saved_with_a_hold_loads_and_holds_as_its_action_does() {
    let action = |id: &str| json!({ "kind": "action", "id": id });
    let bezel = json!({ "gamepadId": PAD, "buttons": [
        btn(json!(0), action("v_eject"), json!({ "hold": false })),
        btn(json!(1), action("v_lights"), json!({ "hold": true })),
        btn(json!(2), action("v_power_set_off"), json!({ "hold": "yes" })),
    ] });
    let checked = check_bezel(Some(&bezel), &known(), true);
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert!(checked.skipped.is_empty(), "{:?}", checked.skipped);
    assert_eq!(
        serde_json::to_value(checked.bezel.unwrap().buttons).unwrap(),
        json!([
            { "button": 0, "bind": { "kind": "action", "id": "v_eject" } },
            { "button": 1, "bind": { "kind": "action", "id": "v_lights" } },
            { "button": 2, "bind": { "kind": "action", "id": "v_power_set_off" } },
        ]),
        "the hold this branch once saved is dropped, never refused"
    );
    let file = json!({ "schemaVersion": 1, "tabs": [tab(vec![], json!({ "id": "a", "name": "A", "bezel": bezel }))] });
    let (_, summary) = read_dashboard(Some(&file), &known());
    assert_eq!(
        summary.hold_bezel_buttons, 2,
        "eject and power off hold by actions.json"
    );
}

#[test]
fn imports_placements_and_mappings_leniently_and_counts_bezel_buttons_and_holds() {
    let action = |id: &str| json!({ "kind": "action", "id": id });
    let file = json!({ "schemaVersion": 1, "tabs": [
        tab(vec![], json!({ "id": "a", "name": "A", "placement": { "displayLabel": "MIP left", "fullscreen": true, "index": 1 }, "bezel": { "gamepadId": PAD, "extra": 1, "buttons": [
            btn(json!(0), action("v_power_set_off"), json!({})),
            btn(json!(1), action("v_eject"), json!({ "colour": "red" })),
            btn(json!(2), action("v_lights"), json!({})),
            btn(json!(3), action("v_not_real"), json!({})),
            btn(json!(200), action("v_lights"), json!({})),
            btn(json!(4), action(UNREVIEWED), json!({})),
        ] } })),
        tab(vec![], json!({ "id": "b", "name": "B", "placement": { "displayLabel": "<b>", "fullscreen": true }, "bezel": { "gamepadId": 7, "buttons": [] } })),
    ] });
    let (dashboard, summary) = read_dashboard(Some(&file), &with_unreviewed());
    assert_eq!(
        (
            summary.ok,
            summary.tabs,
            summary.bezel_buttons,
            summary.hold_bezel_buttons
        ),
        // An unreviewed action no longer holds by default (decision J): power off and eject do.
        // An action not on the list is kept (decision C).
        (true, 2, 5, 2)
    );
    assert_eq!(
        summary.skipped,
        [
            "Tab \"A\": placement ignored \"index\"",
            "Tab \"A\", bezel ignored field \"extra\"",
            "Tab \"A\", bezel button 2 (index 1): ignored \"colour\"",
            "Tab \"A\", bezel button 5 (index 200): skipped, the button index must be a whole number from 0 to 127",
            "Tab \"B\": display placement left out, the display name must be plain text (no < or >)",
            "Tab \"B\": bezel mapping left out, the controller id must be 1 to 200 characters",
        ]
    );
    let tabs = dashboard.unwrap().tabs;
    assert_eq!(
        tabs[0].placement.as_ref().unwrap().display_label,
        "MIP left"
    );
    assert_eq!(tabs[0].bezel.as_ref().unwrap().buttons.len(), 5);
    assert_eq!((&tabs[1].placement, &tabs[1].bezel), (&None, &None));
}

#[test]
fn sets_and_clears_placement_and_bezel_and_a_layout_save_keeps_them() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("dashboards.json");
    let store = one_tab_store(Some(file.clone()));
    let mip = json!({ "displayLabel": "MIP left", "fullscreen": true });
    assert!(
        store
            .set_placement("main", Some(&mip))
            .unwrap()
            .problems
            .is_empty()
    );
    assert_eq!(
        store
            .set_placement(
                "main",
                Some(&json!({ "displayLabel": "MIP left", "fullscreen": true, "index": 1 }))
            )
            .unwrap()
            .problems,
        ["placement field \"index\" is not allowed"]
    );
    assert_eq!(
        store
            .set_placement("nope", Some(&Value::Null))
            .unwrap()
            .problems,
        ["No tab \"nope\""]
    );
    let eject = json!({ "gamepadId": PAD, "buttons": [btn(json!(4), json!({ "kind": "action", "id": "v_eject" }), json!({}))] });
    assert!(
        store
            .set_bezel("main", Some(&eject), &known())
            .unwrap()
            .problems
            .is_empty()
    );
    let nope = json!({ "gamepadId": PAD, "buttons": [btn(json!(4), json!({ "kind": "action", "id": "v_nope" }), json!({}))] });
    assert_eq!(
        store
            .set_bezel("main", Some(&nope), &known())
            .unwrap()
            .problems,
        Vec::<String>::new(),
        "an action not on the list is kept (decision C)"
    );
    // A stale layout save from another window does not undo the mapping or the display.
    let mut stale = crate::json::to_js_value(&main_tab());
    stale["name"] = json!("Renamed");
    stale["bezel"] = json!({ "gamepadId": "old", "buttons": [] });
    assert_eq!(
        store.save_tab(&stale, &known()).unwrap(),
        Vec::<String>::new()
    );
    let reread = DashboardStore::new(Some(file)).tab("main").unwrap();
    assert_eq!(reread.name, "Renamed");
    assert_eq!(reread.placement.as_ref().unwrap().display_label, "MIP left");
    assert_eq!(reread.bezel.as_ref().unwrap().gamepad_id, PAD);
    let copy = store.duplicate_tab("main").unwrap().tab.unwrap();
    assert_eq!(copy.placement, None);
    assert_eq!(copy.bezel.unwrap().buttons.len(), 1);
    store.set_placement("main", Some(&Value::Null)).unwrap();
    store
        .set_bezel("main", Some(&Value::Null), &known())
        .unwrap();
    let main = store.tab("main").unwrap();
    assert_eq!((main.placement, main.bezel), (None, None));
}

#[test]
fn writes_a_placement_set_after_the_bezel_after_it_as_the_ts_object_does() {
    let store = one_tab_store(None);
    let bezel = json!({ "gamepadId": PAD, "buttons": [] });
    let mip = json!({ "displayLabel": "MIP", "fullscreen": false });
    let keys = |store: &DashboardStore| -> Vec<String> {
        crate::json::to_js_value(&store.tab("main").unwrap())
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    store.set_bezel("main", Some(&bezel), &known()).unwrap();
    store.set_placement("main", Some(&mip)).unwrap();
    assert_eq!(
        keys(&store),
        ["id", "name", "rows", "widgets", "bezel", "placement"]
    );
    store
        .set_bezel("main", Some(&Value::Null), &known())
        .unwrap();
    store.set_bezel("main", Some(&bezel), &known()).unwrap();
    assert_eq!(
        keys(&store),
        ["id", "name", "rows", "widgets", "placement", "bezel"]
    );
    store.set_placement("main", Some(&Value::Null)).unwrap();
    store.set_placement("main", Some(&mip)).unwrap();
    let saved = crate::json::to_js_value(&store.tab("main").unwrap());
    assert_eq!(
        keys(&store),
        ["id", "name", "rows", "widgets", "bezel", "placement"]
    );
    store.save_tab(&saved, &known()).unwrap();
    assert_eq!(
        keys(&store),
        ["id", "name", "rows", "widgets", "placement", "bezel"]
    );
}

const GONE: &str = "was removed, the app is API only (keybinds stay on the Stream Deck plugin)";

#[test]
fn a_save_refuses_the_removed_keybind_button_looks_and_bezel_binds() {
    let one = |w: Value| strict(&tab(vec![w], json!({})));
    assert_eq!(
        one(
            json!({ "id": "k", "kind": "keybind", "x": 0, "y": 0, "w": 2, "h": 2, "bind": { "kind": "keybind", "fn": "pips-reset" }, "look": "round" })
        ),
        format!("Tab \"Test\", widget 1 (\"k\"): the keybind button {GONE}")
    );
    assert_eq!(
        one(
            json!({ "id": "p", "kind": "power", "x": 0, "y": 0, "w": 9, "h": 5, "bind": { "kind": "power" }, "look": "pips" })
        ),
        format!("Tab \"Test\", widget 1 (\"p\"): the pips look {GONE}")
    );
    assert_eq!(
        one(
            json!({ "id": "s", "kind": "shields", "x": 0, "y": 0, "w": 6, "h": 6, "bind": { "kind": "shields" }, "look": "controls" })
        ),
        format!("Tab \"Test\", widget 1 (\"s\"): the controls look {GONE}")
    );
    // A look of one kind is not removed on another.
    assert!(
        one(
            json!({ "id": "f", "kind": "fuel", "x": 0, "y": 0, "w": 4, "h": 6, "bind": { "kind": "fuel" }, "look": "pips" })
        )
        .contains("look \"pips\" is not one of bars")
    );
    assert!(
        one(
            json!({ "id": "a", "kind": "action", "x": 0, "y": 0, "w": 2, "h": 2, "bind": { "kind": "keybind", "fn": "pips-reset" }, "look": "round" })
        )
        .contains("action button cannot bind to \"keybind\"")
    );
    let bezel = json!({ "gamepadId": PAD, "buttons": [{ "button": 2, "bind": { "kind": "keybind", "fn": "pips-weapons-max" } }] });
    assert_eq!(
        check_bezel(Some(&bezel), &known(), true).problems,
        [format!("button 1 (index 2): the keybind bind {GONE}")]
    );
}

/// A dashboards.json saved while the app still had keybind functions.
const OLD_FILE: &str = r#"{
  "schemaVersion": 1,
  "tabs": [
    {
      "id": "main",
      "name": "Main",
      "rows": 14,
      "widgets": [
        { "id": "lamp-1", "kind": "lamp", "x": 0, "y": 0, "w": 2, "h": 1, "bind": { "kind": "value", "id": "ship.landed" }, "look": "square" },
        { "id": "kb", "kind": "keybind", "x": 2, "y": 0, "w": 3, "h": 3, "bind": { "kind": "keybind", "fn": "pips-reset" }, "look": "round" },
        { "id": "pw", "kind": "power", "x": 5, "y": 0, "w": 9, "h": 5, "bind": { "kind": "power" }, "look": "pips" },
        { "id": "pw2", "kind": "power", "x": 14, "y": 0, "w": 9, "h": 5, "bind": { "kind": "power" }, "look": "columns" },
        { "id": "sh", "kind": "shields", "x": 0, "y": 5, "w": 6, "h": 6, "bind": { "kind": "shields" }, "look": "controls" }
      ],
      "bezel": {
        "gamepadId": "F16 MFD 1 (Vendor: 044f Product: b351)",
        "buttons": [
          { "button": 1, "bind": { "kind": "keybind", "fn": "shield-raise-back" } },
          { "button": 2, "bind": { "kind": "action", "id": "v_lights" } }
        ]
      }
    }
  ]
}"#;

#[test]
fn an_old_dashboards_file_with_keybind_parts_loads_without_them() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("dashboards.json");
    std::fs::write(&file, OLD_FILE).unwrap();
    let main = DashboardStore::new(Some(file)).tab("main").unwrap();
    let ids: Vec<&str> = main.widgets.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["lamp-1", "pw2"]);
    let bezel = main.bezel.unwrap();
    assert_eq!(bezel.buttons.len(), 1);
    assert_eq!(
        bezel.buttons[0].bind,
        BezelBind::Action {
            id: "v_lights".into()
        }
    );

    // The same file as an import: each left-out part is listed with why, and none counts as a
    // kind from a newer version.
    let (_, summary) = read_dashboard(Some(&serde_json::from_str(OLD_FILE).unwrap()), &known());
    assert_eq!(
        summary.skipped,
        [
            format!("Tab \"Main\", widget 2 (\"kb\"): skipped, the keybind button {GONE}"),
            format!("Tab \"Main\", widget 3 (\"pw\"): skipped, the pips look {GONE}"),
            format!("Tab \"Main\", widget 5 (\"sh\"): skipped, the controls look {GONE}"),
            format!("Tab \"Main\", bezel button 1 (index 1): skipped, the keybind bind {GONE}"),
        ]
    );
    assert_eq!(summary.unknown_kinds, Vec::<String>::new());
    assert_eq!((summary.widgets, summary.bezel_buttons), (2, 1));
}

// ---------------------------------------------------------------- port locks and ATC buttons

#[test]
fn the_atc_looks_and_the_port_switch_are_what_the_page_gets() {
    let kinds = crate::json::to_js_value(&KindTable);
    assert_eq!(
        kinds["action"]["looks"],
        json!(["square", "round", "atc-framed", "atc-teal", "atc-line"])
    );
    assert_eq!(
        kinds["ports"],
        json!({ "name": "Port locks", "looks": ["switch"], "binds": ["ports"], "size": { "w": 5, "h": 2 }, "min": { "w": 3, "h": 2 } })
    );
    let atc = json!([
        "v_atc_request",
        "v_atc_loading_area_request",
        "v_toggle_docking_request"
    ]);
    let size = json!({ "w": 3, "h": 3 });
    assert_eq!(
        crate::json::to_js_value(&LookActions),
        json!({
            "atc-framed": { "size": size, "actions": atc },
            "atc-teal": { "size": size, "actions": atc },
            "atc-line": { "size": size, "actions": atc },
        })
    );
    // Every ATC action is one the game lists.
    for id in ATC_ACTIONS {
        assert!(
            sc_core::catalog::current().game_action(id).is_some(),
            "{id}"
        );
    }
}

#[test]
fn takes_the_atc_looks_only_for_the_atc_actions() {
    let mut k = known();
    k.actions
        .as_mut()
        .unwrap()
        .extend(ATC_ACTIONS.iter().map(|&a| a.to_owned()));
    let one = |action: &str, look: &str| {
        let t = tab(
            vec![
                json!({ "id": "x", "kind": "action", "x": 0, "y": 0, "w": 3, "h": 3, "bind": { "kind": "action", "id": action }, "look": look }),
            ],
            json!({}),
        );
        check_tab(&t, &k, true).problems.join(",")
    };
    for action in ATC_ACTIONS {
        for look in ["atc-framed", "atc-teal", "atc-line", "square", "round"] {
            assert_eq!(one(action, look), "", "{action} {look}");
        }
    }
    assert!(one("v_eject", "atc-framed").contains("the atc-framed look is for v_atc_request, v_atc_loading_area_request, v_toggle_docking_request only"));
    assert!(one("v_eject", "atc-line").contains("the atc-line look is for"));
    assert_eq!(one("v_eject", "square"), "");
}

#[test]
fn takes_the_port_switch_with_its_own_bind_only() {
    let one = |w: Value| strict(&tab(vec![w], json!({})));
    let ok = json!({ "id": "p", "kind": "ports", "x": 0, "y": 0, "w": 5, "h": 2, "bind": { "kind": "ports" }, "look": "switch" });
    assert_eq!(one(ok.clone()), "");
    let saved = crate::json::to_js_value(
        &check_tab(&tab(vec![ok.clone()], json!({})), &known(), true)
            .tab
            .unwrap(),
    );
    // The port switch is the Port locks widget's switch now (retire-p1.json).
    assert_eq!(
        saved["widgets"][0],
        json!({ "id": "p", "kind": "widget", "widget": "v_lock_all_ports", "x": 0, "y": 0, "w": 5, "h": 2, "look": "switch" })
    );
    assert!(one(json!({ "id": "p", "kind": "ports", "x": 0, "y": 0, "w": 5, "h": 2, "bind": { "kind": "action", "id": "v_toggle_all_portlocks" }, "look": "switch" })).contains("a port locks cannot bind to \"action\""));
    // Under its old minimum it opens as the widget's switch too: the look's size is the page's.
    assert_eq!(
        one(
            json!({ "id": "p", "kind": "ports", "x": 0, "y": 0, "w": 2, "h": 2, "bind": { "kind": "ports" }, "look": "switch" })
        ),
        ""
    );
    assert!(one(json!({ "id": "p", "kind": "ports", "x": 0, "y": 0, "w": 5, "h": 2, "bind": { "kind": "ports" }, "look": "card" })).contains("is not one of switch"));
}

/// A file widget whose data is a switch, mode, action, list or sequence is refused Reads the same
/// as a catalog one; a file widget that shows a value keeps it.
#[test]
fn reads_is_refused_on_a_file_widget_that_shows_no_value() {
    let look = |widget: &str| {
        json!({ "id": "w1", "kind": "widget", "widget": widget, "look": "readout",
                "x": 0, "y": 0, "w": 3, "h": 2, "reads": "k-rook" })
    };
    let mut k = known();
    k.widget_not_values = Some(
        ["doors-panel", "gear-lever"]
            .map(|w| (w.to_owned(), std::collections::HashSet::new()))
            .into(),
    );
    for widget in ["doors-panel", "gear-lever"] {
        let check = check_tab(&tab(vec![look(widget)], json!({})), &k, true);
        assert_eq!(
            check.problems,
            ["Tab \"Test\", widget 1 (\"w1\"): reads is for a widget that shows a value"],
            "{widget}"
        );
    }
    let check = check_tab(&tab(vec![look("body-temp-column")], json!({})), &k, true);
    assert!(check.problems.is_empty(), "{:?}", check.problems);
}

/// Shields also draws its faces list, so Reads goes by the look. Its level
/// looks draw the one value slot and may read a crewmate; the plan may not.
#[test]
fn reads_goes_by_the_look_on_a_panel_that_also_draws_a_list() {
    let tile = |look: &str| {
        json!({ "id": "w1", "kind": "widget", "widget": "panel.shields", "look": look,
                "x": 0, "y": 0, "w": 3, "h": 2, "reads": "k-rook" })
    };
    let mut k = known();
    k.widget_not_values = Some(
        [(
            "panel.shields".to_owned(),
            ["readout".to_owned(), "bar".to_owned()].into(),
        )]
        .into(),
    );
    for look in ["readout", "bar"] {
        let check = check_tab(&tab(vec![tile(look)], json!({})), &k, true);
        assert!(check.problems.is_empty(), "{look}: {:?}", check.problems);
    }
    let check = check_tab(&tab(vec![tile("plan")], json!({})), &k, true);
    assert_eq!(
        check.problems,
        ["Tab \"Test\", widget 1 (\"w1\"): reads is for a widget that shows a value"]
    );
}

/// Plan 3d: a widget that shows a value may read a crewmate's card; the choice is saved on the
/// board, and only on a widget that shows a value.
#[test]
fn reads_is_refused_on_a_switch_mode_action_or_list_widget() {
    let look = |widget: &str, reads: &str| {
        json!({ "id": "w1", "kind": "widget", "widget": widget, "look": "readout",
                "x": 0, "y": 0, "w": 3, "h": 2, "reads": reads })
    };
    let check = check_tab(
        &tab(vec![look("actor.heart_rate", "k-rook")], json!({})),
        &known(),
        true,
    );
    assert!(check.problems.is_empty(), "{:?}", check.problems);
    assert_eq!(
        check.tab.unwrap().widgets[0].reads.as_deref(),
        Some("k-rook")
    );
    let cat = sc_core::catalog::current();
    let switch = cat.shipped.toggles[0].id.to_string();
    let mode = cat.shipped.modes[0].id.clone();
    let action = cat.shipped.actions[0].name.clone();
    for widget in [
        switch.as_str(),
        mode.as_str(),
        action.as_str(),
        "list.weapons",
        "seq.x",
    ] {
        assert_eq!(
            strict(&tab(vec![look(widget, "k-rook")], json!({}))),
            "Tab \"Test\", widget 1 (\"w1\"): reads is for a widget that shows a value",
            "{widget}"
        );
    }
}

#[test]
fn a_value_widget_saves_whose_card_it_reads() {
    let lamp = |reads: Value| {
        json!({ "id": "l1", "kind": "lamp", "x": 0, "y": 0, "w": 2, "h": 1,
                "bind": { "kind": "value", "id": "ship.landed" }, "look": "square", "reads": reads })
    };
    let check = check_tab(
        &tab(vec![lamp(json!("k-rook_1"))], json!({})),
        &known(),
        true,
    );
    assert!(check.problems.is_empty(), "{:?}", check.problems);
    let saved = check.tab.unwrap();
    assert_eq!(saved.widgets[0].reads.as_deref(), Some("k-rook_1"));
    assert_eq!(
        crate::json::to_js_value(&saved.widgets[0])["reads"],
        json!("k-rook_1")
    );
    // A lamp whose kind retired keeps whose card it reads as the widget it opens as.
    let mut old_lamp = lamp(json!("k-rook_1"));
    old_lamp["bind"]["id"] = json!("caution.pwr");
    let migrated = check_tab(&tab(vec![old_lamp], json!({})), &known(), true);
    assert!(migrated.problems.is_empty(), "{:?}", migrated.problems);
    let w = &migrated.tab.unwrap().widgets[0];
    assert_eq!(
        (w.widget.as_deref(), w.reads.as_deref()),
        (Some("caution.pwr"), Some("k-rook_1"))
    );
    assert!(
        crate::json::to_js_value(&starter_tab())
            .to_string()
            .find("reads")
            .is_none(),
        "left out when it reads this game"
    );
    for bad in [json!("Not an id!"), json!(5)] {
        assert_eq!(
            strict(&tab(vec![lamp(bad)], json!({}))),
            "Tab \"Test\", widget 1 (\"l1\"): reads must be a fleet member's id"
        );
    }
    let toggle = json!({ "id": "t1", "kind": "widget", "widget": "lights", "x": 0, "y": 0, "w": 2, "h": 1,
        "look": "button", "reads": "k-rook" });
    assert_eq!(
        strict(&tab(vec![toggle], json!({}))),
        "Tab \"Test\", widget 1 (\"t1\"): reads is for a widget that shows a value"
    );
    // An old toggle with reads opens as its switch widget, without the reads a switch cannot use.
    let old = json!({ "id": "t1", "kind": "toggle", "x": 0, "y": 0, "w": 2, "h": 1,
        "bind": { "kind": "toggle", "id": "lights" }, "look": "button", "reads": "k-rook" });
    let opened = check_tab(&tab(vec![old], json!({})), &known(), true);
    assert!(opened.problems.is_empty(), "{:?}", opened.problems);
    let w = &opened.tab.unwrap().widgets[0];
    assert_eq!(
        (w.widget.as_deref(), w.reads.as_deref()),
        (Some("lights"), None)
    );
}
