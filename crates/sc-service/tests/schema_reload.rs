//! One Reload picks up `catalog/schema-additions.json` with every other file. A file of its own,
//! so its own process: the schema is the process's.

use std::fs;

use serde_json::json;

use sc_service::widgets::WidgetLibrary;

#[tokio::test]
async fn a_schema_addition_and_its_value_written_while_the_app_runs_decode_after_one_reload() {
    let settings = tempfile::tempdir().unwrap();
    let shipped = tempfile::tempdir().unwrap();
    let widgets = settings.path().join("widgets");
    fs::create_dir_all(&widgets).unwrap();
    fs::create_dir_all(settings.path().join("catalog")).unwrap();
    let library = WidgetLibrary::reading(Some(shipped.path().to_owned()), Some(widgets));
    let settings_message = || sc_game::schema::message("VehicleFlightSettings");
    assert!(settings_message().get_field_by_name("auto_land").is_none());

    fs::write(
        settings.path().join("catalog/schema-additions.json"),
        r#"[{ "message": "VehicleFlightSettings", "name": "auto_land", "number": 900, "type": "bool" }]"#,
    )
    .unwrap();
    fs::write(
        settings.path().join("actions.json"),
        r#"{ "format": 3, "data": { "ship.auto_land": { "label": "Auto land", "short": "ALND",
            "kind": "bool", "dataKind": "flag", "path": "vehicle.state.flight.settings.auto_land" } } }"#,
    )
    .unwrap();
    let loaded = library.reload().await;
    assert!(
        loaded
            .errors
            .iter()
            .all(|e| !e.file.ends_with("schema-additions.json")),
        "no restart is asked for: {:?}",
        loaded.errors
    );
    assert_eq!(
        settings_message()
            .get_field_by_name("auto_land")
            .map(|f| f.number()),
        Some(900)
    );
    assert!(library.current().player.value("ship.auto_land").is_some());

    // The frame shape has the new field, and a recording still never carries it.
    let read = sc_game::schema::from_json(settings_message(), &json!({ "auto_land": true }));
    assert_eq!(
        sc_game::schema::to_json(&read.unwrap()),
        json!({ "auto_land": true })
    );
    let frame =
        json!({ "vehicle": { "state": { "flight": { "settings": { "auto_land": true } } } } });
    let scrubbed = sc_game::scrub_frame(&frame);
    assert_eq!(
        scrubbed.pointer("/vehicle/state/flight/settings"),
        Some(&json!({}))
    );

    // Taken out again: the next Reload drops it from the schema.
    fs::remove_file(settings.path().join("catalog/schema-additions.json")).unwrap();
    library.reload().await;
    assert!(settings_message().get_field_by_name("auto_land").is_none());
}
