//! Card extras end to end over TLS on loopback (plan 3d): real Hardpoints, peer to peer, each
//! with its own catalog. A value only one player's catalog JSON adds, with `"shareable": true`,
//! reaches another player only when their own catalog defines the same id, with no build; the
//! sender sends it only to those who asked. Through an older host or a CIC relay the selector
//! says the fleet cannot show it.

mod support;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use sc_core::engine::EngineOptions;
use sc_game::{GameApi, RecordedFrame, ReplayGame, ReplayOptions};
use sc_service::fleet::{FleetModel, LinkState};
use sc_service::{Service, ServiceOptions};
use support::test_relay::{Hosted, Options, TestRelay, Token};

/// A heart rate example and four more: a heart rate object on the telemetry's path, data only,
/// shared, beside four other shared values and one left unshared.
const SENDER: &str = r#"{ "format": 3, "data": {
        "my.heartrate": {"label": "Heart rate", "short": "HR", "kind": "number", "path": "actor.vitals.heart_rate", "unit": "bpm", "integer": true, "shareable": true, "dataKind": "number"},
        "my.stamina": {"label": "Stamina", "short": "STA", "kind": "number", "path": "actor.vitals.stamina", "fractionAsPercent": true, "shareable": true, "dataKind": "number"},
        "my.armed": {"label": "Armed", "short": "ARM", "kind": "bool", "path": "actor.armed", "shareable": true, "dataKind": "flag"},
        "my.mood": {"label": "Mood", "short": "MOOD", "kind": "text", "path": "actor.mood", "shareable": true, "dataKind": "text"},
        "my.water": {"label": "Water", "short": "H2O", "kind": "number", "path": "actor.vitals.water", "shareable": true, "dataKind": "number"},
        "my.thirst": {"label": "Thirst", "short": "THR", "kind": "number", "path": "actor.vitals.thirst", "shareable": false, "dataKind": "number"}
    } }"#;

/// The receiver defines one of them, in its own words and unit.
const RECEIVER: &str = r#"{ "format": 3, "data": {
        "my.heartrate": {"label": "Pulse", "short": "PUL", "kind": "number", "path": "actor.vitals.heart_rate", "unit": "/min", "integer": true, "dataKind": "number"}
    } }"#;

/// Later it defines a second, and presses Reload.
const RECEIVER_TWO: &str = r#"{ "format": 3, "data": {
        "my.heartrate": {"label": "Pulse", "short": "PUL", "kind": "number", "path": "actor.vitals.heart_rate", "unit": "/min", "integer": true, "dataKind": "number"},
        "my.armed": {"label": "Weapons hot", "short": "HOT", "kind": "bool", "path": "actor.armed", "words": ["HOT", "COLD"], "dataKind": "flag"}
    } }"#;

const SHARED: [&str; 5] = [
    "my.armed",
    "my.heartrate",
    "my.mood",
    "my.stamina",
    "my.water",
];

struct Player {
    service: Service,
    dir: tempfile::TempDir,
}

impl Player {
    /// A Hardpoint with `values` as its player's actions.json, if any.
    async fn start(values: Option<&str>) -> Self {
        let frame = json!({
            "vehicle": { "state": { "name": "Test ship",
                                    "flight": { "instruments": { "speed": 212 } } } },
            "actor": { "vitals": { "heart_rate": 72, "thirst": 40, "stamina": 0.6, "water": 3 },
                       "armed": true, "mood": "calm" },
        });
        Self::start_with(values, frame).await
    }

    /// As [`Player::start`], with the game sending `frame`.
    async fn start_with(values: Option<&str>, frame: Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        if let Some(text) = values {
            std::fs::write(dir.path().join("actions.json"), text).unwrap();
        }
        let frames = (0..10)
            .map(|i| RecordedFrame {
                t: f64::from(i) * 50.0,
                frame: frame.clone(),
            })
            .collect();
        let options = ReplayOptions {
            loop_playback: true,
            ..ReplayOptions::default()
        };
        let game = Arc::new(ReplayGame::new(frames, options).unwrap());
        let service = Service::start(ServiceOptions {
            port: 0,
            settings_dir: Some(dir.path().to_owned()),
            shipped_dir: None,
            bus_file: dir.path().join("bus.json"),
            game: Some(game as Arc<dyn GameApi>),
            game_address: None,
            engine: EngineOptions::default(),
            fleet_connector: None,
            relay: sc_service::relay::RelayOptions::default(),
        })
        .await
        .unwrap();
        Self { service, dir }
    }

    fn me(&self) -> String {
        self.service.fleet_client().public_key().to_string()
    }

    async fn host(&self, handle: &str) -> String {
        sc_service::fleet::host::start_hosting(
            self.service.fleet_host(),
            self.service.fleet_client(),
            0,
            handle,
        )
        .await
        .unwrap();
        self.service.fleet_host().loopback_invite().unwrap()
    }

    async fn join(&self, invite: &str, handle: &str) {
        self.service.fleet_client().join(invite, handle).unwrap();
        self.until("online", |m| m.link.state == LinkState::Online)
            .await;
    }

    async fn until(&self, what: &str, ok: impl Fn(&FleetModel) -> bool) -> FleetModel {
        for _ in 0..240 {
            let model = self.service.fleet().model();
            if ok(&model) {
                return model;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("timed out: {what}");
    }

    /// Writes `actions` as this player's actions.json and presses Reload.
    async fn reload_with(&self, actions: &str) {
        std::fs::write(self.dir.path().join("actions.json"), actions).unwrap();
        self.service.widgets().reload().await;
    }
}

fn page_json(model: &FleetModel) -> Value {
    serde_json::to_value(model).unwrap()
}

fn ids_on<'a>(model: &'a FleetModel, member: &str) -> Vec<&'a str> {
    model
        .members
        .iter()
        .find(|m| m.card.member == member)
        .map(|m| m.card.extra.ids().collect())
        .unwrap_or_default()
}

/// The values a widget reading `member` draws, as this player's page gets them.
fn values_of(model: &FleetModel, member: &str) -> Value {
    let page = page_json(model);
    page["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["member"] == member)
        .map_or(Value::Null, |m| m["values"].clone())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn five_shared_one_defined_only_that_one_arrives_and_a_second_connects_on_reload() {
    let viewer = Player::start(Some(RECEIVER)).await;
    let sender = Player::start(Some(SENDER)).await;
    let invite = viewer.host("Lark").await;
    sender.join(&invite, "Rook").await;

    // The sender's selector offers the five and never the unshared one; all five ticked.
    let offered = sender
        .until("offered", |m| m.extras.len() == SHARED.len())
        .await;
    assert!(
        offered
            .extras
            .iter()
            .all(|e| SHARED.contains(&e.id.as_str()))
    );
    assert!(
        sender
            .service
            .fleet_client()
            .set_consent(Some(&json!(["my.thirst"])))
            .is_err(),
        "false never appears and cannot be ticked"
    );
    let mut ticked = vec!["char.health"];
    ticked.extend(SHARED);
    sender
        .service
        .fleet_client()
        .set_consent(Some(&json!(ticked)))
        .unwrap();

    // Only the one the viewer defines arrives, drawn in the viewer's own words and unit.
    let rook = sender.me();
    let got = viewer
        .until("the pulse", |m| ids_on(m, &rook) == ["my.heartrate"])
        .await;
    let pulse = &values_of(&got, &rook)["my.heartrate"];
    assert_eq!(
        (pulse["label"].clone(), pulse["text"].clone()),
        (json!("Pulse"), json!("72 /min"))
    );
    // The other four are not sent to that player: the sender was asked for the one alone,
    // and sends only what it was asked for.
    let asked = |m: &FleetModel, id: &str| m.link.asked_extra.iter().any(|a| a == id);
    let own = sender.until("asked", |m| asked(m, "my.heartrate")).await;
    for other in ["my.armed", "my.mood", "my.stamina", "my.water"] {
        assert!(!asked(&own, other), "{other} is not asked for");
    }
    assert!(own.link.carries_extras);
    assert_eq!(own.link.consent_extra.len(), SHARED.len());
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(
        ids_on(&viewer.service.fleet().model(), &rook),
        ["my.heartrate"]
    );
    let session = viewer.service.fleet().model().link.fleet.clone();

    // A second definition and Reload: it connects too, with no rejoin.
    viewer.reload_with(RECEIVER_TWO).await;
    let both = viewer
        .until("the second", |m| {
            ids_on(m, &rook) == ["my.armed", "my.heartrate"]
        })
        .await;
    let hot = &values_of(&both, &rook)["my.armed"];
    assert_eq!(
        (
            hot["label"].clone(),
            hot["text"].clone(),
            hot["lamp"].clone()
        ),
        (json!("Weapons hot"), json!("HOT"), json!("on"))
    );
    let two = sender
        .until("asked for two", |m| {
            asked(m, "my.armed") && asked(m, "my.heartrate")
        })
        .await;
    assert!(!asked(&two, "my.mood"));
    let link = &viewer.service.fleet().model().link;
    assert_eq!(link.state, LinkState::Online);
    assert_eq!(link.fleet, session, "the same session, never rejoined");

    viewer.service.close().await;
    sender.service.close().await;
}

/// A widget reading a crewmate shows no data once they leave, and picks them up again when
/// they come back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_crewmate_who_leaves_shows_no_data_and_is_picked_up_on_return() {
    let viewer = Player::start(Some(RECEIVER)).await;
    let sender = Player::start(Some(SENDER)).await;
    let invite = viewer.host("Lark").await;
    sender.join(&invite, "Rook").await;
    sender
        .service
        .fleet_client()
        .set_consent(Some(&json!(["my.heartrate"])))
        .unwrap();
    let rook = sender.me();
    viewer
        .until("the pulse", |m| {
            !values_of(m, &rook)["my.heartrate"].is_null()
        })
        .await;

    let key = sender
        .service
        .fleet()
        .model()
        .link
        .fleet
        .unwrap()
        .key
        .to_string();
    sender.service.fleet_client().leave(&key).await.unwrap();
    viewer
        .until("gone", |m| values_of(m, &rook)["my.heartrate"].is_null())
        .await;

    sender
        .join(
            &viewer.service.fleet_host().loopback_invite().unwrap(),
            "Rook",
        )
        .await;
    sender
        .service
        .fleet_client()
        .set_consent(Some(&json!(["my.heartrate"])))
        .unwrap();
    let back = viewer
        .until("back", |m| !values_of(m, &rook)["my.heartrate"].is_null())
        .await;
    assert_eq!(
        values_of(&back, &rook)["my.heartrate"]["text"],
        json!("72 /min")
    );

    viewer.service.close().await;
    sender.service.close().await;
}

/// An older peer-to-peer host (fleet-proto 0.4.2, in `support/`) and a CIC relay carry the fixed
/// list only: the selector's tick says the fleet cannot show it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn through_an_older_host_or_a_cic_relay_the_fleet_cannot_show_a_ticked_extra() {
    let player = Player::start(Some(SENDER)).await;
    player
        .service
        .fleet_client()
        .set_consent(Some(&json!(["my.heartrate"])))
        .unwrap();

    let old = TestRelay::start(Options::default()).await;
    player.join(&old.invite("code-1"), "Lark").await;
    let model = player.service.fleet().model();
    assert!(!model.link.carries_extras);
    assert_eq!(model.link.consent_extra, ["my.heartrate"]);

    let token = Token {
        token: "A".repeat(43),
        user: "u-me".to_owned(),
        event: None,
    };
    let cic = TestRelay::start(Options {
        hosted: Some(Hosted {
            tokens: vec![token],
            users: vec![("u-me".to_owned(), "Lark".to_owned())],
            events: vec![one_event()],
            bound: vec![],
        }),
        ..Options::default()
    })
    .await;
    player
        .service
        .fleet_client()
        .join(&cic.connect_invite(&"A".repeat(43), None), "")
        .unwrap();
    let model = player
        .until("on the relay", |m| {
            m.link.fleet.as_ref().is_some_and(|f| f.hosted) && m.link.state == LinkState::Online
        })
        .await;
    assert!(!model.link.carries_extras);
    player.service.close().await;
}

fn one_event() -> fleet_proto::structure::EventStructure {
    use fleet_proto::structure::{EventInfo, EventState, EventStructure, Seat, Unit, UnitKind};
    EventStructure {
        event: EventInfo {
            id: "op-1".to_owned(),
            name: "Op One".to_owned(),
            state: EventState::Open,
        },
        admiral: None,
        units: vec![
            Unit {
                id: "fleet-1".to_owned(),
                kind: UnitKind::Fleet,
                name: "fleet-1".to_owned(),
                parent: None,
                lead: vec![],
                seats: vec![],
            },
            Unit {
                id: "ship-1".to_owned(),
                kind: UnitKind::Ship,
                name: "ship-1".to_owned(),
                parent: Some("fleet-1".to_owned()),
                lead: vec![],
                seats: vec![Seat {
                    member: "u-me".to_owned(),
                    role: fleet_proto::Role::Pilot,
                }],
            },
        ],
        unassigned: vec![],
    }
}

/// A shipped value every Hardpoint defines: a sender who marks it shareable and ticks it reaches
/// a receiver with no catalog of their own, whose stock definition draws it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stock_receiver_takes_a_shared_actor_heart_rate() {
    const SHARES_HEART_RATE: &str = r#"{ "format": 3, "data": {
        "actor.heart_rate": {"shareable": true}
    } }"#;
    let viewer = Player::start(None).await;
    let sender = Player::start(Some(SHARES_HEART_RATE)).await;
    let invite = viewer.host("Lark").await;
    sender.join(&invite, "Rook").await;
    sender
        .until("offered", |m| {
            m.extras.iter().any(|e| e.id == "actor.heart_rate")
        })
        .await;
    sender
        .service
        .fleet_client()
        .set_consent(Some(&json!(["char.health", "actor.heart_rate"])))
        .unwrap();
    let own = sender
        .until("asked", |m| {
            m.link.asked_extra.iter().any(|a| a == "actor.heart_rate")
        })
        .await;
    assert!(own.link.carries_extras);

    let rook = sender.me();
    let got = viewer
        .until("the heart rate", |m| {
            ids_on(m, &rook) == ["actor.heart_rate"]
        })
        .await;
    let hr = &values_of(&got, &rook)["actor.heart_rate"];
    assert_eq!(
        (hr["label"].clone(), hr["text"].clone()),
        (json!("Heart rate"), json!("72 bpm"))
    );
    let page = page_json(&got);
    assert_eq!(page["limits"]["extras"], json!(96));
    assert!(page["readyDefined"].as_u64().unwrap() > 0);

    viewer.service.close().await;
    sender.service.close().await;
}

/// A widget reading a crewmate asks for the card field it is built from: Rook ticks Speed, the
/// viewer saves a Speed widget reading Rook, no detail view is open, and the speed arrives. It
/// stops being asked for when the widget is removed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_speed_widget_reading_a_crewmate_gets_speed_with_no_detail_view_open() {
    let viewer = Player::start(None).await;
    let sender = Player::start(None).await;
    let invite = viewer.host("Lark").await;
    sender.join(&invite, "Rook").await;
    sender
        .service
        .fleet_client()
        .set_consent(Some(&json!(["ship.name", "detail.speed"])))
        .unwrap();
    let rook = sender.me();
    assert!(
        !viewer.service.fleet().subscription().wants("detail.speed"),
        "nothing reads Rook's speed yet"
    );

    let tab =
        |widgets: Value| json!({ "id": "reads", "name": "Reads", "rows": 6, "widgets": widgets });
    let speed = json!([{ "id": "spd", "kind": "widget", "widget": "ship.speed", "look": "readout",
                         "x": 0, "y": 0, "w": 3, "h": 2, "reads": rook }]);
    let known = sc_service::dashboard::Known::default();
    let problems = viewer
        .service
        .dashboards()
        .save_tab(&tab(speed), &known)
        .unwrap();
    assert!(problems.is_empty(), "{problems:?}");

    let got = viewer
        .until("Rook's speed", |m| {
            values_of(m, &rook)["ship.speed"]["text"]
                .as_str()
                .is_some_and(|t| t.starts_with("212"))
        })
        .await;
    assert_eq!(
        values_of(&got, &rook)["ship.speed"]["freshness"],
        json!("fresh")
    );
    assert!(viewer.service.fleet().subscription().wants("detail.speed"));

    let problems = viewer
        .service
        .dashboards()
        .save_tab(&tab(json!([])), &known)
        .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert!(
        !viewer.service.fleet().subscription().wants("detail.speed"),
        "no longer asked for"
    );

    viewer.service.close().await;
    sender.service.close().await;
}

/// A panel whose every slot is a value reads a crewmate as a single value does: Rook shares
/// Body, the viewer's Body panel reads Rook with no detail view open, and every slot fills.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_body_panel_reading_a_crewmate_fills_every_slot_with_no_detail_view_open() {
    const SHARES_BODY: &str = r#"{ "format": 3, "data": {
        "actor.heart_rate": {"shareable": true},
        "actor.body_temperature": {"shareable": true}
    } }"#;
    let frame = json!({
        "actor": { "vitals": { "health": { "current": 80, "max": 100 }, "heart_rate": 72,
                               "body_temperature": { "current": 36.9 } } },
    });
    let viewer = Player::start(None).await;
    let sender = Player::start_with(Some(SHARES_BODY), frame).await;
    let invite = viewer.host("Lark").await;
    sender.join(&invite, "Rook").await;
    sender
        .until("offered", |m| {
            m.extras.iter().any(|e| e.id == "actor.body_temperature")
        })
        .await;
    sender
        .service
        .fleet_client()
        .set_consent(Some(&json!([
            "char.health",
            "actor.heart_rate",
            "actor.body_temperature"
        ])))
        .unwrap();
    let rook = sender.me();

    let tab = json!({ "id": "reads", "name": "Reads", "rows": 6, "widgets": [
        { "id": "body", "kind": "widget", "widget": "panel.body", "look": "figure",
          "x": 0, "y": 0, "w": 4, "h": 6, "reads": rook }] });
    let known = sc_service::dashboard::Known::default();
    let problems = viewer.service.dashboards().save_tab(&tab, &known).unwrap();
    assert!(problems.is_empty(), "{problems:?}");

    let slots = [
        "actor.health",
        "actor.heart_rate",
        "actor.body_temperature",
        "actor.life",
    ];
    let got = viewer
        .until("every Body slot from Rook", |m| {
            let values = values_of(m, &rook);
            slots.iter().all(|id| values[id]["freshness"] == "fresh")
        })
        .await;
    let values = values_of(&got, &rook);
    let texts: Vec<&str> = slots
        .iter()
        .map(|id| values[id]["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["80%", "72 bpm", "36.9 °C", "UP"]);
    assert!(viewer.service.fleet().subscription().wants("char.health"));

    viewer.service.close().await;
    sender.service.close().await;
}
