//! The contract board end to end over TLS on loopback: a real Hardpoint shares contracts to a
//! relay that takes `contracts` and `ask` (the test relay in `support/`), and the same Hardpoint
//! against a relay with exactly the capabilities of the CIC release on fleet-proto 0.5.0, which closes
//! on any line type it does not know.

mod support;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use fleet_proto::Message;
use fleet_proto::contracts::{
    AskerAnswer, ContractKind, ContractShare, ContractStatus, OwnerAnswer, ShareRefusal, StepState,
};
use fleet_proto::hello::capability;
use sc_core::engine::EngineOptions;
use sc_game::{GameApi, RecordedFrame, ReplayGame, ReplayOptions};
use sc_service::fleet::LinkState;
use sc_service::{Service, ServiceOptions};
use support::test_relay::{Hosted, Options, TestRelay, Token};

/// Every line type a Hardpoint or CIC on fleet-proto 0.5.0 (Hardpoint 0.2 and that CIC release)
/// decodes; any other closes the connection.
const OLD_TYPES: &[&str] = &[
    "clientHello",
    "serverHello",
    "clientProof",
    "welcome",
    "refused",
    "subscribe",
    "card",
    "structure",
    "change",
    "join",
    "connect",
    "events",
    "choose",
    "joined",
    "roster",
    "changeRefused",
    "crewKey",
    "crew",
    "bye",
];

/// In a ship at Seraphim Station, in quantum travel to Lorville.
fn frame() -> Value {
    json!({
        "vehicle": { "state": { "name": "Test ship", "quantum_travel": {
            "state": "QUANTUM_TRAVEL_STATE_TRAVELING",
            "destination": { "id": "Stanton1_Lorville", "display_name": "Lorville" },
            "eta_seconds": 100.0, "remaining_distance_m": 1.0e9,
        } } },
        "actor": { "state": { "location": { "hierarchy": [
            { "id": "Stanton", "display_name": "Stanton" },
            { "id": "Crusader", "display_name": "Crusader" },
            { "id": "Seraphim", "display_name": "Seraphim Station" },
        ] } } },
    })
}

struct Player {
    service: Service,
    _dir: tempfile::TempDir,
}

impl Player {
    async fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let frames = (0..10)
            .map(|i| RecordedFrame {
                t: f64::from(i) * 50.0,
                frame: frame(),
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
        Self { service, _dir: dir }
    }

    fn cargo(&self, msg: Value) -> Value {
        self.service
            .cargo()
            .page_message(msg["type"].as_str().unwrap(), &msg, 1)
            .unwrap()
    }

    fn view(&self) -> Value {
        self.service.cargo().view()
    }

    fn saved(&self) -> String {
        std::fs::read_to_string(self._dir.path().join("cargo.json")).unwrap()
    }

    async fn join(&self, invite: &str) {
        self.service.fleet_client().join(invite, "").unwrap();
        for _ in 0..200 {
            if self.service.fleet().link().state == LinkState::Online {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("not online");
    }

    async fn until(&self, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..200 {
            let v = self.view();
            if ok(&v) {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("timed out: {what}: {}", self.view()["board"]);
    }

    /// A contract with two drops, added by hand; its entry id.
    fn add(&self) -> String {
        let r = self.cargo(json!({ "type": "cargo.add", "title": "Agricium haul", "source": "hand", "items": [
            { "commodity": "Agricium", "scu": 12, "pickup": "stanton.port-tressler", "destination": "stanton.microtech.nb-int-spaceport" },
            { "commodity": "Agricium", "scu": 8, "pickup": "stanton.port-tressler", "destination": "nyx.levski" },
        ] }));
        r["entry"].as_str().unwrap().to_owned()
    }
}

fn hosted_event() -> fleet_proto::structure::EventStructure {
    use fleet_proto::structure::{EventInfo, EventState, EventStructure, Seat, Unit, UnitKind};
    let unit = |id: &str, kind, parent: Option<&str>, seats: Vec<Seat>| Unit {
        id: id.to_owned(),
        kind,
        name: id.to_owned(),
        parent: parent.map(str::to_owned),
        lead: vec![],
        seats,
    };
    EventStructure {
        event: EventInfo {
            id: "op-1".to_owned(),
            name: "Op One".to_owned(),
            state: EventState::Open,
        },
        admiral: None,
        units: vec![
            unit("fleet-1", UnitKind::Fleet, None, vec![]),
            unit(
                "ship-1",
                UnitKind::Ship,
                Some("fleet-1"),
                vec![Seat {
                    member: "u-me".to_owned(),
                    role: fleet_proto::Role::Pilot,
                }],
            ),
        ],
        unassigned: vec![],
    }
}

fn relay(contracts: bool) -> Options {
    Options {
        hosted: Some(Hosted {
            tokens: vec![Token {
                token: "A".repeat(43),
                user: "u-me".to_owned(),
                event: None,
            }],
            users: vec![("u-me".to_owned(), "Lark".to_owned())],
            events: vec![hosted_event()],
            bound: vec![],
        }),
        crew: true,
        contracts,
        ..Options::default()
    }
}

fn row(share: &str, done: bool) -> ContractShare {
    ContractShare {
        share: share.to_owned(),
        owner: Some("u-2".to_owned()),
        handle: Some("Harrow".to_owned()),
        unit: Some("Red 1".to_owned()),
        letter: "A".to_owned(),
        title: "Waste removal, Hurston".to_owned(),
        kind: ContractKind::Direct,
        giver: None,
        ship: None,
        status: ContractStatus::Delivering,
        steps: vec![],
        done,
        location: None,
        away_since_ms: None,
    }
}

/// One message as the dashboard page sends it, over the portal socket; its result.
async fn page_call(service: &Service, msg: Value) -> Value {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::{Message as Ws, client::IntoClientRequest};
    let mut request = format!("ws://127.0.0.1:{}/portal", service.port())
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        "origin",
        format!("http://127.0.0.1:{}", service.port())
            .parse()
            .unwrap(),
    );
    let mut ws = tokio_tungstenite::connect_async(request).await.unwrap().0;
    let hello = json!({ "type": "hello", "token": service.token().as_str(), "client": "dash" });
    ws.send(Ws::Text(hello.to_string().into())).await.unwrap();
    let mut msg = msg;
    msg["id"] = json!(1);
    ws.send(Ws::Text(msg.to_string().into())).await.unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let m = tokio::time::timeout_at(deadline, ws.next())
            .await
            .expect("a result in time")
            .unwrap()
            .unwrap();
        if let Ws::Text(t) = m {
            let v: Value = serde_json::from_str(&t).unwrap();
            if v["type"] == "result" && v["id"] == 1 {
                return v["result"].clone();
            }
        }
    }
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(900)).await;
}

/// REQUIRED (design section 6): this Hardpoint with the CIC release on fleet-proto 0.5.0. Its welcome lists cards,
/// subscribe, structure, connect, tls-binding and crew, and it closes on any other line type.
/// With a contract to share, loaded taps and an ask, nothing new is written and the session
/// stays up; Share to CIC says why it cannot.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn against_cic_on_fleet_proto_0_5_nothing_of_the_board_is_sent_and_the_session_stays_up() {
    let relay = TestRelay::start(relay(false)).await;
    let player = Player::start().await;
    player
        .join(&relay.connect_invite(&"A".repeat(43), None))
        .await;
    assert!(
        relay.seen().hellos[0]
            .iter()
            .any(|c| c == capability::CONTRACTS),
        "offered, as an old relay ignores it"
    );
    let entry = player.add();
    let v = player
        .until("old cic", |v| v["board"]["availability"] == "oldCic")
        .await;
    assert_eq!(v["board"]["reason"], "This CIC can't show contracts yet");
    let r = player.cargo(json!({ "type": "cargo.share", "entry": entry, "location": true }));
    assert_eq!(r["problems"][0], "This CIC can't show contracts yet");
    for item in [0, 1, 0] {
        player.cargo(json!({ "type": "cargo.loaded", "entry": entry, "item": item }));
    }
    player.cargo(json!({ "type": "cargo.unshare", "entry": entry }));
    assert!(
        player
            .service
            .fleet_client()
            .board()
            .ask("AAAAAAAAAAAA")
            .is_err()
    );
    settle().await;
    {
        let seen = relay.seen();
        assert!(seen.unexpected.is_empty(), "{:?}", seen.unexpected);
        assert!(
            seen.types.iter().all(|t| OLD_TYPES.contains(&t.as_str())),
            "{:?}",
            seen.types
        );
        assert!(seen.types.iter().any(|t| t == "card"), "cards still go");
        assert_eq!(seen.handshakes, 1, "never dropped and reconnected");
    }
    assert_eq!(player.service.fleet().link().state, LinkState::Online);
    player.service.close().await;
}

/// The design's retention line: cargo.json keeps the share flag and the ticks, never a place
/// from the location, also after marks, Update CIC and a reconnect.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cargo_json_never_keeps_a_place_from_the_location() {
    let relay = TestRelay::start(relay(true)).await;
    let player = Player::start().await;
    player
        .join(&relay.connect_invite(&"A".repeat(43), None))
        .await;
    let entry = player.add();
    player
        .until("ready", |v| v["board"]["availability"] == "ready")
        .await;
    let r = player.cargo(json!({ "type": "cargo.share", "entry": entry, "location": true }));
    assert!(r["problems"].as_array().unwrap().is_empty(), "{r}");
    settle().await;
    let Some((_, Message::ContractShare(s))) = relay.seen().board.first().cloned() else {
        panic!("nothing shared")
    };
    assert!(
        s.location.is_some(),
        "the share itself carries the location"
    );
    let check = |when: &str| {
        let saved = player.saved();
        assert!(saved.contains(&s.share), "{when}: the share is kept");
        for place in ["Seraphim", "Crusader", "Lorville", "arrivesAtMs"] {
            assert!(!saved.contains(place), "{when}: {place} in {saved}");
        }
    };
    check("after Share");
    player.cargo(json!({ "type": "cargo.loaded", "entry": entry, "item": 0 }));
    settle().await;
    check("after a mark");
    player.cargo(json!({ "type": "cargo.share", "entry": entry, "location": true }));
    settle().await;
    check("after Update CIC");
}

/// Share, marks, edit and Update CIC, an admin removal and its state across a reconnect, a new
/// share, asks both ways, the location tick, and stop sharing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_board_flows_as_the_protocol_says() {
    let relay = TestRelay::start(relay(true)).await;
    let player = Player::start().await;
    player
        .join(&relay.connect_invite(&"A".repeat(43), None))
        .await;
    let entry = player.add();
    player
        .until("ready", |v| v["board"]["availability"] == "ready")
        .await;
    let v = player.view();
    assert_eq!(v["board"]["location"], true, "the tick starts on");
    assert_eq!(v["board"]["consentSeen"], false);
    let r = player.cargo(json!({ "type": "cargo.share", "entry": entry, "location": true }));
    assert!(r["problems"].as_array().unwrap().is_empty(), "{r}");
    let share = r["share"].as_str().unwrap().to_owned();
    let board = |relay: &TestRelay| relay.seen().board.clone();
    settle().await;
    let lines = board(&relay);
    let Some((_, Message::ContractShare(s))) = lines.first() else {
        panic!("{lines:?}")
    };
    assert!(s.check().is_ok());
    assert_eq!(s.share, share);
    assert_eq!(s.kind, ContractKind::MultiDrop);
    assert_eq!(s.status, ContractStatus::Traveling);
    let loc = s.location.clone().unwrap();
    assert_eq!(loc.place.as_deref(), Some("Crusader › Seraphim Station"));
    assert_eq!(loc.heading.as_deref(), Some("Lorville"));
    assert!(loc.arrives_at_ms.is_some());
    let text = String::from_utf8(Message::ContractShare(s.clone()).encode()).unwrap();
    assert!(!text.contains("istance"), "{text}");
    let v = player.view();
    assert_eq!(v["entries"][0]["board"]["state"], "shared");
    assert_eq!(v["board"]["consentSeen"], true);

    // Two quick taps: one progress line.
    let before = board(&relay).len();
    player.cargo(json!({ "type": "cargo.loaded", "entry": entry, "item": 0 }));
    player.cargo(json!({ "type": "cargo.loaded", "entry": entry, "item": 1 }));
    settle().await;
    let lines = board(&relay);
    let new: Vec<_> = lines[before..].iter().map(|(_, m)| m.clone()).collect();
    let [Message::ContractProgress(p)] = new.as_slice() else {
        panic!("{new:?}")
    };
    assert!(p.steps.iter().all(|m| m.state == StepState::Loaded));
    // Undo.
    player.cargo(json!({ "type": "cargo.loaded", "entry": entry, "item": 1 }));
    settle().await;
    let Some((_, Message::ContractProgress(p))) = board(&relay).last().cloned() else {
        panic!()
    };
    assert_eq!(p.steps[1].state, StepState::Todo);

    // An edit waits for Update CIC.
    let before = board(&relay).len();
    let added = player
        .cargo(json!({ "type": "cargo.item.add", "entry": entry, "commodity": "Tin", "scu": 2 }));
    let tin = added["item"].as_u64().unwrap();
    player.cargo(json!({ "type": "cargo.loaded", "entry": entry, "item": tin }));
    settle().await;
    assert_eq!(
        board(&relay).len(),
        before,
        "a step not pushed sends nothing"
    );
    let v = player.view();
    assert_eq!(v["entries"][0]["board"]["state"], "changed");
    let r = player.cargo(json!({ "type": "cargo.share", "entry": entry, "location": true }));
    assert_eq!(r["share"], share.as_str(), "Update CIC keeps the row");
    settle().await;
    let Some((_, Message::ContractShare(s))) = board(&relay).last().cloned() else {
        panic!()
    };
    assert_eq!(s.steps.len(), 3);
    assert_eq!(player.view()["entries"][0]["board"]["state"], "shared");

    // Untick: progress without location; the word "traveling" still goes.
    player.cargo(json!({ "type": "cargo.share", "entry": entry, "location": false }));
    settle().await;
    let Some((_, Message::ContractShare(s))) = board(&relay).last().cloned() else {
        panic!()
    };
    assert!(s.location.is_none());
    assert_eq!(s.status, ContractStatus::Traveling);
    assert_eq!(player.view()["board"]["location"], false, "remembered");

    // Asks: one for this player's share, answered; this player asks for another row.
    relay.inject(
        "u-me",
        Message::Ask {
            share: share.clone(),
            id: Some("k1".into()),
            from: Some("Kestrel".into()),
            for_ms: Some(600_000),
        },
    );
    let v = player
        .until("an ask", |v| {
            v["board"]["asks"].as_array().is_some_and(|a| !a.is_empty())
        })
        .await;
    assert_eq!(v["board"]["asks"][0]["from"], "Kestrel");
    assert_eq!(v["board"]["asks"][0]["letter"], "A");
    let r = page_call(
        &player.service,
        json!({ "type": "fleet.askReply", "ask": "k1", "answer": "notNow" }),
    )
    .await;
    assert_eq!(r["problems"], json!([]), "{r}");
    player
        .until("the ask answered", |v| {
            v["board"]["asks"].as_array().is_some_and(Vec::is_empty)
        })
        .await;
    relay.inject("u-me", Message::ContractShare(row("BBBBBBBBBBBB", false)));
    player
        .until("a row", |v| {
            v["board"]["rows"].as_array().is_some_and(|r| r.len() == 2)
        })
        .await;
    let r = page_call(
        &player.service,
        json!({ "type": "fleet.ask", "share": "BBBBBBBBBBBB" }),
    )
    .await;
    assert_eq!(r["problems"], json!([]), "{r}");
    relay.inject(
        "u-me",
        Message::AskAnswer {
            share: "BBBBBBBBBBBB".into(),
            answer: AskerAnswer::Share,
        },
    );
    player
        .until("an answer", |v| {
            v["board"]["mine"]["BBBBBBBBBBBB"] == "share"
        })
        .await;
    settle().await;
    let lines = board(&relay);
    assert!(lines.iter().any(
        |(_, m)| matches!(m, Message::AskReply { id, answer: OwnerAnswer::NotNow } if id == "k1")
    ));
    assert!(lines.iter().any(
        |(_, m)| matches!(m, Message::Ask { share, id: None, .. } if share == "BBBBBBBBBBBB")
    ));

    // An admin removes it: the state shows, and nothing is sent again, also after a reconnect.
    relay.inject(
        "u-me",
        Message::ContractRemoved {
            share: share.clone(),
        },
    );
    player
        .until("removed", |v| {
            v["entries"][0]["board"]["state"] == "removed"
        })
        .await;
    let before = board(&relay).len();
    relay.drop_connections();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    player
        .until("back", |v| v["board"]["availability"] == "ready")
        .await;
    player.cargo(json!({ "type": "cargo.loaded", "entry": entry, "item": 0 }));
    settle().await;
    assert_eq!(board(&relay).len(), before, "no automatic resend");
    // A new press: a new row.
    let r = player.cargo(json!({ "type": "cargo.share", "entry": entry, "location": true }));
    let again = r["share"].as_str().unwrap().to_owned();
    assert_ne!(again, share);
    settle().await;

    // A reconnect sends a shared row again, the same id.
    let before = board(&relay).len();
    relay.drop_connections();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    settle().await;
    let lines = board(&relay);
    assert!(
        lines[before..]
            .iter()
            .any(|(_, m)| matches!(m, Message::ContractShare(s) if s.share == again)),
        "{:?}",
        &lines[before..]
    );

    // Stop sharing.
    player.cargo(json!({ "type": "cargo.unshare", "entry": entry }));
    settle().await;
    let Some((_, Message::ContractUnshare { share: gone })) = board(&relay).last().cloned() else {
        panic!()
    };
    assert_eq!(gone, again);
    assert_eq!(player.view()["entries"][0]["board"]["state"], "off");
    assert!(relay.seen().unexpected.is_empty());
    player.service.close().await;
}

/// Owner away (fleet-proto 0.6.1): a row the relay stamps `awaySinceMs` reaches the Cargo view
/// with the field, for the page's mark, and loses it when the relay sends the row unstamped.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_away_owner_is_marked_until_back() {
    let relay = TestRelay::start(relay(true)).await;
    let player = Player::start().await;
    player
        .join(&relay.connect_invite(&"A".repeat(43), None))
        .await;
    player
        .until("ready", |v| v["board"]["availability"] == "ready")
        .await;
    let since = u64::try_from(now_ms()).unwrap() - 30_000;
    let away = ContractShare {
        away_since_ms: Some(since),
        ..row("BBBBBBBBBBBB", false)
    };
    relay.inject("u-me", Message::ContractShare(away));
    let v = player
        .until("away", |v| v["board"]["rows"][0]["awaySinceMs"] == since)
        .await;
    assert_eq!(v["board"]["rows"].as_array().map(Vec::len), Some(1));
    relay.inject("u-me", Message::ContractShare(row("BBBBBBBBBBBB", false)));
    let v = player
        .until("back", |v| {
            v["board"]["rows"][0].is_object() && v["board"]["rows"][0].get("awaySinceMs").is_none()
        })
        .await;
    assert_eq!(v["board"]["rows"].as_array().map(Vec::len), Some(1));
    player.service.close().await;
}

/// Refused shares (share-refused, fleet-proto 0.6.1): the hello offers the capability, and a
/// refusal reaches the Cargo view as the entry's state with its reason; a new press shares again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_share_shows_why_and_a_new_press_retries() {
    let relay = TestRelay::start(relay(true)).await;
    let player = Player::start().await;
    player
        .join(&relay.connect_invite(&"A".repeat(43), None))
        .await;
    let entry = player.add();
    player
        .until("ready", |v| v["board"]["availability"] == "ready")
        .await;
    assert!(
        relay
            .seen()
            .hellos
            .iter()
            .all(|h| h.iter().any(|c| c == capability::SHARE_REFUSED)),
        "{:?}",
        relay.seen().hellos
    );
    for (reason, word) in [
        (ShareRefusal::BoardFull, "boardFull"),
        (ShareRefusal::ShareLimit, "shareLimit"),
        (ShareRefusal::Other, "other"),
    ] {
        let r = player.cargo(json!({ "type": "cargo.share", "entry": entry, "location": false }));
        let share = r["share"].as_str().unwrap().to_owned();
        player
            .until("shared", |v| v["entries"][0]["board"]["state"] == "shared")
            .await;
        let before = relay.seen().board.clone().len();
        relay.inject(
            "u-me",
            Message::ContractRefused {
                share: share.clone(),
                reason,
            },
        );
        let v = player
            .until("refused", |v| {
                v["entries"][0]["board"]["state"] == "refused"
            })
            .await;
        assert_eq!(v["entries"][0]["board"]["refused"], word);
        assert_eq!(v["board"]["count"], 0, "not counted as shared");
        // An update already on the wire would be taken as a new share: the unshare takes it down.
        settle().await;
        let lines = relay.seen().board.clone();
        assert!(
            lines[before..]
                .iter()
                .any(|(_, m)| matches!(m, Message::ContractUnshare { share: s } if *s == share)),
            "{:?}",
            &lines[before..]
        );
    }
    assert!(relay.seen().unexpected.is_empty());
    assert_eq!(
        player.service.fleet().link().state,
        LinkState::Online,
        "the link stays up"
    );
    player.service.close().await;
}

/// Not a test: a relay with the board for trying Hardpoint by hand and for screenshots. Writes
/// its invite to `HP_DEMO_INVITE` and runs for `HP_DEMO_SECS` (default 600). It puts three other
/// members' rows on the board, one of them with its owner away since a minute before, asks for the first contract the player shares ("Kestrel"),
/// removes the second one as an admin would, after two seconds, and answers each of the
/// player's asks with Share.
///
/// ```sh
/// HP_DEMO_INVITE=/tmp/invite cargo test -p sc-service --test contracts -- --ignored board_demo --nocapture
/// ```
///
/// With `HP_DEMO_REFUSE=boardFull` (or `shareLimit`, `other`) the player's first share is refused
/// with that reason instead of asked for.
///
/// With `HP_DEMO_OLD=1` it is a relay of the CIC release on fleet-proto 0.5.0 instead, for the "can't show contracts" state.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a demo relay, run by hand"]
async fn board_demo() {
    // HP_DEMO_OLD=1: a relay with the capabilities of the CIC release on fleet-proto 0.5.0, and no board lines.
    let old = std::env::var_os("HP_DEMO_OLD").is_some();
    // HP_DEMO_REFUSE=boardFull, shareLimit or other: the player's first share is refused so.
    let refuse: Option<ShareRefusal> = std::env::var("HP_DEMO_REFUSE")
        .ok()
        .filter(|r| !r.is_empty())
        .map(|r| serde_json::from_value(json!(r)).unwrap());
    let relay = TestRelay::start(relay(!old)).await;
    let path = std::env::var("HP_DEMO_INVITE").expect("HP_DEMO_INVITE");
    std::fs::write(&path, relay.connect_invite(&"A".repeat(43), None)).unwrap();
    let secs: u64 = std::env::var("HP_DEMO_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(600);
    let traveling = ContractShare {
        status: ContractStatus::Traveling,
        steps: vec![
            step(1, 1, "Waste", StepState::Delivered),
            step(2, 2, "Waste", StepState::Loaded),
            step(3, 3, "Waste", StepState::Todo),
        ],
        location: Some(fleet_proto::contracts::Location {
            place: Some("Hurston › Lorville".into()),
            heading: Some("Everus Harbor".into()),
            arrives_at_ms: Some(now_ms() + 6 * 60_000),
        }),
        ..row("BBBBBBBBBBBB", false)
    };
    let done = ContractShare {
        handle: Some("Rook".into()),
        unit: None,
        letter: "C".into(),
        title: "Medical supplies, Stanton".into(),
        status: ContractStatus::Done,
        steps: vec![step(1, 1, "Medical Supplies", StepState::Delivered)],
        location: None,
        ..row("CCCCCCCCCCCC", true)
    };
    let away = ContractShare {
        owner: Some("u-3".into()),
        handle: Some("Lark".into()),
        unit: Some("Red 2".into()),
        letter: "D".into(),
        title: "Waste removal, Crusader".into(),
        status: ContractStatus::Loading,
        steps: vec![
            step(1, 1, "Waste", StepState::Delivered),
            step(2, 2, "Waste", StepState::Todo),
        ],
        location: Some(fleet_proto::contracts::Location {
            place: Some("Crusader › Seraphim Station".into()),
            heading: None,
            arrives_at_ms: None,
        }),
        ..row("DDDDDDDDDDDD", false)
    };
    let mut seen_shares: Vec<String> = Vec::new();
    let mut answered = 0;
    let mut joined = false;
    let end = tokio::time::Instant::now() + Duration::from_secs(secs);
    while tokio::time::Instant::now() < end {
        let handshakes = relay.seen().handshakes;
        if handshakes > 0 && !joined && !old {
            joined = true;
            tokio::time::sleep(Duration::from_millis(500)).await;
            relay.inject("u-me", Message::ContractShare(traveling.clone()));
            relay.inject("u-me", Message::ContractShare(done.clone()));
            let since = u64::try_from(now_ms()).unwrap() - 60_000;
            relay.inject(
                "u-me",
                Message::ContractShare(ContractShare {
                    away_since_ms: Some(since),
                    ..away.clone()
                }),
            );
        }
        let new: Vec<String> = relay
            .seen()
            .board
            .iter()
            .filter_map(|(_, m)| match m {
                Message::ContractShare(s) => Some(s.share.clone()),
                _ => None,
            })
            .filter(|s| !seen_shares.contains(s))
            .collect();
        for share in new {
            seen_shares.push(share.clone());
            println!("share {} from the player", seen_shares.len());
            if let Some(reason) = refuse.filter(|_| seen_shares.len() == 1) {
                relay.inject("u-me", Message::ContractRefused { share, reason });
            } else if seen_shares.len() == 1 {
                relay.inject(
                    "u-me",
                    Message::Ask {
                        share,
                        id: Some("k1".into()),
                        from: Some("Kestrel".into()),
                        for_ms: Some(600_000),
                    },
                );
            } else if seen_shares.len() == 2 {
                tokio::time::sleep(Duration::from_secs(2)).await;
                relay.inject("u-me", Message::ContractRemoved { share });
            }
        }
        // The player's asks: Harrow says Share.
        let asks: Vec<String> = relay
            .seen()
            .board
            .iter()
            .filter_map(|(_, m)| match m {
                Message::Ask {
                    share, id: None, ..
                } => Some(share.clone()),
                _ => None,
            })
            .collect();
        for share in asks.into_iter().skip(answered) {
            answered += 1;
            relay.inject(
                "u-me",
                Message::AskAnswer {
                    share,
                    answer: AskerAnswer::Share,
                },
            );
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn step(id: u32, n: u32, commodity: &str, state: StepState) -> fleet_proto::contracts::Step {
    fleet_proto::contracts::Step {
        id,
        n,
        commodity: commodity.to_owned(),
        scu: Some(12),
        pickup: Some("Lorville".to_owned()),
        drop: Some("Everus Harbor".to_owned()),
        state,
    }
}

fn now_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}
