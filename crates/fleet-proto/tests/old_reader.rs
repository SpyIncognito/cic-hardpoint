//! Card extras against the public fleet-proto 0.4.2 decoder (tests/fixtures/fleet-proto-042, its
//! source unchanged): an older reader takes a newer card and ignores the extras, and a newer
//! reader takes an older card.

use fleet_proto::card::{
    CARD_SCHEMA, Card, Extra, ExtraValue, Extras, FieldValue, Fields, Sharing, Tone,
};
use fleet_proto::message::{Message, RosterEntry};
use fleet_proto::{Hello, SendConsent, Subscription};
use fleet_proto_042 as old;

fn card_with_extras() -> Card {
    Card {
        schema: CARD_SCHEMA,
        member: "m-1".to_owned(),
        handle: "Lark".to_owned(),
        sharing: Sharing {
            ship: true,
            character: true,
            ..Sharing::default()
        },
        state: Some(fleet_proto::Life::Up),
        fields: Fields(vec![
            ("ship.name", FieldValue::text("Cutter", Tone::Info)),
            ("char.health", FieldValue::text("90%", Tone::Ok)),
        ]),
        source: None,
        extra: Extras::new([
            Extra::new("actor.heart_rate", ExtraValue::Number(72.0)),
            Extra::new("my.armed", ExtraValue::Flag(true)),
            Extra::new("my.mood", ExtraValue::Text("calm".into())),
        ]),
    }
}

fn old_card(line: &[u8]) -> old::Card {
    match old::Message::decode(line) {
        Ok(old::Message::Card { card }) => card,
        other => panic!("the 0.4.2 decoder did not read a card: {other:?}"),
    }
}

#[test]
fn the_public_0_4_2_decoder_reads_a_card_with_extras_and_ignores_them() {
    let new = card_with_extras();
    let line = Message::Card { card: new.clone() }.encode();
    assert!(String::from_utf8_lossy(&line).contains("\"extra\""));

    let card = old_card(&line);
    assert!(card.check().is_ok(), "{:?}", card.check());
    assert_eq!(
        (card.member.as_str(), card.handle.as_str()),
        ("m-1", "Lark")
    );
    assert_eq!(
        card.fields.ids().collect::<Vec<_>>(),
        ["ship.name", "char.health"]
    );
    assert_eq!(card.fields.get("char.health").unwrap().text, "90%");
    assert_eq!(card.state, Some(old::Life::Up));

    // What an older relay or host passes on: the fixed fields, no extras.
    let relayed = old::Message::Card { card }.encode();
    assert!(!String::from_utf8_lossy(&relayed).contains("extra"));
    let back = match Message::decode(&relayed) {
        Ok(Message::Card { card }) => card,
        other => panic!("{other:?}"),
    };
    assert_eq!(back.fields, new.fields);
    assert!(back.extra.is_empty());
}

#[test]
fn the_public_0_4_2_decoder_reads_the_other_messages_that_carry_extras() {
    let subscribe = Message::Subscribe {
        subscription: Subscription::of(["char.health", "actor.heart_rate"]),
    };
    match old::Message::decode(&subscribe.encode()) {
        Ok(old::Message::Subscribe { subscription }) => {
            assert_eq!(
                subscription.fields.iter().copied().collect::<Vec<_>>(),
                ["char.health"]
            );
        }
        other => panic!("{other:?}"),
    }

    let roster = Message::Roster {
        you: vec![],
        members: vec![RosterEntry {
            member: "m-1".to_owned(),
            handle: Some("Lark".to_owned()),
            role: None,
            unit: None,
            key: None,
            crew: None,
            extras: true,
        }],
    };
    assert!(String::from_utf8_lossy(&roster.encode()).contains("\"extras\":true"));
    match old::Message::decode(&roster.encode()) {
        Ok(old::Message::Roster { members, .. }) => assert_eq!(members[0].member, "m-1"),
        other => panic!("{other:?}"),
    }

    let hello = Hello::new("hardpoint 0.4.2", &["cards", "extras"]);
    let text = serde_json::to_string(&hello).unwrap();
    let theirs: old::Hello = serde_json::from_str(&text).unwrap();
    assert!(old::Hello::new("t", &["cards"]).check(&theirs).is_ok());

    // fleet-consent.json written by this version, read by the older app after a downgrade.
    let mut consent = SendConsent::none();
    consent.set("char.health", true);
    consent.set("actor.heart_rate", true);
    let text = serde_json::to_string(&consent).unwrap();
    let read: old::SendConsent = serde_json::from_str(&text).unwrap();
    assert!(read.allows("char.health") && !read.allows("actor.heart_rate"));
}

#[test]
fn a_new_reader_reads_a_card_from_the_public_0_4_2_encoder() {
    let card = old::Card {
        schema: old::CARD_SCHEMA,
        member: "m-2".to_owned(),
        handle: "Kite".to_owned(),
        sharing: old::Sharing {
            ship: true,
            ..old::Sharing::default()
        },
        state: None,
        fields: old::Fields(vec![(
            "ship.hull",
            old::FieldValue::text("80%", old::card::Tone::Ok),
        )]),
        source: None,
    };
    let line = old::Message::Card { card }.encode();
    let read = match Message::decode(&line) {
        Ok(Message::Card { card }) => card,
        other => panic!("{other:?}"),
    };
    assert!(read.check().is_ok());
    assert_eq!(read.fields.get("ship.hull").unwrap().text, "80%");
    assert!(read.extra.is_empty() && read.extra.dropped() == 0);
}

#[test]
fn the_public_0_4_2_decoder_reads_a_clipped_card() {
    use fleet_proto::card::{MAX_FIELD_TEXT, MAX_POWER_ROWS, Reading};
    let mut new = card_with_extras();
    new.sharing.detail = true;
    let row = |i: usize| Reading {
        label: format!("level-{i}"),
        text: format!("Place {i}"),
        tone: Tone::Info,
        fraction: None,
    };
    new.fields.0[0].1.text = "Hammerhead ".repeat(20);
    new.fields.0.push((
        "detail.power",
        FieldValue {
            text: String::new(),
            tone: Tone::Info,
            fraction: None,
            items: Some((0..20).map(row).collect()),
        },
    ));
    let line = Message::Card { card: new }.encode();

    let card = old_card(&line);
    assert!(card.check().is_ok(), "{:?}", card.check());
    let name = &card.fields.get("ship.name").unwrap().text;
    assert_eq!(name.chars().count(), MAX_FIELD_TEXT);
    assert!(name.ends_with('\u{2026}'));
    let rows = card
        .fields
        .get("detail.power")
        .unwrap()
        .items
        .clone()
        .unwrap();
    assert_eq!(rows.len(), MAX_POWER_ROWS);
    assert_eq!(rows[0].label, "level-0", "the first rows kept");
    assert_eq!(card.fields.get("char.health").unwrap().text, "90%");
}
