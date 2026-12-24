//! Reload reads every JSON file again, beside the exe and in the player's folder, and what each
//! changes reaches the model the pages get.

use std::fs;
use std::ops::Deref;
use std::path::Path;
use std::sync::Arc;

use sc_core::catalog::Catalog;
use sc_core::shipped::StoodIn;

use super::{Loaded, loaded_of, read_all};

const ACTIONS: &str = include_str!("../../../../pages/format3/actions.json");
const TYPES: &str = include_str!("../../../../pages/format3/types.json");

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn changed(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

/// The shipped actions.json with `edit` made to it.
fn actions_with(edit: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut file: serde_json::Value = serde_json::from_str(ACTIONS).unwrap();
    edit(&mut file);
    serde_json::to_string_pretty(&file).unwrap()
}

/// The weapons list labelled Guns.
fn guns(file: &mut serde_json::Value) {
    file["data"]["weapons"]["label"] = "Guns".into();
}

/// One read: the catalog and, attached to it, the widgets.
struct Read {
    catalog: Catalog,
    loaded: Arc<Loaded>,
}

impl Deref for Read {
    type Target = Loaded;

    fn deref(&self) -> &Loaded {
        &self.loaded
    }
}

/// A shipped folder and a settings folder (its `widgets` the player's widgets folder).
struct Rig {
    shipped: tempfile::TempDir,
    settings: tempfile::TempDir,
}

impl Rig {
    fn new() -> Self {
        let rig = Self {
            shipped: tempfile::tempdir().unwrap(),
            settings: tempfile::tempdir().unwrap(),
        };
        fs::create_dir_all(rig.settings.path().join("widgets")).unwrap();
        rig
    }

    fn read(&self, last: Option<&Read>) -> Read {
        let widgets = self.settings.path().join("widgets");
        let last = last.map(|r| &r.catalog);
        let catalog = read_all(Some(self.shipped.path()), Some(&widgets), last, 0);
        let loaded = loaded_of(&catalog).unwrap();
        Read { catalog, loaded }
    }

    fn shipped(&self, rel: &str, text: &str) {
        write(&self.shipped.path().join(rel), text);
    }

    fn player(&self, rel: &str, text: &str) {
        write(&self.settings.path().join(rel), text);
    }
}

#[test]
fn a_hold_key_changed_in_the_players_actions_file_takes_effect_on_reload() {
    let rig = Rig::new();
    let before = rig.read(None);
    assert!(before.catalog.default_hold("v_eject"));
    rig.player(
        "actions.json",
        r#"{ "format": 3, "actions": { "v_eject": { "hold": false } } }"#,
    );
    let after = rig.read(Some(&before));
    assert!(!after.catalog.default_hold("v_eject"));
    assert!(!after.catalog.hold_actions().iter().any(|a| a == "v_eject"));
}

#[test]
fn a_value_path_list_and_type_changed_beside_the_exe_show_on_reload() {
    let rig = Rig::new();
    let before = rig.read(None);
    rig.shipped(
        "format3/actions.json",
        &actions_with(|file| {
            file["data"]["ship.speed"]["path"] = "vehicle.state.flight.instruments.airspeed".into();
            guns(file);
        }),
    );
    let mut types: serde_json::Value = serde_json::from_str(TYPES).unwrap();
    types["types"]["push-round"]["size"] = serde_json::json!([3, 3]);
    rig.shipped("format3/types.json", &types.to_string());
    let after = rig.read(Some(&before));
    assert_eq!(after.fallbacks, []);
    let speed = after.catalog.value_def("ship.speed").unwrap();
    assert_eq!(speed.path, "vehicle.state.flight.instruments.airspeed");
    assert_eq!(after.catalog.list_by_id("weapons").unwrap().label, "Guns");
    let size = |r: &Read| r.v3.layers.types["push-round"].json["size"].clone();
    assert_eq!(size(&after), serde_json::json!([3, 3]));
    assert_ne!(size(&before), size(&after));
}

#[test]
fn a_value_and_a_widget_in_the_players_folder_show_on_reload() {
    let rig = Rig::new();
    let before = rig.read(None);
    rig.player(
        "actions.json",
        r#"{ "format": 3, "data": { "ship.cabin_temp": { "label": "Cabin", "short": "CAB",
            "kind": "number", "dataKind": "number", "path": "vehicle.state.cabin.temperature",
            "unit": "C" } } }"#,
    );
    let after = rig.read(Some(&before));
    assert!(after.catalog.player.value("ship.cabin_temp").is_some());
    assert!(before.catalog.player.value("ship.cabin_temp").is_none());
    rig.player(
        "widgets/mine.json",
        r#"{ "format": 3, "widgets": { "my-speed": { "name": "My speed", "data": "ship.speed",
            "types": { "*": {} } } } }"#,
    );
    let again = rig.read(Some(&after));
    assert!(again.v3.widget("my-speed").is_some());
    assert!(after.v3.widget("my-speed").is_none());
}

fn cabin_value(scale: &str) -> String {
    format!(
        r#"{{ "format": 3, "data": {{ "ship.cabin_temp": {{ "label": "Cabin", "short": "CAB",
            "kind": "number", "dataKind": "number", "path": "vehicle.state.cabin.temperature",
            "unit": "C", "scale": {scale} }} }} }}"#
    )
}

#[test]
fn a_bad_band_in_the_players_values_is_refused_with_the_file_named_and_keeps_the_last_good() {
    let rig = Rig::new();
    rig.player(
        "actions.json",
        &cabin_value(r#"{ "min": 10, "max": 40, "warning": [[28, 32]], "danger": [[32, 40]] }"#),
    );
    let good = rig.read(None);
    let scale = |r: &Read| {
        r.catalog
            .player
            .value("ship.cabin_temp")
            .and_then(|v| v.scale.clone())
    };
    assert_eq!(scale(&good).unwrap().danger, [(32.0, 40.0)]);
    assert_eq!(good.errors, []);

    let bad = cabin_value(r#"{ "min": 10, "max": 40, "danger": [[32, 45]] }"#);
    rig.player("actions.json", &bad);
    let after = rig.read(Some(&good));
    assert_eq!(scale(&after), scale(&good), "the last good version is kept");
    let refused: Vec<_> = after
        .errors
        .iter()
        .map(|e| (e.file.as_str(), e.key.as_str(), e.reason.as_str()))
        .collect();
    assert_eq!(
        refused,
        [(
            "actions.json",
            "data.ship.cabin_temp",
            "scale.danger[0] [32, 45] is outside the scale, 10 to 40; the last good version is in use"
        )]
    );
    let sent = sc_core::catalog::reading(&Arc::new(after.catalog.clone()), || {
        crate::json::to_js_value(&super::model(&after, false))["scales"].clone()
    });
    assert_eq!(
        sent["ship.cabin_temp"]["danger"],
        serde_json::json!([[32, 40]])
    );

    // At start there is no last good version: the entry is left out.
    let fresh = rig.read(None);
    assert!(fresh.catalog.player.value("ship.cabin_temp").is_none());
    assert!(fresh.errors.iter().any(|e| e.file == "actions.json"
        && e.reason == "scale.danger[0] [32, 45] is outside the scale, 10 to 40"));
}

#[test]
fn a_shipped_file_with_a_typing_mistake_keeps_the_last_good_version_and_says_so() {
    let rig = Rig::new();
    let changed_list = actions_with(guns);
    rig.shipped("format3/actions.json", &changed_list);
    let good = rig.read(None);
    assert_eq!(good.catalog.list_by_id("weapons").unwrap().label, "Guns");

    rig.shipped(
        "format3/actions.json",
        &changed_list.replacen("\"Guns\"", "\"Guns\",,", 1),
    );
    rig.shipped("format3/types.json", "{ \"format\": 3,");
    let after = rig.read(Some(&good));
    assert_eq!(after.catalog.list_by_id("weapons").unwrap().label, "Guns");
    assert_eq!(after.v3.layers.types, good.v3.layers.types);
    let fell: Vec<_> = after
        .fallbacks
        .iter()
        .map(|f| (f.file.as_str(), f.stood_in))
        .collect();
    assert_eq!(
        fell,
        [
            ("shipped/format3/actions.json", StoodIn::LastGood),
            ("shipped/format3/types.json", StoodIn::LastGood),
        ]
    );
    assert!(
        after.fallbacks[0].reason.starts_with("does not read"),
        "{:?}",
        after.fallbacks[0]
    );
    assert!(!after.fallbacks[0].place.is_empty());
    assert!(
        after.fallbacks[1].reason.starts_with("is not JSON"),
        "{:?}",
        after.fallbacks[1]
    );

    // At start a broken file has no last good version: the copy built in stands in.
    let fresh = rig.read(None);
    assert_eq!(
        fresh.catalog.list_by_id("weapons").unwrap().label,
        "Weapons"
    );
    assert!(
        fresh
            .fallbacks
            .iter()
            .all(|f| f.stood_in == StoodIn::BuiltIn)
    );
}

#[tokio::test]
async fn a_reload_installs_the_catalog_widgets_and_retire_rows_as_one_snapshot() {
    let rig = Rig::new();
    let library = super::WidgetLibrary::reading(
        Some(rig.shipped.path().to_owned()),
        Some(rig.settings.path().join("widgets")),
    );
    let before = library.current();
    let loaded = library.reload().await;
    let cat = library.current();
    assert!(!Arc::ptr_eq(&before, &cat));
    let attached = loaded_of(&cat).unwrap();
    assert!(Arc::ptr_eq(&attached, &loaded));
    assert!(Arc::ptr_eq(&library.snapshot(), &loaded));
    // A reader pinned to the old snapshot keeps all of it: widgets and retire rows alike.
    sc_core::catalog::reading(&before, || {
        assert!(Arc::ptr_eq(
            &library.snapshot(),
            &loaded_of(&before).unwrap()
        ));
        let retire = crate::dashboard::migrate::retire();
        assert!(Arc::ptr_eq(&retire, &loaded_of(&before).unwrap().retire));
    });
}

#[test]
fn a_theme_edited_beside_the_exe_and_one_in_the_players_folder_come_with_the_same_reload() {
    let rig = Rig::new();
    let before = rig.read(None);
    let mut rsi: serde_json::Value =
        serde_json::from_str(include_str!("../../../../pages/themes/rsi.json")).unwrap();
    rsi["colors"]["bg"] = serde_json::json!("#102030");
    rig.shipped("themes/rsi.json", &rsi.to_string());
    rsi["id"] = serde_json::json!("night");
    rsi["name"] = serde_json::json!("Night");
    rig.player("themes/night.json", &rsi.to_string());
    let after = rig.read(Some(&before));
    let bg = |files: &crate::dashboard::ThemeFiles, id: &str| {
        let all = files.shipped.iter().chain(&files.player);
        let (_, t) = all.clone().find(|(_, t)| t.id == id)?;
        t.colors.get("bg").map(str::to_owned)
    };
    assert_eq!(bg(&before.themes, "rsi").as_deref(), Some("#0c1318"));
    assert_eq!(bg(&after.themes, "rsi").as_deref(), Some("#102030"));
    assert_eq!(bg(&after.themes, "night").as_deref(), Some("#102030"));
    assert_eq!(after.fallbacks, []);
}

/// The add list's headings as the page gets them after this read.
fn groups(r: &Read) -> serde_json::Value {
    let page = sc_core::catalog::reading(&Arc::new(r.catalog.clone()), || {
        crate::json::to_js_value(&super::model(r, false))
    });
    page["format3"]["groups"].clone()
}

#[test]
fn a_players_catalog_entry_with_its_own_group_shows_under_it_after_reload() {
    let rig = Rig::new();
    let before = rig.read(None);
    rig.player(
        "actions.json",
        r#"{ "format": 3,
            "data": {
                "ship.cabin_temp": { "label": "Cabin", "short": "CAB", "kind": "number",
                    "dataKind": "number", "path": "vehicle.state.cabin.temperature",
                    "category": "My group" },
                "gear": { "category": "My group" } },
            "actions": { "emote_agree": { "category": "My group" } } }"#,
    );
    rig.player(
        "catalog/groups.json",
        r#"{ "format": 1, "order": ["My group"] }"#,
    );
    let after = rig.read(Some(&before));
    assert_eq!(after.errors, []);
    let groups = groups(&after);
    assert_eq!(groups["order"][0], "My group");
    assert_eq!(groups["order"][1], "Flight");
    // A shipped toggle the player put in a group: its widget file's heading is the file's own.
    assert_eq!(after.catalog.group_of("gear"), Some("My group"));
}

#[test]
fn a_category_or_heading_renamed_in_a_groups_file_changes_its_heading_after_reload() {
    let rig = Rig::new();
    let before = rig.read(None);
    let shipped = include_str!("../../../sc-core/src/groups.json");
    rig.shipped(
        "catalog/groups.json",
        &changed(shipped, "\"Emotes\"", "\"Gestures\""),
    );
    rig.player(
        "catalog/groups.json",
        r#"{ "format": 1, "rename": { "Flight": "Flying" }, "categories": { "seat_general": "Chair" } }"#,
    );
    let after = rig.read(Some(&before));
    assert_eq!(
        (after.fallbacks.clone(), after.errors.clone()),
        (vec![], vec![])
    );
    let (was, groups) = (self::groups(&before), self::groups(&after));
    assert_eq!(was["order"][0], "Flight");
    assert_eq!(
        groups["order"][0], "Flying",
        "the order is in the words shown"
    );
    assert_eq!(groups["categories"]["player_emotes"], "Gestures");
}

#[test]
fn a_broken_groups_file_is_in_the_load_report_and_the_last_good_one_stays() {
    let rig = Rig::new();
    let before = rig.read(None);
    rig.shipped("catalog/groups.json", "{ \"format\": 1, \"order\": [");
    rig.player(
        "catalog/groups.json",
        r#"{ "format": 1, "order": ["<b>"], "rename": { "Flight": "Flying" } }"#,
    );
    let after = rig.read(Some(&before));
    let fell: Vec<_> = after
        .fallbacks
        .iter()
        .map(|f| (f.file.as_str(), f.stood_in))
        .collect();
    assert_eq!(fell, [("shipped/catalog/groups.json", StoodIn::LastGood)]);
    let refused: Vec<_> = after
        .errors
        .iter()
        .map(|e| (e.file.as_str(), e.key.as_str()))
        .collect();
    assert_eq!(refused, [("catalog/groups.json", "order[0]")]);
    let groups = groups(&after);
    assert_eq!(groups["order"][0], "Flying", "the good entries are kept");
    assert_eq!(groups["last"], serde_json::json!(["Lists", "Actions"]));
}

#[tokio::test]
async fn a_retire_row_added_beside_the_exe_converts_the_boards_in_memory_at_reload_not_the_file() {
    let rig = Rig::new();
    let library = super::WidgetLibrary::reading(
        Some(rig.shipped.path().to_owned()),
        Some(rig.settings.path().join("widgets")),
    );
    let file = rig.settings.path().join("dashboards.json");
    let store = crate::dashboard::DashboardStore::new(Some(file.clone()));
    // An inverted gear lamp: no shipped row takes it, so it stays a lamp.
    let tab = serde_json::json!({ "id": "t", "name": "T", "rows": 4, "widgets": [
        { "id": "g", "kind": "lamp", "x": 0, "y": 0, "w": 2, "h": 2, "look": "round",
          "bind": { "kind": "toggle", "id": "gear", "invert": true } } ] });
    let known = crate::dashboard::Known::default();
    let cat = library.current();
    sc_core::catalog::reading(&cat, || {
        assert_eq!(store.save_tab(&tab, &known).unwrap(), Vec::<String>::new())
    });
    let kind = || store.tab("t").unwrap().widgets[0].kind;
    assert_eq!(kind(), "lamp");
    let saved = fs::read_to_string(&file).unwrap();
    sc_core::catalog::reading(&cat, || assert_eq!(store.reconvert(), 0));

    rig.shipped(
        "retire/retire-zz-mine.json",
        r#"{ "format": 1, "rows": [ { "kind": "lamp", "look": "*", "of": "gear", "invert": true, "widget": "gear", "to": "lamp", "title": "Gear up" } ] }"#,
    );
    library.reload().await;
    let cat = library.current();
    sc_core::catalog::reading(&cat, || assert_eq!(store.reconvert(), 1));
    let w = &store.tab("t").unwrap().widgets[0];
    assert_eq!(
        (w.kind, w.widget.as_deref(), w.look.as_str()),
        ("widget", Some("gear"), "lamp")
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        saved,
        "the file waits for a save"
    );
}

#[tokio::test]
async fn a_port_lock_sent_from_a_stream_deck_shows_as_the_last_press_and_reload_keeps_it() {
    let rig = Rig::new();
    let library = super::WidgetLibrary::reading(
        Some(rig.shipped.path().to_owned()),
        Some(rig.settings.path().join("widgets")),
    );
    library.reload().await;
    let press_id = "v_lock_all_ports|switch|main";
    assert_eq!(library.last_press(press_id), None);
    library.record_sent("v_unlock_all_ports");
    let unlocked = library
        .last_press(press_id)
        .expect("the bus send is recorded");
    library.record_sent("v_lock_all_ports");
    let locked = library.last_press(press_id).unwrap();
    assert_ne!(locked, unlocked);
    library.reload().await;
    assert_eq!(
        library.last_press(press_id),
        Some(locked),
        "Reload keeps it"
    );
}

#[test]
fn a_shipped_format_3_file_beside_the_exe_is_read_and_a_broken_one_keeps_the_last_good() {
    let rig = Rig::new();
    let mut types: serde_json::Value = serde_json::from_str(TYPES).unwrap();
    types["types"]["push-round"]["name"] = serde_json::json!("Round push, mine");
    rig.shipped("format3/types.json", &types.to_string());
    let good = rig.read(None);
    assert_eq!(good.fallbacks, []);
    assert_eq!(
        good.v3.layers.types["push-round"].json["name"],
        "Round push, mine"
    );
    rig.shipped("format3/types.json", "{");
    let after = rig.read(Some(&good));
    assert_eq!(after.v3.layers.types, good.v3.layers.types);
    assert_eq!(after.fallbacks[0].file, "shipped/format3/types.json");
    assert_eq!(after.fallbacks[0].stood_in, StoodIn::LastGood);
    let fresh = rig.read(None);
    assert_eq!(fresh.fallbacks[0].stood_in, StoodIn::BuiltIn);
    assert_ne!(
        fresh.v3.layers.types["push-round"].json["name"],
        "Round push, mine"
    );
}
