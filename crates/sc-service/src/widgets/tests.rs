//! The widget library on format 3: what the player's folder holds, how a press resolves, the last
//! press each control keeps, and the model the pages get.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use super::format3::{Assigned, Level};
use super::{Loaded, WidgetLibrary, loaded_of, read_all};

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The shipped files with a settings folder of the player's.
fn read(settings: &Path) -> (Arc<sc_core::catalog::Catalog>, Arc<Loaded>) {
    let cat = Arc::new(read_all(None, Some(&settings.join("widgets")), None, 0));
    let loaded = loaded_of(&cat).unwrap();
    (cat, loaded)
}

fn shipped() -> WidgetLibrary {
    WidgetLibrary::new(None)
}

fn refused(l: &Loaded) -> Vec<(String, String)> {
    l.v3.refused()
        .map(|f| (f.file.clone(), f.reason.clone()))
        .collect()
}

#[test]
fn a_format_2_widget_in_the_players_folder_is_named_in_the_load_report_and_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let old = r#"{ "format": 2, "widget": { "id": "my.pulse", "name": "My pulse" } }"#;
    write(&dir.path().join("widgets/my-pulse/widget.json"), old);
    write(&dir.path().join("widgets/old.json"), old);
    let (_, l) = read(dir.path());
    let lines = refused(&l);
    assert!(
        lines
            .iter()
            .any(|(f, r)| f == "widgets/my-pulse/widget.json"
                && r.contains("format 1 or 2")
                && r.contains("tools/convert-format3.py")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|(f, r)| f == "widgets/old.json" && r.contains("format 2 file")),
        "{lines:?}"
    );
    assert!(l.v3.widget("my.pulse").is_none());
}

#[test]
fn a_format_3_widget_of_the_players_loads_beside_the_shipped_ones() {
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("widgets/mine.json"),
        r#"{ "format": 3, "widgets": { "my-speed": { "name": "My speed", "data": "ship.speed",
            "types": { "*": {} } } } }"#,
    );
    let (_, l) = read(dir.path());
    assert_eq!(refused(&l), []);
    let w = l.v3.widget("my-speed").expect("the player's widget loads");
    assert_eq!(w.source, super::Source::Player);
    assert!(l.v3.widget("master_mode").is_some());
}

#[test]
fn the_players_actions_json_hold_and_in_seat_reach_the_catalog_every_press_reads() {
    let dir = tempfile::tempdir().unwrap();
    let (before, _) = read(dir.path());
    assert!(before.default_hold("v_eject"));
    write(
        &dir.path().join("actions.json"),
        r#"{ "format": 3, "actions": {
            "v_eject": { "hold": false },
            "v_my_emote": { "label": "My emote", "inSeat": true, "hold": true } } }"#,
    );
    let (after, l) = read(dir.path());
    assert_eq!(refused(&l), []);
    assert!(!after.default_hold("v_eject"));
    assert!(after.default_hold("v_my_emote"));
    assert!(after.action_in_seat("v_my_emote"));
    assert!(after.action_in_seat("v_eject"), "the shipped inSeat stays");
}

/// A player's own data reaches the catalog the telemetry is read through: a list they add, a
/// shipped list and switch mended (decision E), and a value; their old catalog files are named,
/// not read.
#[test]
fn the_players_actions_json_data_reaches_the_catalog_and_old_catalog_files_are_named() {
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("actions.json"),
        r#"{ "format": 3, "data": {
            "my.kills": { "label": "Kills", "short": "KILLS", "dataKind": "list",
                "path": "actor.state.kills", "fields": { "name": "text" }, "shareable": true },
            "weapons": { "path": "weapons.guns" },
            "lights": { "on": "v_lights_on_new" } } }"#,
    );
    write(
        &dir.path().join("catalog/values.json"),
        r#"{ "format": 1, "values": [{ "id": "x.old", "label": "Old", "short": "OLD",
            "kind": "number", "path": "a.b" }] }"#,
    );
    let (cat, l) = read(dir.path());
    let kills = cat
        .list_by_id("my.kills")
        .expect("the player's list is read");
    assert_eq!(kills.path, "actor.state.kills");
    assert!(cat.lists().iter().any(|l| l.id == "my.kills"));
    assert_eq!(cat.list_by_id("weapons").unwrap().path, "weapons.guns");
    assert_eq!(cat.lists().iter().filter(|l| l.id == "weapons").count(), 1);
    let on = cat
        .find_mode("lights")
        .unwrap()
        .position("on")
        .unwrap()
        .set
        .clone();
    assert_eq!(on.as_deref(), Some("v_lights_on_new"));
    assert!(
        cat.mark("lights").is_some(),
        "a mended switch shows its mark"
    );
    assert!(cat.player.value("x.old").is_none());
    let named: Vec<_> = l
        .errors
        .iter()
        .map(|e| (e.file.as_str(), e.reason.as_str()))
        .collect();
    assert_eq!(named.len(), 1, "{named:?}");
    assert_eq!(named[0].0, "catalog/values.json");
    assert!(named[0].1.contains("tools/convert-format3.py player"));
}

/// Decision K, kept: a mended path is not offered to the fleet until the player says so, and
/// `shareable` alone decides it either way.
#[test]
fn a_mended_path_is_shared_only_when_the_players_entry_says_shareable() {
    let dir = tempfile::tempdir().unwrap();
    let (before, _) = read(dir.path());
    assert!(before.is_shareable("ship.speed"));
    write(
        &dir.path().join("actions.json"),
        r#"{ "format": 3, "data": {
            "ship.speed": { "path": "vehicle.state.flight.instruments.airspeed" },
            "ship.hull": { "shareable": false },
            "actor.crime_stat": { "shareable": true } } }"#,
    );
    let (after, l) = read(dir.path());
    assert_eq!(l.errors, []);
    assert!(
        !after.is_shareable("ship.speed"),
        "a mended path waits for the player"
    );
    assert!(!after.is_shareable("ship.hull"));
    assert!(after.is_shareable("actor.crime_stat"));
    write(
        &dir.path().join("actions.json"),
        r#"{ "format": 3, "data": { "ship.speed": {
            "path": "vehicle.state.flight.instruments.airspeed", "shareable": true } } }"#,
    );
    let (again, _) = read(dir.path());
    assert!(again.is_shareable("ship.speed"));
}

/// Data paths are telemetry paths only: an entry naming a source, a file or a log, or a path that
/// is not a telemetry path, is refused by name and never reaches the catalog.
#[test]
fn a_data_entry_naming_a_source_a_file_or_a_log_is_refused_and_never_read() {
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("actions.json"),
        r#"{ "format": 3, "data": {
            "my.log": { "label": "Log", "short": "LOG", "kind": "text", "dataKind": "text",
                "path": "actor.mood", "log": "Game.log" },
            "my.file": { "label": "File", "short": "F", "kind": "text", "dataKind": "text",
                "path": "actor.mood", "file": "C:/notes.txt" },
            "my.source": { "label": "Src", "short": "S", "kind": "text", "dataKind": "text",
                "path": "actor.mood", "source": "gamelog" },
            "my.path": { "label": "Path", "short": "P", "kind": "text", "dataKind": "text",
                "path": "../logs/Game.log" },
            "ship.speed": { "path": "C:/Game.log" } } }"#,
    );
    let (cat, l) = read(dir.path());
    for id in ["my.log", "my.file", "my.source", "my.path"] {
        assert!(cat.player.value(id).is_none(), "{id}");
        assert!(l.v3.widget(id).is_none(), "{id}");
    }
    assert_eq!(
        cat.read_def("ship.speed").unwrap().path,
        "vehicle.state.flight.instruments.speed"
    );
    let lines = refused(&l);
    for (key, why) in [
        ("data.my.log", "\"log\" key is refused"),
        ("data.my.file", "\"file\" key is refused"),
        ("data.my.source", "\"source\" key is refused"),
        ("data.my.path", "is not a telemetry path"),
        ("data.ship.speed", "is not a telemetry path"),
    ] {
        assert!(
            lines
                .iter()
                .any(|(f, r)| f == "actions.json" && r.contains(key) && r.contains(why)),
            "{key}: {lines:?}"
        );
    }
}

#[test]
fn a_press_resolves_from_the_widgets_choice_control_and_state() {
    let lib = shipped();
    let p = lib
        .resolve_press("master_mode", "rocker", None, Some("right"), None)
        .unwrap();
    assert!(
        matches!(&p.send, Assigned::Set { data, position, .. } if data == "master_mode" && position == "scm"),
        "{p:?}"
    );
    assert_eq!(p.key, "master_mode|rocker|main");
    assert!(p.in_seat);
    let atc = lib
        .resolve_press(
            "v_atc_request",
            "action-button",
            None,
            Some("pressed"),
            None,
        )
        .unwrap();
    assert_eq!(
        atc.send,
        Assigned::Action {
            action: "v_atc_request".into()
        }
    );
    assert!(lib.resolve_press("ghost", "", None, None, None).is_err());
    assert!(
        lib.resolve_press("master_mode", "rocker", None, Some("ghost"), None)
            .is_err()
    );
}

#[test]
fn a_board_saved_with_a_format_2_look_presses_through_its_retire_row_or_the_default() {
    let lib = shipped();
    let p = lib
        .resolve_press("master_mode", "no-such-look", None, Some("next"), None)
        .unwrap();
    let w = lib.snapshot().v3.widget("master_mode").unwrap().clone();
    let default = w.default.clone().unwrap_or_else(|| w.choices[0].id.clone());
    assert_eq!(p.key, format!("master_mode|{default}|main"));
}

/// A widget, its type choice, and its main control's states in order, each with whether it sends.
type Cycling = (String, String, Vec<(String, bool)>);

/// A control whose `next` follows the last press: two states or more that send, no single flip.
fn cycling(l: &Loaded) -> Option<Cycling> {
    l.v3.widgets.iter().find_map(|w| {
        w.choices.iter().find_map(|c| {
            let ctl = c.controls.iter().find(|ctl| {
                ctl.name == super::format3::MAIN
                    && ctl.next_send().is_none()
                    && ctl.states.iter().filter(|s| s.can).count() >= 2
            })?;
            let states = ctl.states.iter().map(|s| (s.name.clone(), s.can)).collect();
            Some((w.id.clone(), c.id.clone(), states))
        })
    })
}

/// The first state after `at` that sends.
fn after(states: &[(String, bool)], at: usize) -> &str {
    let n = states.len();
    (1..=n)
        .map(|i| &states[(at + i) % n])
        .find(|(_, can)| *can)
        .map(|(name, _)| name.as_str())
        .unwrap()
}

#[test]
fn next_on_a_control_without_a_reading_goes_round_its_states_from_the_last_press() {
    let lib = shipped();
    let (widget, choice, states) =
        cycling(&lib.snapshot()).expect("a shipped control that cycles by its last press");
    let next = |lib: &WidgetLibrary| {
        lib.resolve_press(&widget, &choice, None, Some("next"), None)
            .unwrap()
    };
    // Nothing pressed yet: the first state is shown, so next is the one after it.
    let first = next(&lib);
    assert_eq!(first.state.as_deref(), Some(after(&states, 0)));
    let at = states
        .iter()
        .position(|(s, _)| Some(s.as_str()) == first.state.as_deref())
        .unwrap();
    lib.set_last_press(&first.key, &states[at].0);
    assert_eq!(next(&lib).state.as_deref(), Some(after(&states, at)));
}

#[test]
fn an_action_sent_from_elsewhere_shows_as_the_controls_last_press() {
    let lib = shipped();
    let l = lib.snapshot();
    let (key, state, action) =
        l.v3.widgets
            .iter()
            .flat_map(|w| w.choices.iter().map(move |c| (w, c)))
            .flat_map(|(w, c)| c.controls.iter().map(move |ctl| (w, c, ctl)))
            .find_map(|(w, c, ctl)| {
                ctl.states.iter().find_map(|s| match &s.send {
                    Assigned::Action { action } if action == "v_lock_all_ports" => Some((
                        format!("{}|{}|{}", w.id, c.id, ctl.name),
                        s.name.clone(),
                        action.clone(),
                    )),
                    _ => None,
                })
            })
            .expect("a shipped control sends the port lock");
    assert_eq!(lib.last_press(&key), None);
    lib.record_sent(&action);
    assert_eq!(lib.last_press(&key), Some(state));
}

#[test]
fn out_of_the_seat_a_seat_controls_last_press_is_forgotten() {
    let lib = shipped();
    lib.set_last_press("master_mode|rocker|main", "right");
    assert_eq!(
        lib.press_states(true)["master_mode|rocker|main"],
        Value::from("right")
    );
    assert_eq!(lib.press_states(false).get("master_mode|rocker|main"), None);
    assert_eq!(lib.last_press("master_mode|rocker|main"), None);
}

#[test]
fn a_value_widget_may_read_a_crewmate_and_a_switch_or_mode_never() {
    let lib = shipped();
    let l = lib.snapshot();
    assert_eq!(
        l.values_shown("ship.speed"),
        Some(vec!["ship.speed".to_owned()])
    );
    assert_eq!(l.values_shown("master_mode"), None);
    assert_eq!(l.values_shown("v_eject"), None);
}

#[test]
fn the_model_is_format_3_with_the_app_icons_scales_and_retire_rows() {
    let cat = Arc::new(read_all(None, None, None, 0));
    let m = crate::json::to_js_value(&super::page_model_in(&cat, false));
    assert_eq!(m["format"], 3);
    assert!(
        m["format3"]["widgets"]
            .as_array()
            .is_some_and(|w| !w.is_empty())
    );
    assert!(
        m["format3"]["generated"]
            .as_array()
            .is_some_and(|w| !w.is_empty())
    );
    assert!(
        m["format3"]["migrations"]
            .as_array()
            .is_some_and(|w| !w.is_empty())
    );
    assert!(m["appIcons"].as_object().is_some_and(|i| !i.is_empty()));
    assert!(m["scales"].as_object().is_some_and(|s| !s.is_empty()));
    assert!(m.get("format2").is_none(), "format 2 is not read");
}

#[test]
fn a_held_flip_follows_the_reading_into_the_action_it_would_send() {
    let lib = shipped();
    let holds = lib.press_holds(&|_| None);
    // With nothing reported nothing holds by a reading.
    assert!(holds.as_object().unwrap().values().all(|v| v == false));
    // Locked, the Toggle key's flip unlocks, and v_unlock_all_doors holds: the page is told it.
    let locked = lib.press_holds(&|d| (d == "door_locks").then(|| "on".to_owned()));
    let key = locked
        .as_object()
        .unwrap()
        .iter()
        .find(|(k, _)| k.starts_with("door_locks|action-button|"))
        .map(|(_, v)| v.clone());
    assert_eq!(key, Some(Value::from("v_unlock_all_doors")));
    let unlocked = lib.press_holds(&|d| (d == "door_locks").then(|| "off".to_owned()));
    assert!(
        unlocked
            .as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| k.starts_with("door_locks|action-button|"))
            .all(|(_, v)| v == false)
    );
}

#[tokio::test]
async fn reload_rereads_the_players_folder() {
    let dir = tempfile::tempdir().unwrap();
    let lib = WidgetLibrary::new(Some(dir.path().join("widgets")));
    assert!(lib.snapshot().v3.widget("my-speed").is_none());
    write(
        &dir.path().join("widgets/mine.json"),
        r#"{ "format": 3, "widgets": { "my-speed": { "name": "My speed", "data": "ship.speed",
            "types": { "*": {} } } } }"#,
    );
    let generation = lib.generation();
    lib.reload().await;
    assert!(lib.snapshot().v3.widget("my-speed").is_some());
    assert_eq!(lib.generation(), generation + 1);
}

#[tokio::test(start_paused = true)]
async fn reloads_are_spaced_and_never_overlap() {
    let lib = Arc::new(shipped());
    let start = tokio::time::Instant::now();
    lib.reload().await;
    lib.reload().await;
    assert!(start.elapsed() >= super::RELOAD_SPACING);
}

#[test]
fn every_shipped_file_loads_with_no_refusal() {
    let (_, l) = read(tempfile::tempdir().unwrap().path());
    let all: Vec<_> =
        l.v3.report
            .iter()
            .filter(|f| f.level == Level::Refused)
            .collect();
    assert_eq!(all, Vec::<&super::format3::Fault>::new());
}

/// Player widget files of `count` widgets each, `files` of them, every widget on ship.speed.
fn big_widget_files(dir: &Path, files: usize, count: usize) -> Vec<String> {
    (0..files)
        .map(|i| {
            let widgets: serde_json::Map<String, Value> = (0..count)
                .map(|j| {
                    let w = serde_json::json!({ "name": format!("Big {i} {j}"),
                        "data": "ship.speed", "types": { "*": {} } });
                    (format!("big-{i}-{j}"), w)
                })
                .collect();
            let rel = format!("widgets/big-{i}.json");
            let file = serde_json::json!({ "format": 3, "widgets": widgets });
            write(&dir.join(&rel), &file.to_string());
            rel
        })
        .collect()
}

/// The list a companion gets stays under [`super::MAX_LIST_BYTES`]: this PC loads every player
/// file, the companion's list leaves out whole each file past the cap, and both load reports name
/// them. Under the cap the companion gets the same load as this PC.
#[test]
fn player_files_past_the_list_cap_load_here_and_are_left_out_of_the_companions_list() {
    let dir = tempfile::tempdir().unwrap();
    let names = big_widget_files(dir.path(), 6, 150);
    let (cat, here) = read(dir.path());
    let there = here.companion.as_deref().expect("past the cap");
    let count = |l: &super::format3::Loaded| {
        l.widgets
            .iter()
            .filter(|w| w.id.starts_with("big-"))
            .count()
    };
    assert_eq!(count(&here.v3), 6 * 150, "this PC loads every file");
    assert!(super::list_bytes(&here.v3) > super::MAX_LIST_BYTES);
    assert!(super::list_bytes(there) <= super::MAX_LIST_BYTES);
    let kept = count(there) / 150;
    assert!(kept > 0 && kept < 6, "{kept}");
    let named = |l: &super::format3::Loaded, level: Level, words: &str| -> Vec<String> {
        l.report
            .iter()
            .filter(|f| f.level == level && f.reason.contains(words))
            .map(|f| f.file.clone())
            .collect()
    };
    assert_eq!(
        named(&here.v3, Level::Note, "is not sent to the companion"),
        names[kept..]
    );
    assert_eq!(
        named(there, Level::Refused, "is not sent to this companion"),
        names[kept..]
    );
    let shipped = shipped().current();
    let shipped = loaded_of(&shipped).unwrap();
    let built_in = |l: &super::format3::Loaded| {
        l.widgets
            .iter()
            .filter(|w| w.source == super::Source::BuiltIn && !w.generated)
            .map(|w| w.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        built_in(there),
        built_in(&shipped.v3),
        "the shipped widgets always fit"
    );
    // The page's model: the companion's is the capped load, this PC's the whole one.
    let mine = sc_core::catalog::reading(&cat, || super::model(&here, false));
    let theirs = sc_core::catalog::reading(&cat, || super::model(&here, true));
    let ids = |m: &super::WidgetsModel| m.format3["widgets"].as_array().unwrap().len();
    assert!(ids(&theirs) < ids(&mine));

    let small = tempfile::tempdir().unwrap();
    big_widget_files(small.path(), 1, 2);
    let (_, l) = read(small.path());
    assert!(l.companion.is_none());
    assert!(std::ptr::eq(l.v3_for(true), l.v3_for(false)));
}

/// docs/widget-format-v3.md tells a player how much of the companion's list is theirs.
#[test]
fn the_shipped_list_leaves_a_player_room_on_a_companion() {
    let lib = shipped();
    let cat = lib.current();
    let l = loaded_of(&cat).unwrap();
    let used = super::list_bytes(&l.v3);
    eprintln!(
        "the shipped list a companion gets: {used} bytes ({} KiB)",
        used / 1024
    );
    assert!(l.companion.is_none());
    assert!(
        super::MAX_LIST_BYTES - used >= 256 * 1024,
        "{} KiB used",
        used / 1024
    );
}
