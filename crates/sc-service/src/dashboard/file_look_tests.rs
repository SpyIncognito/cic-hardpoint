//! A dashboard holding a widget drawn from a file: version 4 on disk and 3 in an export, a
//! backup before the first write of a newer version (3 or 4), and every other board written as
//! before.

use std::fs;

use serde_json::{Value, json};

use super::store::utc_date;
use super::*;
use crate::json::to_js_value;

static FILE_0_2: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    super::tests::without_the_five(include_str!("fixtures/dashboards-0.2.json"))
});

/// What 0.3.0 knows, as its constants were: it refuses a dashboards.json above
/// WIDE_FILE_SCHEMA_VERSION, and imports an export above WIDE_SCHEMA_VERSION only after a
/// confirm, without the widgets it does not know.
const READ_BY_0_3_0_FILE: u64 = 3;
const READ_BY_0_3_0_EXPORT: u64 = 2;

fn file_tab() -> Value {
    json!({ "id": "files", "name": "Files", "rows": 4, "widgets": [
        { "id": "rocker", "kind": "file", "x": 0, "y": 0, "w": 4, "h": 2,
          "bind": { "kind": "file", "id": "nav-rocker" }, "look": "file" },
    ] })
}

fn plain_tab() -> Value {
    json!({ "id": "files", "name": "Files", "rows": 4, "widgets": [
        { "id": "speed", "kind": "lamp", "x": 0, "y": 0, "w": 3, "h": 2,
          "bind": { "kind": "toggle", "id": "gear", "invert": true }, "look": "square" },
    ] })
}

fn store_with(text: &str) -> (tempfile::TempDir, std::path::PathBuf, DashboardStore) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("dashboards.json");
    fs::write(&file, text).unwrap();
    let store = DashboardStore::new(Some(file.clone()));
    (dir, file, store)
}

fn today() -> String {
    utc_date(std::time::SystemTime::now())
}

fn on_disk(file: &std::path::Path) -> Value {
    serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
}

#[test]
fn a_file_widget_is_read_with_its_kind_look_and_bind() {
    let check = check_tab(&file_tab(), &Known::default(), true);
    assert_eq!(check.problems, Vec::<String>::new());
    let tab = check.tab.unwrap();
    assert!(tab.has_file_look());
    assert_eq!(to_js_value(&tab)["widgets"][0], file_tab()["widgets"][0]);

    let mut bad = file_tab();
    bad["widgets"][0]["bind"]["id"] = json!("../up");
    let problems = check_tab(&bad, &Known::default(), true).problems;
    assert!(
        problems.iter().any(|p| p.contains("not a plain id")),
        "{problems:?}"
    );
    // The page's kind list is unchanged.
    assert!(to_js_value(&KindTable).get("file").is_none());
    assert_eq!(kind_def("file"), Some(&FILE_KIND));
}

#[test]
fn a_board_without_file_widgets_writes_what_it_wrote_before() {
    let (dir, file, store) = store_with(FILE_0_2.as_str());
    assert!(
        store
            .save_tab(&plain_tab(), &Known::default())
            .unwrap()
            .is_empty()
    );
    assert_eq!(on_disk(&file)["schemaVersion"], FILE_SCHEMA_VERSION);
    assert_eq!(to_js_value(&store.get())["schemaVersion"], SCHEMA_VERSION);
    assert!(!versioned_bak_path(&file, 2, &today()).exists());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn the_first_version_4_write_keeps_the_file_before_it() {
    let (_dir, file, store) = store_with(FILE_0_2.as_str());
    assert!(
        store
            .save_tab(&file_tab(), &Known::default())
            .unwrap()
            .is_empty()
    );
    let written = on_disk(&file);
    assert_eq!(written["schemaVersion"], FILE_LOOK_FILE_SCHEMA_VERSION);
    let bak = versioned_bak_path(&file, 2, &today());
    assert_eq!(fs::read_to_string(&bak).unwrap(), FILE_0_2.as_str());

    let export = to_js_value(&store.get());
    assert_eq!(export["schemaVersion"], FILE_LOOK_SCHEMA_VERSION);
    let (read, summary) = read_dashboard(Some(&export), &Known::default());
    assert_eq!(summary.newer_version, None);
    assert!(read.unwrap().tabs.iter().any(Tab::has_file_look));

    // Later writes leave the backup alone, and this build reads its own file back whole.
    assert!(
        store
            .set_cell(Some(&json!(64)))
            .unwrap()
            .problems
            .is_empty()
    );
    assert_eq!(fs::read_to_string(&bak).unwrap(), FILE_0_2.as_str());
    let again = DashboardStore::new(Some(file.clone()));
    assert_eq!(again.file_problem(), None);
    assert_eq!(again.file(), store.file());
}

#[test]
fn taking_the_last_file_widget_off_writes_version_2_again() {
    let (_dir, file, store) = store_with(FILE_0_2.as_str());
    store.save_tab(&file_tab(), &Known::default()).unwrap();
    store.save_tab(&plain_tab(), &Known::default()).unwrap();
    assert_eq!(on_disk(&file)["schemaVersion"], FILE_SCHEMA_VERSION);
}

#[test]
fn what_this_build_writes_is_newer_than_0_3_0_reads() {
    assert!(u64::from(FILE_LOOK_FILE_SCHEMA_VERSION) > READ_BY_0_3_0_FILE);
    assert!(u64::from(FILE_LOOK_SCHEMA_VERSION) > READ_BY_0_3_0_EXPORT);
    assert_eq!(u64::from(WIDE_FILE_SCHEMA_VERSION), READ_BY_0_3_0_FILE);
    assert_eq!(u64::from(WIDE_SCHEMA_VERSION), READ_BY_0_3_0_EXPORT);
}

#[test]
fn a_file_newer_than_version_5_is_never_read_or_written_over() {
    let mut newer: Value = serde_json::from_str(FILE_0_2.as_str()).unwrap();
    newer["schemaVersion"] = json!(6);
    let text = newer.to_string();
    let (dir, file, store) = store_with(&text);
    assert!(store.file_problem().unwrap().contains("reads up to 5"));
    store.save_tab(&file_tab(), &Known::default()).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_file_widgets_options_are_kept_and_other_widgets_refuse_them() {
    let mut tab = file_tab();
    tab["widgets"][0]["options"] = json!({ "orientation": "vertical", "iconColours": "file" });
    let check = check_tab(&tab, &Known::default(), true);
    assert_eq!(check.problems, Vec::<String>::new());
    assert_eq!(
        to_js_value(&check.tab.unwrap())["widgets"][0]["options"],
        json!({ "orientation": "vertical", "iconColours": "file" })
    );

    let (_dir, file, store) = store_with(FILE_0_2.as_str());
    assert!(store.save_tab(&tab, &Known::default()).unwrap().is_empty());
    let written = on_disk(&file);
    assert_eq!(written["schemaVersion"], FILE_LOOK_FILE_SCHEMA_VERSION);
    let saved = written["dashboards"][0]["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "files")
        .unwrap();
    assert_eq!(saved["widgets"][0]["options"]["orientation"], "vertical");

    for (options, reason) in [
        (
            json!({ "orientation": "diagonal" }),
            "orientation must be horizontal or vertical",
        ),
        (
            json!({ "iconColours": 1 }),
            "iconColours must be theme or file",
        ),
        (
            json!({ "colour-x": 3 }),
            "option \"colour-x\" is not one of the widget's number options",
        ),
        (
            json!("vertical"),
            "options may hold only orientation, iconColours and the widget's number options",
        ),
    ] {
        let mut bad = file_tab();
        bad["widgets"][0]["options"] = options;
        let problems = check_tab(&bad, &Known::default(), true).problems;
        assert!(problems.iter().any(|p| p.contains(reason)), "{problems:?}");
    }
    let mut plain = plain_tab();
    plain["widgets"][0]["options"] = json!({ "orientation": "vertical" });
    let problems = check_tab(&plain, &Known::default(), true).problems;
    assert!(
        problems
            .iter()
            .any(|p| p.contains("options are for widgets drawn from files")),
        "{problems:?}"
    );
}

fn native_tab() -> Value {
    json!({ "id": "files", "name": "Files", "rows": 4, "widgets": [
        { "id": "eject", "kind": "action", "x": 0, "y": 0, "w": 2, "h": 2,
          "bind": { "kind": "action", "id": "v_eject" }, "look": "square" },
        { "id": "seq", "kind": "sequence", "x": 2, "y": 0, "w": 2, "h": 2,
          "bind": { "kind": "sequence", "id": "start" }, "look": "square" },
        { "id": "locks", "kind": "ports", "x": 4, "y": 0, "w": 5, "h": 2,
          "bind": { "kind": "ports" }, "look": "switch" },
        { "id": "rocker", "kind": "file", "x": 0, "y": 2, "w": 4, "h": 2,
          "bind": { "kind": "file", "id": "nav-rocker" }, "look": "file" },
    ] })
}

#[test]
fn a_board_widget_saved_with_a_hold_loads_and_the_next_save_drops_it() {
    let mut tab = native_tab();
    // Hold is the JSON's alone now: a hold this branch once saved, of any form, is dropped unread.
    let holds = [json!(false), json!(true), json!("yes"), json!(true)];
    for (w, hold) in holds.iter().enumerate() {
        tab["widgets"][w]["options"] = json!({ "hold": hold });
    }
    tab["widgets"][3]["options"]["orientation"] = json!("vertical");
    let known = Known {
        sequences: Some(["start".to_owned()].into()),
        ..Known::default()
    };
    let check = check_tab(&tab, &known, true);
    assert_eq!(check.problems, Vec::<String>::new());
    let checked = to_js_value(&check.tab.unwrap());
    for w in 0..3 {
        assert!(checked["widgets"][w].get("options").is_none(), "{w}");
    }
    assert_eq!(
        checked["widgets"][3]["options"],
        json!({ "orientation": "vertical" })
    );

    let (_dir, file, store) = store_with(FILE_0_2.as_str());
    assert!(store.save_tab(&tab, &known).unwrap().is_empty());
    let saved = on_disk(&file)["dashboards"][0]["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "files")
        .unwrap()
        .clone();
    assert!(!saved.to_string().contains("\"hold\""), "{saved}");
}

#[test]
fn a_dashboards_file_moved_away_while_running_leaves_nothing_to_back_up() {
    let (_dir, file, store) = store_with(FILE_0_2.as_str());
    fs::remove_file(&file).unwrap();
    assert!(
        store
            .save_tab(&file_tab(), &Known::default())
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        on_disk(&file)["schemaVersion"],
        FILE_LOOK_FILE_SCHEMA_VERSION
    );
    assert!(!versioned_bak_path(&file, 2, &today()).exists());
}

#[test]
fn a_backup_from_before_version_4_is_never_written_over() {
    let (dir, file, store) = store_with(FILE_0_2.as_str());
    store.save_tab(&file_tab(), &Known::default()).unwrap();
    store.save_tab(&plain_tab(), &Known::default()).unwrap();
    assert_ne!(fs::read_to_string(&file).unwrap(), FILE_0_2.as_str());
    store.save_tab(&file_tab(), &Known::default()).unwrap();
    assert_eq!(
        fs::read_to_string(versioned_bak_path(&file, 2, &today())).unwrap(),
        FILE_0_2.as_str()
    );
    let names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(!names.iter().any(|n| n.ends_with(".tmp")), "{names:?}");
}

#[test]
fn the_backup_date_is_the_utc_day() {
    use std::time::{Duration, UNIX_EPOCH};
    assert_eq!(utc_date(UNIX_EPOCH), "1970-01-01");
    assert_eq!(
        utc_date(UNIX_EPOCH + Duration::from_secs(1_798_329_599)),
        "2026-12-26"
    );
    assert_eq!(
        utc_date(UNIX_EPOCH + Duration::from_secs(951_782_400)),
        "2000-02-29"
    );
}

#[test]
fn a_file_widgets_number_options_are_kept_clamped_to_the_files_range() {
    let declared: NumberOptions = [("warnBelow".to_owned(), (5.0, 60.0))].into();
    let known = Known {
        widget_numbers: Some([("nav-rocker".to_owned(), declared)].into()),
        ..Known::default()
    };
    let options_of = |options: Value, known: &Known| {
        let mut tab = file_tab();
        tab["widgets"][0]["options"] = options;
        let check = check_tab(&tab, known, true);
        let kept = check
            .tab
            .map(|t| to_js_value(&t)["widgets"][0]["options"].clone());
        (kept, check.problems)
    };

    let (kept, problems) = options_of(
        json!({ "orientation": "vertical", "warnBelow": 25 }),
        &known,
    );
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(
        kept,
        Some(json!({ "orientation": "vertical", "warnBelow": 25 }))
    );
    for (given, clamped) in [
        (json!(2), json!(5)),
        (json!(99.5), json!(60)),
        (json!(7.5), json!(7.5)),
    ] {
        let (kept, problems) = options_of(json!({ "warnBelow": given }), &known);
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(kept, Some(json!({ "warnBelow": clamped })), "{given}");
    }

    for (options, reason) in [
        (
            json!({ "warnAbove": 25 }),
            "option \"warnAbove\" is not one of the widget's number options",
        ),
        (
            json!({ "warnBelow": "25" }),
            "option \"warnBelow\" must be a number, at most 1e6 either side",
        ),
        (
            json!({ "warnBelow": null }),
            "option \"warnBelow\" must be a number, at most 1e6 either side",
        ),
        (
            json!({ "warnBelow": 1e7 }),
            "option \"warnBelow\" must be a number, at most 1e6 either side",
        ),
        (
            json!({ "__proto__": 1 }),
            "option \"__proto__\" is not one of the widget's number options",
        ),
    ] {
        let (_, problems) = options_of(options.clone(), &known);
        assert!(
            problems.iter().any(|p| p.contains(reason)),
            "{options} {problems:?}"
        );
    }

    // A widget whose file is not loaded keeps any well-formed number, unclamped.
    let (kept, problems) = options_of(json!({ "warnAbove": 99 }), &Known::default());
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(kept, Some(json!({ "warnAbove": 99 })));
    for name in ["9lives", "has-dash", &"x".repeat(33)] {
        let (_, problems) = options_of(json!({ name: 1 }), &Known::default());
        assert!(
            problems
                .iter()
                .any(|p| p.contains("is not one of the widget's number options")),
            "{name}"
        );
    }

    let (_dir, file, store) = store_with(FILE_0_2.as_str());
    let mut tab = file_tab();
    tab["widgets"][0]["options"] = json!({ "warnBelow": 70 });
    assert!(store.save_tab(&tab, &known).unwrap().is_empty());
    let written = on_disk(&file);
    assert_eq!(written["schemaVersion"], FILE_LOOK_FILE_SCHEMA_VERSION);
    let saved = written["dashboards"][0]["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "files")
        .unwrap();
    assert_eq!(
        saved["widgets"][0]["options"]["warnBelow"].as_f64(),
        Some(60.0)
    );
}

fn wide_tab() -> Value {
    json!({ "id": "wide", "name": "Wide", "columns": 40, "rows": 4, "widgets": [
        { "id": "far", "kind": "lamp", "x": 30, "y": 0, "w": 6, "h": 2,
          "bind": { "kind": "toggle", "id": "gear", "invert": true }, "look": "square" },
    ] })
}

/// 0.1.1 reads version 2 only: the first wide tab's version 3 write keeps the file 0.1.1 can go
/// back to, as the version 4 write does.
#[test]
fn the_first_version_3_write_keeps_the_version_2_file() {
    let (_dir, file, store) = store_with(FILE_0_2.as_str());
    assert!(
        store
            .save_tab(&wide_tab(), &Known::default())
            .unwrap()
            .is_empty()
    );
    assert_eq!(on_disk(&file)["schemaVersion"], WIDE_FILE_SCHEMA_VERSION);
    assert_eq!(
        fs::read_to_string(versioned_bak_path(&file, 2, &today())).unwrap(),
        FILE_0_2.as_str()
    );
}

#[test]
fn a_version_3_file_is_kept_before_version_4_and_not_before_another_version_3_write() {
    let (dir, file, _) = store_with(FILE_0_2.as_str());
    DashboardStore::new(Some(file.clone()))
        .save_tab(&wide_tab(), &Known::default())
        .unwrap();
    fs::remove_file(versioned_bak_path(&file, 2, &today())).unwrap();

    let store = DashboardStore::new(Some(file.clone()));
    assert!(
        store
            .set_cell(Some(&json!(64)))
            .unwrap()
            .problems
            .is_empty()
    );
    assert_eq!(on_disk(&file)["schemaVersion"], WIDE_FILE_SCHEMA_VERSION);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "no copy");
    let v3 = fs::read_to_string(&file).unwrap();

    store.save_tab(&file_tab(), &Known::default()).unwrap();
    assert_eq!(
        on_disk(&file)["schemaVersion"],
        FILE_LOOK_FILE_SCHEMA_VERSION
    );
    assert_eq!(
        fs::read_to_string(versioned_bak_path(&file, 3, &today())).unwrap(),
        v3
    );
}
