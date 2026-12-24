//! The grid past 24 columns: a wide tab's format and version, and 0.1.1 layouts left as they were.

use serde_json::{Value, json};

use super::*;
use crate::json::{to_js_value, to_pretty_text};

/// dashboards.json as 0.1.1 writes it: two dashboards, a tab out to column 24 and row 20, a
/// display placement and a bezel mapping.
static FILE_0_1_1: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    super::tests::without_the_five(include_str!("fixtures/dashboards-0.1.1.json"))
});

fn known() -> Known {
    Known::default()
}

fn wide_tab(columns: Option<u32>, x: u32) -> Value {
    let mut t = json!({ "id": "wide", "name": "Wide", "rows": 4, "widgets": [
        { "id": "far", "kind": "lamp", "x": x, "y": 2, "w": 6, "h": 2, "bind": { "kind": "toggle", "id": "gear", "invert": true }, "look": "square" },
    ] });
    if let Some(c) = columns {
        t["columns"] = json!(c);
    }
    t
}

fn strict(t: &Value) -> Vec<String> {
    check_tab(t, &known(), true).problems
}

fn store_with(text: &str) -> (tempfile::TempDir, std::path::PathBuf, DashboardStore) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("dashboards.json");
    std::fs::write(&file, text).unwrap();
    let store = DashboardStore::new(Some(file.clone()));
    (dir, file, store)
}

#[test]
fn a_0_1_1_file_opens_and_writes_back_unchanged() {
    let (_dir, file, store) = store_with(FILE_0_1_1.as_str());
    assert_eq!(store.file_problem(), None);
    assert_eq!(to_pretty_text(&store.file()), FILE_0_1_1.as_str());
    assert!(store.all_tabs().iter().all(|t| t.columns == COLUMNS));

    let mfd = store.tab("mfd").unwrap();
    assert_eq!(
        store.save_tab(&to_js_value(&mfd), &known()).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), FILE_0_1_1.as_str());

    let export = to_js_value(&store.get());
    assert_eq!(export["schemaVersion"], 1);
    assert!(!to_pretty_text(&export).contains("columns"));
}

#[test]
fn a_tab_is_checked_against_its_own_columns() {
    assert_eq!(strict(&wide_tab(Some(40), 30)), Vec::<String>::new());
    assert_eq!(
        strict(&wide_tab(None, 30)),
        ["Tab \"Wide\", widget 1 (\"far\"): it does not fit the 24 x 48 grid"]
    );
    assert_eq!(
        strict(&wide_tab(Some(34), 30)),
        ["Tab \"Wide\", widget 1 (\"far\"): it does not fit the 34 x 48 grid"]
    );
    assert_eq!(
        strict(&wide_tab(Some(MAX_COLUMNS), 90)),
        Vec::<String>::new()
    );
    for bad in [json!(23), json!(97), json!(30.5), json!("30"), Value::Null] {
        let mut t = wide_tab(None, 0);
        t["columns"] = bad.clone();
        assert_eq!(
            strict(&t),
            ["Tab \"Wide\": columns must be a whole number from 24 to 96"],
            "{bad}"
        );
    }
}

#[test]
fn a_tab_within_24_columns_writes_the_old_format() {
    let tab = check_tab(&wide_tab(Some(24), 0), &known(), true)
        .tab
        .unwrap();
    assert_eq!(tab.columns, COLUMNS);
    let written = to_js_value(&tab);
    assert_eq!(written.get("columns"), None);
    assert_eq!(written, wide_tab(None, 0));

    let (_dir, file, store) = store_with(FILE_0_1_1.as_str());
    assert!(
        store
            .save_tab(&wide_tab(Some(24), 0), &known())
            .unwrap()
            .is_empty()
    );
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(on_disk["schemaVersion"], FILE_SCHEMA_VERSION);
    assert_eq!(to_js_value(&store.get())["schemaVersion"], SCHEMA_VERSION);
}

#[test]
fn a_wide_tab_marks_the_export_and_the_file_with_the_newer_versions() {
    let (_dir, file, store) = store_with(FILE_0_1_1.as_str());
    assert!(
        store
            .save_tab(&wide_tab(Some(40), 30), &known())
            .unwrap()
            .is_empty()
    );
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(on_disk["schemaVersion"], WIDE_FILE_SCHEMA_VERSION);
    let export = to_js_value(&store.get());
    assert_eq!(export["schemaVersion"], WIDE_SCHEMA_VERSION);
    let wide = export["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "wide")
        .unwrap();
    assert_eq!(wide["columns"], 40);
    let keys: Vec<&str> = wide
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["id", "name", "columns", "rows", "widgets"]);

    // The file reads back as it was written.
    let again = DashboardStore::new(Some(file.clone()));
    assert_eq!(again.file_problem(), None);
    assert_eq!(again.file(), store.file());

    // Back within 24 columns, both versions are 0.1.1's again.
    assert!(
        store
            .save_tab(&wide_tab(None, 0), &known())
            .unwrap()
            .is_empty()
    );
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(on_disk["schemaVersion"], FILE_SCHEMA_VERSION);
    assert_eq!(to_js_value(&store.get())["schemaVersion"], SCHEMA_VERSION);
}

#[test]
fn export_and_import_round_trip_wide_and_narrow() {
    for tab in [wide_tab(Some(40), 30), wide_tab(None, 18)] {
        let (_dir, _file, store) = store_with(FILE_0_1_1.as_str());
        assert!(store.save_tab(&tab, &known()).unwrap().is_empty());
        let text = to_pretty_text(&store.get());
        let (read, summary) = read_dashboard(Some(&serde_json::from_str(&text).unwrap()), &known());
        assert!(summary.ok, "{summary:?}");
        assert_eq!(summary.newer_version, None);
        assert_eq!(summary.skipped, Vec::<String>::new());
        let read = read.unwrap();
        assert_eq!(read, store.get());
        assert_eq!(to_pretty_text(&read), text);
    }
}

#[test]
fn a_file_newer_than_the_wide_version_is_still_refused() {
    let (_dir, file, store) = store_with(r#"{ "schemaVersion": 6, "dashboards": [] }"#);
    assert!(store.file_problem().unwrap().contains("reads up to 5"));
    store.add_tab(None).unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        r#"{ "schemaVersion": 6, "dashboards": [] }"#
    );
    let (_, summary) = read_dashboard(
        Some(&json!({ "schemaVersion": 6, "tabs": [wide_tab(Some(40), 30)] })),
        &known(),
    );
    assert_eq!(summary.newer_version, Some(6.into()));
}

/// dashboards.json as 0.2 wrote it: tabs whose saved rows (Min rows) are past their widgets, and
/// a wide tab grown by a drop past the bottom.
static FILE_0_2: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    super::tests::without_the_five(include_str!("fixtures/dashboards-0.2.json"))
});
static FILE_0_2_WIDE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    super::tests::without_the_five(include_str!("fixtures/dashboards-0.2-wide.json"))
});

fn reach_rows(tab: &Tab) -> u32 {
    tab.widgets
        .iter()
        .map(|w| w.y + w.h)
        .max()
        .unwrap_or(0)
        .max(MIN_ROWS)
}

#[test]
fn a_0_2_file_opens_with_its_rows_following_the_widgets() {
    for text in [FILE_0_2.as_str(), FILE_0_2_WIDE.as_str()] {
        let (_dir, _file, store) = store_with(text);
        assert_eq!(store.file_problem(), None);
        let raw: Value = serde_json::from_str(text).unwrap();
        let saved = raw["dashboards"][0]["tabs"].as_array().unwrap();
        let tabs = store.all_tabs();
        assert_eq!(tabs.len(), saved.len());
        for (tab, saved) in tabs.iter().zip(saved) {
            assert_eq!(
                tab.widgets.len(),
                saved["widgets"].as_array().unwrap().len()
            );
            assert_eq!(tab.rows, reach_rows(tab), "{}", tab.id);
        }
    }
    let (_dir, _file, store) = store_with(FILE_0_2.as_str());
    assert_eq!(
        store.all_tabs().iter().map(|t| t.rows).collect::<Vec<_>>(),
        [13, 13, 5, 5]
    );
}

#[test]
fn min_rows_left_high_by_a_drop_past_the_bottom_no_longer_holds_the_grid() {
    let mut raw: Value = serde_json::from_str(FILE_0_2_WIDE.as_str()).unwrap();
    raw["dashboards"][0]["tabs"][0]["rows"] = json!(MAX_ROWS);
    let (_dir, file, store) = store_with(&to_pretty_text(&raw));
    assert_eq!(store.file_problem(), None);
    let main = store.tab("main").unwrap();
    assert_eq!(main.rows, 28);

    // A page save carries any rows value, or none; the tab takes its widgets' rows.
    let mut page = to_js_value(&main);
    for rows in [json!(MAX_ROWS), json!(2), json!("x"), Value::Null] {
        page["rows"] = rows.clone();
        assert_eq!(
            store.save_tab(&page, &known()).unwrap(),
            Vec::<String>::new(),
            "{rows}"
        );
    }
    page.as_object_mut().unwrap().remove("rows");
    assert_eq!(
        store.save_tab(&page, &known()).unwrap(),
        Vec::<String>::new()
    );
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(on_disk["dashboards"][0]["tabs"][0]["rows"], 28);
}

fn build(version: &str, commit: &str, at: &str) -> crate::build_info::Build {
    crate::build_info::Build {
        version: version.into(),
        commit: commit.into(),
        built_at: at.into(),
    }
}

#[test]
fn an_export_is_named_for_its_dashboard_and_records_its_build() {
    let (_dir, _file, store) = store_with(FILE_0_2.as_str());
    let me = build("0.3.0", "a1b2c3d", "2026-12-20T09:14Z");
    let (name, file) = export_file("Main", &store.get(), &me);
    assert_eq!(name, "Hardpoint dashboard - Main.json");
    let keys: Vec<&str> = file
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(&keys[..2], ["schemaVersion", "build"]);
    assert_eq!(
        file["build"],
        json!({ "version": "0.3.0", "commit": "a1b2c3d", "builtAt": "2026-12-20T09:14Z" })
    );

    // The same build reads it back whole, with nothing skipped and no warning.
    let (read, summary) = read_dashboard_as(Some(&file), &known(), &me);
    assert!(summary.ok, "{summary:?}");
    assert_eq!(summary.skipped, Vec::<String>::new());
    assert_eq!(summary.newer_build, None);
    assert_eq!(read.unwrap(), store.get());

    // An older build says the file is from a newer one; a 0.2 export has no stamp and is not.
    let older = build("0.2.0", "c3d4e5f", "2026-12-18T10:00Z");
    let (_, summary) = read_dashboard_as(Some(&file), &known(), &older);
    assert!(summary.ok);
    assert_eq!(
        summary.newer_build.as_deref(),
        Some("0.3.0 (a1b2c3d 2026-12-20 09:14 UTC)")
    );
    let plain = to_js_value(&store.get());
    assert_eq!(
        read_dashboard_as(Some(&plain), &known(), &older)
            .1
            .newer_build,
        None
    );
}

#[test]
fn export_file_names_keep_to_what_windows_allows() {
    let dash = DashboardStore::new(None).get();
    let me = build("0.3.0", "a", "2026-12-20T09:14Z");
    let name = |n: &str| export_file(n, &dash, &me).0;
    assert_eq!(
        name("Cutlass: MFD <left>"),
        "Hardpoint dashboard - Cutlass MFD left.json"
    );
    assert_eq!(
        name("a/b\\c|d?e*f\"g"),
        "Hardpoint dashboard - a b c d e f g.json"
    );
    assert_eq!(name("trailing... "), "Hardpoint dashboard - trailing.json");
    assert_eq!(name("  "), "Hardpoint dashboard.json");
    assert_eq!(name("??"), "Hardpoint dashboard.json");
    let long = name(&"x".repeat(200));
    assert_eq!(long.len(), "Hardpoint dashboard - .json".len() + 60);
}
