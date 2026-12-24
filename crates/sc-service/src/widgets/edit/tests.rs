use std::fs;

use serde_json::{Value, json};

use super::super::WidgetLibrary;

const MINE: &str = r#"{ "format": 3, "widgets": { "my-speed": { "name": "My speed",
    "data": "ship.speed", "types": { "*": {} } } } }"#;

/// A settings folder with one player file, widgets/mine.json, holding "my-speed".
fn folder() -> (tempfile::TempDir, WidgetLibrary) {
    let dir = tempfile::tempdir().unwrap();
    let widgets = dir.path().join("widgets");
    fs::create_dir_all(&widgets).unwrap();
    fs::write(widgets.join("mine.json"), MINE).unwrap();
    let lib = WidgetLibrary::new(Some(widgets));
    (dir, lib)
}

fn reasons(errors: &[super::LoadError]) -> String {
    errors
        .iter()
        .map(|e| format!("[{}] {}", e.key, e.reason))
        .collect::<Vec<_>>()
        .join("; ")
}

#[tokio::test]
async fn a_built_in_widget_is_copied_into_a_file_of_the_players_and_loads() {
    let (dir, lib) = folder();
    let text = lib.duplicate("master_mode", "my-mode").await.unwrap();
    let copy: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(copy["format"], 3);
    assert_eq!(copy["widgets"]["my-mode"]["name"], "NAV / SCM copy");
    assert_eq!(copy["widgets"]["my-mode"]["data"], "master_mode");
    let on_disk = fs::read_to_string(dir.path().join("widgets/my-mode.json")).unwrap();
    assert_eq!(on_disk, text);
    let w = lib
        .snapshot()
        .v3
        .widget("my-mode")
        .cloned()
        .expect("the copy loads");
    assert_eq!(w.source, super::Source::Player);
    assert!(
        lib.snapshot().v3.widget("master_mode").is_some(),
        "the built-in stays"
    );
}

#[tokio::test]
async fn a_generated_widget_is_copied_from_what_its_entry_gives_it() {
    let (_dir, lib) = folder();
    let text = lib.duplicate("v_eject", "my-eject").await.unwrap();
    let copy: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(copy["widgets"]["my-eject"]["data"], "v_eject");
    assert!(lib.snapshot().v3.widget("my-eject").is_some());
}

#[tokio::test]
async fn a_copy_never_takes_an_id_in_use_nor_one_with_a_path_in_it() {
    let (dir, lib) = folder();
    for to in ["my-speed", "master_mode", "../x", "a/b", ""] {
        let e = lib.duplicate("master_mode", to).await.unwrap_err();
        assert!(!e.is_empty(), "{to}");
    }
    let mut names: Vec<_> = fs::read_dir(dir.path().join("widgets"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["mine.json"]);
}

#[tokio::test]
async fn the_source_is_the_players_file_or_a_built_in_widget_as_a_file_of_its_own() {
    let (_dir, lib) = folder();
    let own = lib.source("my-speed").unwrap();
    assert_eq!((own.text.as_str(), own.built_in), (MINE, false));
    let built_in = lib.source("master_mode").unwrap();
    assert!(built_in.built_in);
    let file: Value = serde_json::from_str(&built_in.text).unwrap();
    assert_eq!(file["widgets"]["master_mode"]["data"], "master_mode");
    assert!(lib.source("ghost").is_err());
}

#[tokio::test]
async fn a_save_the_load_would_refuse_leaves_the_file_as_it_was() {
    let (dir, lib) = folder();
    let file = dir.path().join("widgets/mine.json");
    for bad in [
        "not json".to_owned(),
        json!({ "format": 2, "widgets": {} }).to_string(),
        json!({ "format": 3, "widgets": { "master_mode": { "data": "master_mode" } } }).to_string(),
    ] {
        let e = lib.save("my-speed", &bad).await.unwrap_err();
        assert!(!reasons(&e).is_empty(), "{bad}");
        assert_eq!(fs::read_to_string(&file).unwrap(), MINE);
    }
    let names: Vec<_> = fs::read_dir(dir.path().join("widgets"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["mine.json"], "no temporary file is left");
}

#[tokio::test]
async fn a_good_save_replaces_the_file_and_reloads() {
    let (dir, lib) = folder();
    let good = MINE.replace("My speed", "Speed, mine");
    lib.save("my-speed", &good).await.unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("widgets/mine.json")).unwrap(),
        good
    );
    assert_eq!(
        lib.snapshot().v3.widget("my-speed").unwrap().name,
        "Speed, mine"
    );
}

#[tokio::test]
async fn built_in_widgets_are_read_but_never_saved() {
    let (_dir, lib) = folder();
    let e = lib.save("master_mode", MINE).await.unwrap_err();
    assert!(reasons(&e).contains("duplicate it"), "{}", reasons(&e));
}

#[cfg(unix)]
#[tokio::test]
async fn a_player_file_that_is_a_link_is_never_read() {
    let dir = tempfile::tempdir().unwrap();
    let widgets = dir.path().join("widgets");
    fs::create_dir_all(&widgets).unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("x.json"), MINE).unwrap();
    std::os::unix::fs::symlink(outside.path().join("x.json"), widgets.join("mine.json")).unwrap();
    let lib = WidgetLibrary::new(Some(widgets));
    assert!(lib.snapshot().v3.widget("my-speed").is_none());
    let report = &lib.snapshot().v3.report;
    assert!(
        report
            .iter()
            .any(|f| f.file == "widgets/mine.json" && f.reason.contains("link")),
        "{report:?}"
    );
}
