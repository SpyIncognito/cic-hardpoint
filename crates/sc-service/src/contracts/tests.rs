use super::*;
use sc_cargo::EntryState;

const SESSION: &str = include_str!("../../tests/fixtures/gamelog-hauling-session.log");
const MISSION: &str = "5e6f7a8b-1111-4c2d-9e3f-aabbccddeeff";

fn places() -> Arc<PlaceIndex> {
    static PLACES: std::sync::OnceLock<Arc<PlaceIndex>> = std::sync::OnceLock::new();
    Arc::clone(PLACES.get_or_init(|| Arc::new(shipped_places())))
}

fn inputs() -> ContractInputs {
    ContractInputs::new(None, places())
}

fn feed(inputs: &ContractInputs, text: &str) {
    for line in text.lines() {
        if let Some(e) = gamelog::read_line(line) {
            inputs.apply(e, 1_000);
        }
    }
}

#[test]
fn a_logged_hauling_session_fills_the_ledger_and_completes_it() {
    let c = inputs();
    feed(&c, SESSION);
    let ledger = c.ledger();
    // The ambush contract has no cargo objective, so it never enters the cargo ledger.
    assert_eq!(ledger.entries.len(), 1);
    let e = &ledger.entries[0];
    assert_eq!(e.mission_id.as_deref(), Some(MISSION));
    assert_eq!(
        e.plain_title(),
        "Cargo Hauling Opportunity with Ling Hauling"
    );
    let items: Vec<(&str, Option<u32>)> = e
        .items
        .iter()
        .map(|i| (i.commodity.as_str(), i.scu_total))
        .collect();
    assert_eq!(
        items,
        [
            ("Distilled Spirits", Some(24)),
            ("Party Favors", Some(12)),
            ("Audio-Visual Equipment", Some(3)),
            ("Souvenirs", Some(3))
        ]
    );
    assert!(e.items.iter().all(|i| i.picked_up && i.delivered));
    assert_eq!(e.state, EntryState::Done);
    // Nothing from the marker, kill or end lines' other fields reached the ledger.
    let saved = serde_json::to_string(&*ledger).unwrap();
    for never in [
        "ExamplePilot",
        "OtherPilot",
        "123456",
        "101.5",
        "202.25",
        "position",
        "Wreck",
    ] {
        assert!(!saved.contains(never), "{never} in {saved}");
    }
}

#[test]
fn an_accepted_line_alone_or_an_unknown_mission_changes_nothing() {
    let c = inputs();
    feed(
        &c,
        SESSION
            .lines()
            .filter(|l| l.contains("Contract Accepted"))
            .collect::<Vec<_>>()
            .join("\n")
            .as_str(),
    );
    assert!(c.ledger().entries.is_empty());
    c.apply(
        LogEvent::Ended {
            mission_id: MISSION.into(),
            completed: true,
        },
        1,
    );
    c.apply(
        LogEvent::ObjectiveState {
            mission_id: MISSION.into(),
            objective_id: "dropoff_x_0".into(),
            completed: true,
        },
        1,
    );
    assert!(c.ledger().entries.is_empty());
    // The ended contract is no longer waiting: a late objective does not bring it in.
    c.apply(
        LogEvent::Objective {
            mission_id: MISSION.into(),
            objective_id: "dropoff_x_0".into(),
            text: "Deliver 0/2 SCU of Copper to Stanton System".into(),
        },
        1,
    );
    assert!(c.ledger().entries.is_empty());
}

#[test]
fn the_log_reader_tails_the_channel_and_obeys_its_switch() {
    let dir = tempfile::tempdir().unwrap();
    let live = dir.path().join("LIVE");
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join(tail::LOG_FILE), "").unwrap();
    let c = inputs();
    let mut t = Tail::default();
    assert!(read_new_lines(&mut t, dir.path()).is_empty());
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(live.join(tail::LOG_FILE))
        .unwrap();
    io::Write::write_all(&mut log, SESSION.as_bytes()).unwrap();
    let events = read_new_lines(&mut t, dir.path());
    // Accepted x2, objectives x5, upserted x8, ended x3: every other line is dropped.
    assert_eq!(events.len(), 18);
    for e in events {
        c.apply(e, 1);
    }
    assert_eq!(c.ledger().entries.len(), 1);
}

#[test]
fn settings_default_on_and_save_only_their_own_fields() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app-settings.json");
    fs::write(
        &file,
        include_str!("../../tests/fixtures/app-settings-v0.1.1.json"),
    )
    .unwrap();
    let c = ContractInputs::new(Some(file.clone()), places());
    assert_eq!(c.settings(), Settings::default());
    assert!(c.settings().read_game_log && c.settings().screenshot_capture);
    assert_eq!(
        c.set(&json!({ "readGameLog": false, "gameWindowTitle": "  Star Citizen  " }))
            .unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(
        c.set(&json!({ "screenshotCapture": "no", "gameWindowTitle": "x".repeat(200) }))
            .unwrap()
            .len(),
        2
    );
    let again = ContractInputs::new(Some(file.clone()), places());
    assert!(!again.settings().read_game_log && again.settings().screenshot_capture);
    assert_eq!(again.settings().window_title, "Star Citizen");
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("Old Betsy"),
        "the file's other fields are kept"
    );
    let view = again.view();
    assert_eq!(view["readGameLog"]["label"], LOG_LABEL);
    assert_eq!(view["screenshotCapture"]["label"], CAPTURE_LABEL);
    assert_eq!(view["readGameLog"]["reads"].as_array().unwrap().len(), 5);
    let (_, problems) = from_file(r#"{ "contractLogReader": 1, "gameWindowTitle": "" }"#);
    assert_eq!(problems.len(), 2);
}

#[test]
fn pasted_text_counts_objectives_against_telemetry() {
    let c = inputs();
    let text = "O Deliver Distilled Spirits to NB Int. Spaceport on microTech: O/24 SCU\nCollect Distilled Spirits from Levski.\nDeliver Party Favors to NB Int. Spaceport on microTech:\n0/12 SCU\nCollect Party Favors from Port Tressler.\nhandling cargo containers up to 8 SCU.";
    let read = c.parse_text(text, Some(4));
    assert_eq!(read.found, 2);
    assert_eq!(
        read.found_text,
        "2 of 4 objectives found. Scroll the objectives and read again for the rest."
    );
    assert_eq!(read.page.items[1].pickup.as_deref(), Some("Port Tressler"));
    assert_eq!(
        c.parse_text(text, Some(2)).found_text,
        "2 of 2 objectives found"
    );
    assert_eq!(c.parse_text(text, None).found_text, "2 objectives found");
    assert!(
        c.parse_text("hello", Some(4))
            .found_text
            .starts_with("No contract lines")
    );
    // Pasting reads; it never adds to the ledger until the player confirms.
    assert!(c.ledger().entries.is_empty());
}

#[tokio::test]
async fn capture_is_refused_when_off_and_says_to_paste_elsewhere() {
    let c = inputs();
    c.set(&json!({ "screenshotCapture": false })).unwrap();
    assert_eq!(c.capture(None).await, Err(CaptureProblem::Off));
    let off = c
        .page_message("contract.capture", &json!({}), None)
        .await
        .unwrap();
    assert_eq!(
        (off["problem"].as_str(), off["offerPaste"].as_bool()),
        (Some("off"), Some(true))
    );
    c.set(&json!({ "screenshotCapture": true })).unwrap();
    if !sc_capture::available() {
        assert_eq!(
            c.capture(None).await,
            Err(CaptureProblem::Capture(CaptureError::Unsupported))
        );
    }
}

/// What a read sends back over the relay: the parsed fields and the count, nothing else.
#[tokio::test]
async fn a_read_carries_only_parsed_fields() {
    let c = inputs();
    let answer = c
        .page_message("contract.parseText", &json!({ "text": "Dear pilot, from Some NPC.\nDeliver Copper to Levski: 0/2 SCU\nYour balance 1,234" }), Some(1))
        .await
        .unwrap();
    let read = answer["read"].as_object().unwrap();
    assert_eq!(
        read.keys().collect::<Vec<_>>(),
        ["page", "found", "total", "foundText"]
    );
    let text = answer.to_string();
    assert!(
        !text.contains("NPC") && !text.contains("balance") && !text.contains("1,234"),
        "{text}"
    );
    assert!(
        c.page_message(
            "contract.parseText",
            &json!({ "text": "x".repeat(MAX_TEXT + 1) }),
            None
        )
        .await
        .is_err()
    );
    assert!(
        c.page_message(
            "contract.readPicture",
            &json!({ "picture": "not base64!" }),
            None
        )
        .await
        .is_err()
    );
    assert!(
        c.page_message("contract.nope", &json!({}), None)
            .await
            .is_err()
    );
}

#[test]
fn the_tracked_contract_feeds_the_ledger_and_n_of_n_then_gone_is_done() {
    let c = inputs();
    let details = |done: u32| {
        json!({
            "contract_id": "77", "title": "Cargo Hauling Opportunity with Ling Hauling", "giver_name": "Ling Family Hauling",
            "current_objective": { "text": "Deliver 0/24 SCU of Distilled Spirits to Stanton System" },
            "objectives_completed": done, "objectives_total": 4, "ends_at_unix_ms": "1797700000000",
        })
    };
    let t = tracked_from(&details(0)).unwrap();
    assert_eq!(
        (t.objectives_total, t.ends_at_ms, t.giver.as_deref()),
        (
            Some(4),
            Some(1_797_700_000_000),
            Some("Ling Family Hauling")
        )
    );
    c.on_contract(
        &ContractEvent::Tracked {
            revision: 1,
            details: Some(details(0)),
        },
        10,
    );
    assert_eq!(c.ledger().entries.len(), 1);
    c.on_contract(
        &ContractEvent::Changed {
            revision: 3,
            details: details(4),
        },
        20,
    );
    c.on_contract(
        &ContractEvent::Ended {
            revision: 3,
            last: Some(details(4)),
        },
        21,
    );
    assert_eq!(c.ledger().entries[0].state, EntryState::Done);
    assert!(tracked_from(&json!({ "giver_name": "x" })).is_none());
}
