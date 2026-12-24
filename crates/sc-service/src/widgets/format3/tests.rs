use super::*;

fn shipped() -> Loaded {
    load(&embedded(), &[])
}

fn lines(l: &Loaded, level: Level) -> Vec<String> {
    l.report
        .iter()
        .filter(|f| f.level == level)
        .map(Fault::line)
        .collect()
}

#[test]
fn the_shipped_files_load_with_nothing_refused() {
    let l = shipped();
    assert_eq!(lines(&l, Level::Refused), Vec::<String>::new());
    assert!(l.widgets.len() > 200, "{}", l.widgets.len());
}

#[test]
#[ignore = "prints the load report"]
fn print_report() {
    for f in &shipped().report {
        println!("{:?} {}", f.level, f.line());
    }
}

fn fixture(rel: &str) -> File {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/widgets/format3/fixtures/player");
    File {
        rel: rel.to_owned(),
        bytes: std::fs::read(root.join(rel)).unwrap(),
    }
}

fn samples() -> Loaded {
    let player = [
        "themes.json",
        "actions.json",
        "types.json",
        "widgets/mfd.json",
        "widgets/shield-station.json",
    ];
    load(&embedded(), &player.map(fixture))
}

fn send<'a>(
    l: &'a Loaded,
    widget: &str,
    choice: &str,
    control: &str,
    state: &str,
) -> &'a StateSend {
    let w = l
        .widget(widget)
        .unwrap_or_else(|| panic!("no widget {widget}"));
    let c = w
        .choice(choice)
        .unwrap_or_else(|| panic!("{widget} has no choice {choice}"));
    let c = c.controls.iter().find(|c| c.name == control).unwrap();
    c.states.iter().find(|s| s.name == state).unwrap()
}

#[test]
fn the_player_samples_load_beside_the_shipped_files() {
    let l = samples();
    assert_eq!(lines(&l, Level::Refused), Vec::<String>::new());
    let fire = send(
        &l,
        "x.shield_station",
        "x-shield-station",
        "gimbals",
        "fire",
    );
    assert_eq!(
        fire.send,
        Assigned::Action {
            action: "v_weapon_gimbals_state_toggle".into()
        }
    );
    assert_eq!(fire.from, "widget");
    // A control on a switch slot takes the switch's own on and off by default.
    let on = send(&l, "x.shield_station", "x-shield-station", "power", "on");
    assert!(
        matches!(&on.send, Assigned::Set { data, position, .. } if data == "power.shields" && position == "on"),
        "{on:?}"
    );
    let l1 = send(&l, "x.mfd_settings", "x-mfd", "l1", "off");
    assert!(
        matches!(&l1.send, Assigned::Set { data, position, .. } if data == "proximity" && position == "off"),
        "{l1:?}"
    );
    assert!(l.layers.themes.contains_key("x-amber"));
    let gimbals = &l.layers.actions["v_weapon_gimbals_state_toggle"];
    assert_eq!(gimbals.str("short"), Some("GIMBAL"));
    assert!(gimbals.overridden && !gimbals.repaired);
}

fn player(files: &[(&str, serde_json::Value)]) -> Loaded {
    let files: Vec<File> = files
        .iter()
        .map(|(rel, v)| File {
            rel: (*rel).to_owned(),
            bytes: serde_json::to_vec(v).unwrap(),
        })
        .collect();
    load(&embedded(), &files)
}

fn says(l: &Loaded, level: Level, words: &str) -> bool {
    l.report
        .iter()
        .any(|f| f.level == level && f.line().contains(words))
}

#[test]
fn a_hold_on_one_action_holds_only_the_state_it_enters() {
    let l = player(&[(
        "actions.json",
        serde_json::json!({ "format": 3, "actions": { "v_power_set_thrusters_off": { "hold": true } } }),
    )]);
    let off = send(&l, "power.thrusters", "push-square-latching", "main", "off");
    let on = send(&l, "power.thrusters", "push-square-latching", "main", "on");
    assert!(off.hold, "{off:?}");
    assert!(!on.hold, "{on:?}");
    // Without the player's file neither holds.
    let s = shipped();
    assert!(!send(&s, "power.thrusters", "push-square-latching", "main", "off").hold);
}

#[test]
fn a_hold_key_on_a_widget_is_named_and_has_no_effect() {
    let l = player(&[(
        "widgets/mine.json",
        serde_json::json!({ "format": 3, "widgets": { "x.thr": {
            "name": "Thr", "category": "Power", "data": "power.thrusters", "hold": true,
            "types": { "push-square-latching": { "states": { "on": { "action": "v_power_set_thrusters_on", "hold": true } } } } } } }),
    )]);
    assert!(
        says(&l, Level::Note, "x.thr: its \"hold\" key was dropped"),
        "{:?}",
        lines(&l, Level::Note)
    );
    assert!(says(
        &l,
        Level::Note,
        "x.thr: push-square-latching, state on: its \"hold\" key was dropped"
    ));
    assert!(!send(&l, "x.thr", "push-square-latching", "main", "on").hold);
}

#[test]
fn a_player_file_adds_but_never_replaces_a_shipped_id() {
    let l = player(&[
        (
            "types.json",
            serde_json::json!({ "format": 3, "types": { "lamp": { "fits": ["flag"] } } }),
        ),
        (
            "widgets/mine.json",
            serde_json::json!({ "format": 3, "widgets": { "gear": { "name": "Mine", "data": "gear", "types": { "*": {} } } } }),
        ),
    ]);
    assert!(says(
        &l,
        Level::Refused,
        "lamp is built in; give yours its own name"
    ));
    assert!(says(
        &l,
        Level::Refused,
        "gear is built in; give yours its own name"
    ));
    assert_eq!(l.widget("gear").unwrap().name, "Landing gear");
}

#[test]
fn a_state_named_next_is_refused_by_name() {
    let l = player(&[(
        "types.json",
        serde_json::json!({ "format": 3, "types": { "x-two": { "fits": ["switch"], "states": { "next": { "action": true } } } } }),
    )]);
    assert!(
        says(
            &l,
            Level::Refused,
            "x-two, state next: \"next\" is a press target"
        ),
        "{:?}",
        lines(&l, Level::Refused)
    );
    assert!(!l.layers.types.contains_key("x-two"));
}

#[test]
fn an_action_not_in_actions_json_loads_and_is_sent_as_written() {
    let l = player(&[(
        "widgets/mine.json",
        serde_json::json!({ "format": 3, "widgets": { "x.made_up": {
            "name": "Made up", "category": "Ship", "data": "v_power_toggle_thrusterz",
            "types": { "push-square": {} } } } }),
    )]);
    assert!(
        says(
            &l,
            Level::Note,
            "v_power_toggle_thrusterz is not in actions.json; it is sent as written (did you mean v_power_toggle_thrusters?)"
        ),
        "{:?}",
        lines(&l, Level::Note)
    );
    let s = send(&l, "x.made_up", "push-square", "main", "pressed");
    assert_eq!(
        s.send,
        Assigned::Action {
            action: "v_power_toggle_thrusterz".into()
        }
    );
    assert!(!s.hold);
}

#[test]
fn a_held_action_is_never_a_sequence_step_unless_the_player_lifts_its_hold() {
    let seq = serde_json::json!({ "format": 3, "widgets": { "seq.mine": {
        "name": "Mine", "category": "Sequences",
        "types": { "push-button-3-sequence": { "states": { "pressed": { "steps": [
            "v_power_toggle_thrusters", { "pause": 2 }, "v_self_destruct" ] } } } } } } });
    let l = player(&[("widgets/seq.json", seq.clone())]);
    assert!(
        says(
            &l,
            Level::Refused,
            "seq.mine: push-button-3-sequence, state pressed: step 3: v_self_destruct is set to hold"
        ),
        "{:?}",
        lines(&l, Level::Refused)
    );
    let lifted = player(&[
        (
            "actions.json",
            serde_json::json!({ "format": 3, "actions": { "v_self_destruct": { "hold": false } } }),
        ),
        ("widgets/seq.json", seq),
    ]);
    assert_eq!(lines(&lifted, Level::Refused), Vec::<String>::new());
    let w = lifted.widget("seq.mine").unwrap();
    assert_eq!(w.sequence.as_deref(), Some("mine"));
    assert_eq!(w.steps().unwrap().len(), 3);
}

#[test]
fn more_steps_than_the_type_has_are_refused() {
    let l = player(&[(
        "widgets/seq.json",
        serde_json::json!({ "format": 3, "widgets": { "seq.long": { "name": "Long", "category": "Sequences",
            "types": { "push-button-1-sequence": { "states": { "pressed": { "steps": [ { "pause": 1 }, { "pause": 1 } ] } } } } } } }),
    )]);
    assert!(says(
        &l,
        Level::Refused,
        "has 2 steps, and its type takes 1"
    ));
}

#[test]
fn a_format_2_file_in_the_player_folder_is_named_with_the_way_to_convert_it() {
    let l = player(&[(
        "widgets/old.json",
        serde_json::json!({ "format": 2, "widget": {} }),
    )]);
    assert!(says(
        &l,
        Level::Refused,
        "widgets/old.json: is a format 2 file"
    ));
    assert!(says(&l, Level::Refused, "tools/convert-format3.py player"));
}

#[test]
fn a_repaired_path_shows_a_mark_and_a_rename_does_not() {
    let l = player(&[(
        "actions.json",
        serde_json::json!({ "format": 3, "data": {
            "ship.speed": { "path": "vehicle.state.flight.instruments.speed_new" },
            "gear": { "label": "Wheels", "dataKind": "switch" } } }),
    )]);
    let speed = &l.layers.data["ship.speed"];
    assert!(speed.repaired && speed.overridden);
    let gear = &l.layers.data["gear"];
    assert!(gear.overridden && !gear.repaired);
    assert_eq!(gear.str("label"), Some("Wheels"));
    assert!(
        says(&l, Level::Note, "data.gear: \"dataKind\" cannot be changed")
            || gear.str("dataKind") == Some("switch")
    );
}

#[test]
fn a_state_with_no_action_and_no_default_is_refused_by_widget_type_control_and_state() {
    let l = player(&[
        (
            "types.json",
            serde_json::json!({ "format": 3, "types": { "x-keys": { "fits": ["panel"], "slots": { "total": "number" },
            "controls": { "gimbals": { "states": { "rest": { "action": null }, "fire": { "action": true } } } } } } }),
        ),
        (
            "widgets/mine.json",
            serde_json::json!({ "format": 3, "widgets": { "x.keys": { "name": "Keys", "category": "Panels",
            "data": { "total": "ship.shields" }, "types": { "x-keys": {} } } } }),
        ),
    ]);
    assert!(
        says(
            &l,
            Level::Refused,
            "x.keys: x-keys, control gimbals, state fire: no action and no default"
        ),
        "{:?}",
        lines(&l, Level::Refused)
    );
}

/// A player's folder as tools/convert-format3.py converts it: a catalog value and an action's
/// hold, a format 2 widget with a hold key, a theme the editor saved, and sequences.json.
#[test]
fn a_converted_player_folder_loads_beside_the_shipped_files() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/widgets/format3/fixtures/converted");
    let l = load_folder(&embedded(), Some(&root));
    assert_eq!(lines(&l, Level::Refused), Vec::<String>::new());
    assert!(l.layers.themes.contains_key("x-night"));
    assert_eq!(
        l.widget("x.kills").unwrap().default.as_deref(),
        Some("readout")
    );
    let launch = l.widget("seq.my_launch").unwrap();
    assert_eq!(launch.sequence.as_deref(), Some("my_launch"));
    assert_eq!(
        launch.steps().unwrap(),
        &[
            Step::Action {
                action: "v_flightready".into()
            },
            Step::Pause { seconds: 2.0 },
            Step::Set {
                data: "master_mode".into(),
                position: "scm".into()
            },
            Step::Set {
                data: "gear".into(),
                position: "off".into()
            },
        ]
    );
    assert!(!l.layers.holds("v_self_destruct"));
}

/// Every widget and look format 2 offered: a board holding any of them opens on a type.
#[test]
fn every_format_2_look_a_board_could_hold_opens_on_a_type() {
    let l = shipped();
    let pairs: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/format2-looks.json")).unwrap();
    let mut missing = Vec::new();
    for p in pairs["pairs"].as_array().unwrap() {
        let (w, look) = (p[0].as_str().unwrap(), p[1].as_str().unwrap());
        if l.board_choice(w, look).is_none() {
            missing.push(format!("{w} {look}"));
        }
    }
    assert_eq!(missing, Vec::<String>::new());
    assert_eq!(
        l.board_choice("seq.flight_ready", "push-square"),
        Some("push-square-sequence")
    );
}

/// Real boards, from 0.1.1 to the 0.4 check build: through format 2's retire rows, then these.
#[test]
fn saved_boards_from_older_builds_open_on_types() {
    let l = shipped();
    for (name, text) in [
        (
            "0.1.1",
            include_str!("../../dashboard/fixtures/dashboards-0.1.1.json"),
        ),
        (
            "0.2",
            include_str!("../../dashboard/fixtures/dashboards-0.2.json"),
        ),
        (
            "0.2-wide",
            include_str!("../../dashboard/fixtures/dashboards-0.2-wide.json"),
        ),
        (
            "0.4-check",
            include_str!("../../dashboard/fixtures/dashboards-0.4-check.json"),
        ),
    ] {
        let board: serde_json::Value = serde_json::from_str(text).unwrap();
        let mut items = Vec::new();
        walk(&board, &mut items);
        let mut opened = 0;
        let mut missing = Vec::new();
        for item in items {
            let Some(w) = crate::dashboard::migrate::migrate(item) else {
                continue;
            };
            let (widget, look) = (
                w["widget"].as_str().unwrap(),
                w["look"].as_str().unwrap_or(""),
            );
            match l.board_choice(widget, look) {
                Some(_) => opened += 1,
                None => missing.push(format!("{widget} {look}")),
            }
        }
        assert_eq!(missing, Vec::<String>::new(), "{name}");
        assert!(opened > 0, "{name}");
    }
}

fn walk<'a>(
    v: &'a serde_json::Value,
    out: &mut Vec<&'a serde_json::Map<String, serde_json::Value>>,
) {
    match v {
        serde_json::Value::Object(o) => {
            if o.contains_key("kind") && o.contains_key("x") {
                out.push(o);
            }
            o.values().for_each(|v| walk(v, out));
        }
        serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
        _ => {}
    }
}

/// A converted player's sequence widget runs by its lasting id, beside the shipped ones.
#[test]
fn a_players_sequence_widget_is_a_sequence_the_engine_runs_by_its_lasting_id() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/widgets/format3/fixtures/converted");
    let l = load_folder(&embedded(), Some(&root));
    let seqs = crate::widgets::sequences_of(&l, crate::widgets::Source::Player);
    assert_eq!(seqs.len(), 1);
    assert_eq!(seqs[0].id, "my_launch");
    assert_eq!(seqs[0].steps.len(), 4);
    let store = sc_core::engine::SequenceStore::new(None);
    store.set_widget_sequences(seqs);
    assert!(store.get("my_launch").is_some());
    assert!(store.get("flight_ready").is_some());
    assert_eq!(
        store.list().len(),
        sc_core::engine::DEFAULT_SEQUENCES.len() + 1
    );
}

#[test]
fn a_momentary_push_on_a_switch_sends_its_toggle_and_a_switch_key_flips_it() {
    let l = shipped();
    let push = send(&l, "gear", "push-momentary", MAIN, "pressed");
    assert_eq!(
        push.send,
        Assigned::Action {
            action: "v_toggle_landing_system".into()
        }
    );
    // A look's own press ("is": "next") goes to the other side, as format 2 sent it.
    let key = send(&l, "coupled", "action-button", MAIN, "pressed");
    assert_eq!(
        key.send,
        Assigned::Flip {
            data: "coupled".into()
        }
    );
    // A press on `next` of a switch key's two states flips it from the reading.
    let w = l.widget("gear").unwrap();
    let c = &w.choice("button").unwrap().controls[0];
    assert_eq!(
        c.next_send(),
        Some(Assigned::Flip {
            data: "gear".into()
        })
    );
}

#[test]
fn a_mode_next_sends_its_toggle_while_no_position_is_reported() {
    let l = shipped();
    let next = send(&l, "master_mode", "push-round", MAIN, "pressed");
    assert_eq!(
        next.send,
        Assigned::Next {
            data: "master_mode".into()
        }
    );
    let sends = resolve::may_send(&l.layers, &next.send);
    assert!(
        sends.contains(&"v_master_mode_cycle".to_owned()),
        "{sends:?}"
    );
}

#[test]
fn an_assigned_action_id_is_sent_as_written_and_a_set_goes_through_the_guard() {
    let l = shipped();
    let lock = send(&l, "door_locks", "push-round-lock", MAIN, "pressed");
    assert_eq!(
        lock.send,
        Assigned::Action {
            action: "v_lock_all_doors".into()
        }
    );
    let nav = send(&l, "master_mode", "rocker-3", MAIN, "left");
    assert_eq!(
        nav.send,
        Assigned::Set {
            data: "master_mode".into(),
            position: "nav".into(),
            action: Some("v_master_mode_set_nav".into())
        }
    );
}

#[test]
fn every_widget_has_its_own_slot() {
    let l = shipped();
    let gear = l.widget("gear").unwrap().slot.as_ref().unwrap();
    assert_eq!(
        (gear.kind.as_str(), gear.data, gear.of.as_str()),
        ("switch", "state", "gear")
    );
    assert_eq!(gear.positions.len(), 2);
    assert!(gear.in_seat);
    let speed = l.widget("ship.speed").unwrap().slot.as_ref().unwrap();
    assert_eq!((speed.data, speed.unit.as_deref()), ("value", Some("m/s")));
    let panel = l
        .widget("panel.configuration")
        .unwrap()
        .slot
        .as_ref()
        .unwrap();
    assert_eq!(panel.data, "panel");
    assert_eq!(panel.slots.as_ref().unwrap()["decoupled"].of, "decoupled");
    let seq = l.widget("seq.flight_ready").unwrap().slot.as_ref().unwrap();
    assert_eq!((seq.data, seq.of.as_str()), ("sequence", "flight_ready"));
    assert!(seq.steps.is_some_and(|n| n > 0));
    let missing: Vec<&str> = l
        .widgets
        .iter()
        .filter(|w| w.slot.is_none())
        .map(|w| w.id.as_str())
        .collect();
    assert_eq!(missing, Vec::<&str>::new());
}

#[test]
fn the_pickers_list_actions_json_with_the_players_own_actions() {
    let l = player(&[(
        "actions.json",
        serde_json::json!({ "format": 3, "actions": {
            "v_my_new_action": { "label": "My new action", "category": "Mine", "hold": true },
            "v_lights_on": { "hold": true } } }),
    )]);
    let game = std::collections::HashMap::new();
    let list = crate::portal::picker_actions(&l.layers, &game);
    let mine = list.iter().find(|a| a.name == "v_my_new_action").unwrap();
    assert!(mine.needs_hold && mine.player && !mine.listed);
    assert_eq!(mine.heading, "Mine");
    let lights = list.iter().find(|a| a.name == "v_lights_on").unwrap();
    assert!(lights.needs_hold && lights.player);
    assert_eq!(lights.toggle.as_deref(), Some("Ship lights"));
    assert!(list.len() > 190, "{}", list.len());
}

/// The theme editor's file has the name format 3's themes.json takes: named with the way to
/// convert it, never refused, since its themes still load.
#[test]
fn the_theme_editors_themes_json_is_named_with_the_way_to_convert_it() {
    let l = player(&[(
        "themes.json",
        serde_json::json!({ "schemaVersion": 1, "themes": [] }),
    )]);
    assert_eq!(lines(&l, Level::Refused), Vec::<String>::new());
    assert!(says(&l, Level::Note, "the theme editor saved"));
    assert!(says(&l, Level::Note, "tools/convert-format3.py player"));
}

#[test]
fn a_rocker_side_says_the_position_it_sets_held_or_not() {
    let l = shipped();
    let unlock = send(&l, "door_locks", "rocker", "main", "right");
    assert!(unlock.hold, "{unlock:?}");
    assert_eq!(unlock.label, "OFF");
    assert_eq!(
        send(&l, "ship.doors", "rocker", "main", "left").label,
        "OPEN"
    );
    assert_eq!(
        send(&l, "ship.doors", "rocker", "main", "right").label,
        "SHUT"
    );
}

/// `fits` is a list: a type that names its data kind as a bare string is refused by name at
/// load, never offered for nothing.
#[test]
fn a_type_whose_fits_is_a_string_is_refused_at_load() {
    let ty = |fits: serde_json::Value| {
        serde_json::json!({ "kind": "basic", "name": "Mine", "fits": fits, "size": [2, 2],
            "drawing": { "layers": [] } })
    };
    let l = player(&[(
        "types.json",
        serde_json::json!({ "format": 3, "types": {
            "bare": ty(serde_json::json!("number")),
            "listed": ty(serde_json::json!(["number"])) } }),
    )]);
    assert!(
        lines(&l, Level::Refused)
            .iter()
            .any(|r| r.contains("bare") && r.contains("\"fits\" is \"number\", and must be a list")),
        "{:?}",
        lines(&l, Level::Refused)
    );
    assert!(!l.layers.types.contains_key("bare"));
    assert!(l.layers.types.contains_key("listed"));
}

/// An on or off action with no label of its own takes its switch's: the generated widget, its
/// slot and the press it sends say "Gravity compensation: off", not the id made readable.
#[test]
fn an_on_or_off_action_is_labelled_by_the_switch_it_sets() {
    let l = shipped();
    let name = |id: &str| l.widgets.iter().find(|w| w.id == id).unwrap().name.clone();
    assert_eq!(
        name("v_ifcs_gravity_compensation_off"),
        "Gravity compensation: off"
    );
    assert_eq!(
        name("v_ifcs_gravity_compensation_on"),
        "Gravity compensation: on"
    );
    assert_eq!(name("v_open_all_doors"), "Doors: open");
    assert_eq!(
        name("v_weapon_gimbals_state_set_unlocked"),
        "Gimbals locked: unlocked"
    );
    assert_eq!(
        l.layers.action_label("v_ifcs_gravity_compensation_toggle"),
        "IFCS - Gravity Compensation - Toggle",
        "an action's own label first"
    );
    let unnamed: Vec<String> = l
        .widgets
        .iter()
        .filter(|w| {
            (w.id.ends_with("_on") || w.id.ends_with("_off"))
                && w.name == super::readable_action(&w.id)
        })
        .map(|w| format!("{}: {}", w.id, w.name))
        .collect();
    assert_eq!(
        unnamed,
        Vec::<String>::new(),
        "every shipped on or off action has a name"
    );
    assert_eq!(
        name("v_ifcs_core_on"),
        "IFCS - Core - Enable",
        "else the game's name"
    );
}

/// Out of a ship's seat a tile greys by inSeat, which the action or data alone sets: a sequence
/// is in the seat when any step is, a panel only when every slot is, an actor's tile never, and
/// each control by its own data. An inSeat key in a widget file is dropped and named.
#[test]
fn in_seat_comes_from_the_actions_and_data_a_widget_reads_and_sends() {
    let seq = |steps: serde_json::Value| {
        serde_json::json!({ "name": "Mine", "category": "Mine", "theme": "default",
            "types": { "key": { "type": "sequence-key", "states": { "pressed": { "steps": steps } } } },
            "default": "key" })
    };
    let l = player(&[(
        "widgets/mine.json",
        serde_json::json!({ "format": 3, "widgets": {
            "seq.on_foot": seq(serde_json::json!(["emote_agree", { "pause": 1 }, "visor_wipe"])),
            "seq.mixed": seq(serde_json::json!(["emote_agree", { "set": "lights.on" }])),
            "seated": { "name": "Seated", "category": "Mine", "theme": "default",
                "data": "actor.body_temperature", "inSeat": true, "types": { "*": {} } } } }),
    )]);
    let w = |id: &str| l.widget(id).unwrap_or_else(|| panic!("{id}"));
    assert!(!w("seq.on_foot").in_seat, "no step is in the seat");
    assert!(w("seq.mixed").in_seat, "one step is");
    assert!(w("panel.doors").in_seat, "every slot is in the seat");
    assert!(
        !w("panel.session").in_seat,
        "a panel with one slot off the seat is not"
    );
    assert!(!w("actor.body_temperature").in_seat);
    assert!(w("gear").in_seat);
    let slots = w("panel.session")
        .slot
        .as_ref()
        .unwrap()
        .slots
        .as_ref()
        .unwrap();
    assert!(slots["ship_name"].in_seat, "each slot by its own data");
    assert!(!slots["link"].in_seat);
    assert!(!w("seated").in_seat, "the file's inSeat key is not read");
    assert!(says(&l, Level::Note, "its \"inSeat\" key was dropped"));
}

/// The load report's convert command on a format 1 player folder: each widgets/<id>/widget.json
/// becomes a format 3 widget that loads with nothing refused, reads the data its binds named and
/// presses the action its press area sent; its pictures move to images/ and the old folder to
/// format2-old/.
#[test]
fn the_conversion_script_converts_a_format_1_widget_folder() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let sample = repo.join("tests/fixtures/format1-folder/widgets");
    for entry in std::fs::read_dir(&sample).unwrap() {
        let folder = entry.unwrap().path();
        let to = dir.path().join("widgets").join(folder.file_name().unwrap());
        std::fs::create_dir_all(&to).unwrap();
        for file in std::fs::read_dir(&folder).unwrap() {
            let file = file.unwrap().path();
            std::fs::copy(&file, to.join(file.file_name().unwrap())).unwrap();
        }
    }
    let run = std::process::Command::new("python3")
        .arg(repo.join("tools/convert-format3.py"))
        .arg("player")
        .arg(dir.path())
        .output()
        .expect("python3 runs");
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{said}");

    let l = load_folder(&embedded(), Some(dir.path()));
    assert_eq!(lines(&l, Level::Refused), Vec::<String>::new());
    assert!(
        !lines(&l, Level::Refused)
            .iter()
            .chain(&lines(&l, Level::Note))
            .any(|n| n.contains("widget.json")),
        "no folder is left to convert"
    );
    let pulse = l.widget("my-pulse").unwrap();
    assert_eq!(pulse.default.as_deref(), Some("my-pulse"));
    let xray = l.widget("my-xray").unwrap();
    assert_eq!(xray.default.as_deref(), Some("my-xray"));
    assert_eq!(
        send(&l, "my-atc", "my-atc", MAIN, "push").send,
        Assigned::Action {
            action: "v_atc_request".into()
        }
    );
    let converted: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("widgets/my-pulse.json")).unwrap())
            .unwrap();
    assert_eq!(
        converted["widgets"]["my-pulse"]["data"],
        serde_json::json!({ "bpm": "actor.heart_rate", "tone": "actor.heart_rate",
                            "scaled": "actor.heart_rate" })
    );
    assert!(dir.path().join("images/body-skin.webp").is_file());
    assert!(
        dir.path()
            .join("format2-old/widgets/my-pulse/widget.json")
            .is_file()
    );
    assert!(!dir.path().join("widgets/my-pulse").exists());
}

/// A choice is named by its own `name`, else by the type it is given, never by another type whose
/// id is the choice's key ("on-button" once read "Decouple key" on door locks).
#[test]
fn a_choice_takes_the_name_of_the_type_it_is_given() {
    let l = shipped();
    let name = |w: &str, c: &str| l.widget(w).unwrap().choice(c).unwrap().name.clone();
    assert_eq!(name("door_locks", "on-button"), "Lock doors key");
    assert_eq!(name("door_locks", "off-button"), "Unlock doors key");
    assert_eq!(name("master_mode", "switch"), "Mode selector");
    assert_eq!(name("panel.doors", "selector"), "Selector");
    assert_eq!(name("power.thrusters", "rocker-window"), "Thrusters rocker");
    assert_eq!(name("door_locks", "push-square"), "Push, square key");
    assert_eq!(name("gear", "rocker"), "Rocker, two way");
    assert_eq!(name("seq.flight_ready", "key"), "Sequence key");
}

/// The engine's shipped sequences, read from the raw file, are the steps the loader checked.
#[test]
fn the_shipped_sequences_run_the_steps_the_loader_checked() {
    let loaded = crate::widgets::sequences_of(&shipped(), crate::widgets::Source::BuiltIn);
    let ids = |s: &[sc_core::engine::Sequence]| {
        s.iter()
            .map(|s| (s.id.clone(), s.name.clone(), s.steps.clone()))
            .collect::<Vec<_>>()
    };
    let mut want = ids(&sc_core::engine::DEFAULT_SEQUENCES);
    let mut got = ids(&loaded);
    want.sort_by(|a, b| a.0.cmp(&b.0));
    got.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(got, want);
}

/// A player's sequence widget under any id runs every step kind the format allows: an action,
/// a set to any position, next and a pause.
#[test]
fn a_players_sequence_widget_under_any_id_runs_every_step_kind() {
    use sc_core::engine::{OnOff, Step as E, TargetMode};
    let l = player(&[(
        "widgets/mine.json",
        serde_json::json!({ "format": 3, "widgets": { "my.launch": {
            "name": "My launch", "category": "Mine",
            "types": { "sequence-key": { "states": { "pressed": { "steps": [
                "v_power_set_thrusters_on",
                { "pause": 2 },
                { "set": "lights.on" },
                { "set": "master_mode.scm" },
                { "set": "operator_mode.scan" },
                { "next": true },
                { "next": "operator_mode" } ] } } } } } } }),
    )]);
    assert_eq!(lines(&l, Level::Refused), Vec::<String>::new());
    let w = l.widget("my.launch").unwrap();
    assert_eq!(w.sequence.as_deref(), Some("my.launch"));
    let seqs = crate::widgets::sequences_of(&l, crate::widgets::Source::Player);
    assert_eq!(seqs.len(), 1);
    assert_eq!(seqs[0].id, "my.launch");
    assert_eq!(
        seqs[0].steps,
        [
            E::Action {
                action: "v_power_set_thrusters_on".into()
            },
            E::Pause { seconds: 2.0 },
            E::Set {
                toggle: "lights".into(),
                to: OnOff::On,
                timeout_s: None
            },
            E::Mode {
                to: TargetMode::Scm,
                timeout_s: None
            },
            E::Position {
                data: "operator_mode".into(),
                position: "scan".into()
            },
            E::Next {
                data: "master_mode".into()
            },
            E::Next {
                data: "operator_mode".into()
            },
        ]
    );
    // A next on a switch, a set to no position, or a step of no kind is refused by step.
    let bad = player(&[(
        "widgets/bad.json",
        serde_json::json!({ "format": 3, "widgets": { "my.bad": {
            "name": "Bad", "category": "Mine",
            "types": { "sequence-key": { "states": { "pressed": { "steps": [
                { "next": "lights" }, { "set": "operator_mode.nope" }, { "go": 1 } ] } } } } } } }),
    )]);
    let refused = lines(&bad, Level::Refused);
    for at in [
        "step 1: next names",
        "step 2: sets operator_mode.nope",
        "step 3: a step is",
    ] {
        assert!(
            refused
                .iter()
                .any(|r| r.starts_with("my.bad: sequence-key, state pressed: ") && r.contains(at)),
            "{at}: {refused:?}"
        );
    }
}

/// A player's "flight_ready" and the shipped "seq.flight_ready" would both run as flight_ready.
#[test]
fn two_sequence_widgets_with_one_lasting_id_are_refused_by_name() {
    let l = player(&[(
        "widgets/mine.json",
        serde_json::json!({ "format": 3, "widgets": {
            "flight_ready": { "name": "Mine", "category": "Mine", "theme": "default",
                "types": { "key": { "type": "sequence-key",
                    "states": { "pressed": { "steps": ["emote_agree"] } } } },
                "default": "key" } } }),
    )]);
    assert!(l.widget("seq.flight_ready").is_some());
    assert!(l.widget("flight_ready").is_none());
    let refused: Vec<String> = l.refused().map(Fault::line).collect();
    assert!(
        refused.iter().any(|f| f == "flight_ready: runs as sequence flight_ready, as widget seq.flight_ready does; give it another id"),
        "{refused:?}"
    );
}

fn convert_player(dir: &std::path::Path) -> std::process::Output {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::process::Command::new("python3")
        .arg(repo.join("tools/convert-format3.py"))
        .arg("player")
        .arg(dir)
        .output()
        .expect("python3 runs")
}

/// A 0.1.1 sequences.json holds the four built-ins too: one the player left alone is dropped,
/// as nothing is lost, and one they edited is kept under its own id.
#[test]
fn converting_a_0_1_1_sequences_file_keeps_an_edited_built_in() {
    let dir = tempfile::tempdir().unwrap();
    let set = |t: &str, to: &str| serde_json::json!({ "kind": "set", "toggle": t, "to": to });
    let scm = serde_json::json!({ "kind": "mode", "to": "SCM" });
    let file = serde_json::json!({ "version": 1, "sequences": [
        { "id": "flight_ready", "name": "Flight ready", "builtIn": true, "steps": [
            { "kind": "action", "action": "v_flightready" }, { "kind": "pause", "seconds": 5 },
            set("door_locks", "on"), set("lights", "on") ] },
        { "id": "landing_prep", "name": "Landing prep", "builtIn": true, "steps": [
            scm, set("gear", "on"), set("proximity", "on"), set("lights", "on") ] },
        { "id": "combat_ready", "name": "Combat ready", "builtIn": true, "steps": [
            scm, set("power.shields", "on"), set("power.weapons", "on") ] },
        { "id": "shutdown", "name": "Shutdown", "builtIn": true, "steps": [ set("lights", "off") ] },
        { "id": "my_launch", "name": "My launch", "steps": [
            { "kind": "action", "action": "v_flightready" } ] } ] });
    std::fs::write(
        dir.path().join("sequences.json"),
        serde_json::to_vec(&file).unwrap(),
    )
    .unwrap();
    let run = convert_player(dir.path());
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );

    let l = load_folder(&embedded(), Some(dir.path()));
    assert_eq!(lines(&l, Level::Refused), Vec::<String>::new());
    let mine = l
        .widget("seq.flight_ready.mine")
        .expect("the edited built-in is kept");
    assert_eq!(mine.name, "Flight ready (yours)");
    assert_eq!(mine.steps().unwrap()[1], Step::Pause { seconds: 5.0 });
    assert!(says(
        &l,
        Level::Note,
        "seq.flight_ready.mine: is your edited flight_ready"
    ));
    assert!(l.widget("seq.landing_prep.mine").is_none());
    assert!(l.widget("seq.my_launch").is_some());
    assert_eq!(
        l.widget("seq.flight_ready").unwrap().source,
        Source::BuiltIn
    );
}

/// The converter merges into a format 3 file already there and never writes over one of yours.
#[test]
fn the_converter_merges_into_files_already_there_and_refuses_a_clash() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let write = |rel: &str, v: serde_json::Value| {
        let to = p.join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, serde_json::to_vec(&v).unwrap()).unwrap();
    };
    let seq_widget = |name: &str| {
        serde_json::json!({ "name": name, "category": "Sequences",
        "types": { "sequence-key": { "states": { "pressed": { "steps": ["v_flightready"] } } } } })
    };
    write(
        "widgets/sequences.json",
        serde_json::json!({ "format": 3, "widgets": {
        "seq.already": seq_widget("Already") } }),
    );
    let theme = serde_json::json!({ "name": "Mine", "base": "rsi" });
    write(
        "themes.json",
        serde_json::json!({ "format": 3, "fonts": {}, "themes": { "x-mine": theme } }),
    );
    write(
        "sequences.json",
        serde_json::json!({ "version": 1, "sequences": [
        { "id": "my_launch", "name": "My launch", "steps": [ { "kind": "action", "action": "v_flightready" } ] } ] }),
    );
    write(
        "themes/x-old.json",
        serde_json::json!({ "format": 1, "id": "x-old", "name": "Old", "base": "rsi" }),
    );
    let run = convert_player(p);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let read = |rel: &str| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(p.join(rel)).unwrap()).unwrap()
    };
    let seqs = read("widgets/sequences.json");
    assert!(seqs["widgets"]["seq.already"].is_object(), "{seqs}");
    assert!(seqs["widgets"]["seq.my_launch"].is_object(), "{seqs}");
    let themes = read("themes.json");
    assert_eq!(themes["themes"]["x-mine"], theme);
    assert!(themes["themes"]["x-old"].is_object(), "{themes}");

    // The same id with other contents is refused, and the file is left as it was.
    let before = std::fs::read(p.join("widgets/sequences.json")).unwrap();
    write(
        "sequences.json",
        serde_json::json!({ "version": 1, "sequences": [
        { "id": "already", "name": "Other", "steps": [ { "kind": "pause", "seconds": 1 } ] } ] }),
    );
    let run = convert_player(p);
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("seq.already"),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        std::fs::read(p.join("widgets/sequences.json")).unwrap(),
        before
    );
    assert!(
        p.join("sequences.json").is_file(),
        "the old file is not moved"
    );
}

fn copy_format1_sample(to: &std::path::Path) {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sample = repo.join("tests/fixtures/format1-folder/widgets");
    for entry in std::fs::read_dir(&sample).unwrap() {
        let folder = entry.unwrap().path();
        let dst = to.join(folder.file_name().unwrap());
        std::fs::create_dir_all(&dst).unwrap();
        for file in std::fs::read_dir(&folder).unwrap() {
            let file = file.unwrap().path();
            std::fs::copy(&file, dst.join(file.file_name().unwrap())).unwrap();
        }
    }
}

/// Every file and folder under `dir`, with its bytes.
fn snapshot(dir: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            let rel = p.strip_prefix(dir).unwrap().to_path_buf();
            if p.is_dir() {
                out.insert(rel, Vec::new());
                todo.push(p);
            } else {
                out.insert(rel, std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

/// A clash with a widget of the player's stops the run before anything is written or moved; once
/// they rename theirs, the next run converts every folder.
#[test]
fn a_clash_leaves_the_folder_as_it_was_and_the_next_run_converts_everything() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    copy_format1_sample(&p.join("widgets"));
    let theirs = |id: &str| {
        serde_json::to_vec(&serde_json::json!({ "format": 3, "widgets": { id: {
            "name": "Mine", "category": "Mine", "data": "actor.heart_rate", "types": { "readout": {} } } } }))
        .unwrap()
    };
    std::fs::write(p.join("widgets/my-pulse.json"), theirs("my-pulse")).unwrap();
    let before = snapshot(p);
    let run = convert_player(p);
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success(), "{said}");
    assert!(
        said.contains("my-pulse") && said.contains("Nothing was converted"),
        "{said}"
    );
    assert_eq!(snapshot(p), before, "byte for byte as it was");

    std::fs::remove_file(p.join("widgets/my-pulse.json")).unwrap();
    std::fs::write(p.join("widgets/mine.json"), theirs("my-own-pulse")).unwrap();
    let run = convert_player(p);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let l = load_folder(&embedded(), Some(p));
    assert_eq!(lines(&l, Level::Refused), Vec::<String>::new());
    for id in ["my-pulse", "my-xray", "my-atc", "my-own-pulse"] {
        assert!(l.widget(id).is_some(), "{id}");
    }
    assert!(p.join("format2-old/widgets/my-pulse/widget.json").is_file());
}

/// Old folders an earlier run moved to format2-old/ without converting are named and converted;
/// once converted, a later run leaves them be.
#[test]
fn old_files_left_in_format2_old_unconverted_are_named_and_converted() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    copy_format1_sample(&p.join("format2-old/widgets"));
    let run = convert_player(p);
    let said = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(run.status.success(), "{said}");
    // The converter names the folder with the system's separator.
    let moved = std::path::Path::new("format2-old")
        .join("widgets")
        .join("my-pulse");
    assert!(said.contains(&*moved.to_string_lossy()), "{said}");
    let l = load_folder(&embedded(), Some(p));
    assert_eq!(lines(&l, Level::Refused), Vec::<String>::new());
    for id in ["my-pulse", "my-xray", "my-atc"] {
        assert!(l.widget(id).is_some(), "{id}");
    }
    assert!(p.join("images/body-skin.webp").is_file());
    let before = snapshot(p);
    let again = convert_player(p);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert_eq!(snapshot(p), before, "nothing left to convert");
}
