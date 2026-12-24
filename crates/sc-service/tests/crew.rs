//! Crew sharing end to end over TLS on loopback: real Hardpoints hosting and joining a
//! peer-to-peer session, sharing a ship through a relay that takes crew lines, and the new
//! client against a v0.1.1 host and a CIC relay on fleet-proto 0.4.2 (the test relay in
//! `support/`, which refuses crew lines as they do).

mod support;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use fleet_proto::hello::capability;
use sc_core::engine::EngineOptions;
use sc_game::{GameApi, RecordedFrame, ReplayGame, ReplayOptions};
use sc_service::fleet::crew::{Availability, CrewView, NEEDS_P2P, OLD_HOST, UpdateKind};
use sc_service::fleet::{FleetCrew, LinkState};
use sc_service::{Service, ServiceOptions};
use support::test_relay::{Hosted, Options, TestRelay, Token};

struct Player {
    service: Service,
    dir: tempfile::TempDir,
}

impl Player {
    async fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let frames = (0..10)
            .map(|i| RecordedFrame {
                t: f64::from(i) * 50.0,
                frame: json!({ "vehicle": { "state": { "name": "Test ship" } } }),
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

    fn crew(&self) -> &Arc<FleetCrew> {
        self.service.fleet_client().crew()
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
        self.until_link("online", |s| s == LinkState::Online).await;
    }

    async fn until_link(&self, what: &str, ok: impl Fn(LinkState) -> bool) {
        for _ in 0..200 {
            if ok(self.service.fleet().link().state) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("timed out: {what}");
    }

    async fn until(&self, what: &str, ok: impl Fn(&CrewView) -> bool) -> CrewView {
        for _ in 0..200 {
            let view = self.crew().view();
            if ok(&view) {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("timed out: {what}: {:?}", self.crew().view());
    }

    /// Ready for crew lines, and the roster lists `others` ready too.
    async fn ready_with(&self, others: &[&Player]) {
        let ids: Vec<String> = others.iter().map(|p| p.me()).collect();
        self.until("crew ready", |v| {
            v.availability == Availability::Ready
                && ids
                    .iter()
                    .all(|id| v.candidates.iter().any(|c| &c.member == id && c.ready))
        })
        .await;
    }
}

fn ship<'a>(view: &'a CrewView, id: &str) -> Option<&'a sc_service::fleet::crew::ShipView> {
    view.ships.iter().find(|s| s.id == id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_crew_picked_gets_the_ship_and_a_host_off_the_crew_reads_nothing() {
    let (host, owner, mate, other) = (
        Player::start().await,
        Player::start().await,
        Player::start().await,
        Player::start().await,
    );
    let invite = host.host("Host").await;
    owner.join(&invite, "Owner").await;
    mate.join(&invite, "Mate").await;
    other.join(&invite, "Other").await;
    owner.ready_with(&[&host, &mate, &other]).await;
    mate.ready_with(&[&owner]).await;

    let id = owner.crew().open_ship("Hauler").unwrap();
    owner.crew().add(&id, &mate.me()).unwrap();
    let seen = mate.until("the ship", |v| ship(v, &id).is_some()).await;
    let s = ship(&seen, &id).unwrap();
    assert_eq!((s.owner.as_str(), s.mine), (owner.me().as_str(), false));
    assert_eq!(s.owner_handle, "Owner");

    owner
        .crew()
        .send_plan(&id, json!({ "grid": [1, 2, 3] }))
        .unwrap();
    mate.until("the plan", |v| {
        ship(v, &id).and_then(|s| s.plan.clone()) == Some(json!({ "grid": [1, 2, 3] }))
    })
    .await;
    mate.crew()
        .send_entries(&id, json!([{ "contract": "A" }]))
        .unwrap();
    owner
        .until("the mate's entries", |v| {
            ship(v, &id).is_some_and(|s| s.entries.iter().any(|e| e.owner == mate.me()))
        })
        .await;

    // Neither the host (relaying, not crew) nor the other member got anything.
    tokio::time::sleep(Duration::from_millis(300)).await;
    for p in [&host, &other] {
        let v = p.crew().view();
        assert!(v.ships.is_empty() && v.updates.is_empty(), "{v:?}");
    }

    // Removed: off the ship at once; their entries stay aboard, marked with them.
    owner.crew().remove(&id, &mate.me()).unwrap();
    let off = mate.until("removed", |v| v.ships.is_empty()).await;
    assert_eq!(off.updates.last().unwrap().kind, UpdateKind::Removed);
    let kept = owner.crew().view();
    let e = &ship(&kept, &id).unwrap().entries;
    assert_eq!(e.len(), 1);
    assert!(!e[0].on_crew);
    assert_eq!(e[0].handle, "Mate");
    // An update after removal never reaches them.
    owner.crew().send_plan(&id, json!({ "grid": [] })).unwrap();
    owner.crew().remove_entries(&id, &mate.me()).unwrap();
    assert!(ship(&owner.crew().view(), &id).unwrap().entries.is_empty());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(mate.crew().view().ships.is_empty());

    for p in [owner, mate, other, host] {
        p.service.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_added_later_gets_everything_and_a_leaver_s_cargo_stays_aboard() {
    let (owner, a, b) = (
        Player::start().await,
        Player::start().await,
        Player::start().await,
    );
    // The owner hosts: the host is crew, so it reads its own ship.
    let invite = owner.host("Owner").await;
    a.join(&invite, "Able").await;
    b.join(&invite, "Baker").await;
    owner.ready_with(&[&a, &b]).await;
    a.ready_with(&[&owner, &b]).await;

    let id = owner.crew().open_ship("Hauler").unwrap();
    owner.crew().add(&id, &a.me()).unwrap();
    a.until("the ship", |v| ship(v, &id).is_some()).await;
    // A large plan, many parts long.
    let big: Vec<Value> = (0..6000)
        .map(|i| json!({ "box": i, "at": [i % 7, i % 5, i % 3], "contract": "Delivery to Lorville" }))
        .collect();
    let plan = json!({ "boxes": big });
    assert!(plan.to_string().len() > 200 * 1024);
    owner.crew().send_plan(&id, plan.clone()).unwrap();
    a.crew().send_entries(&id, json!(["a-1"])).unwrap();
    a.until("the large plan", |v| {
        ship(v, &id).and_then(|s| s.plan.as_ref()) == Some(&plan)
    })
    .await;
    owner
        .until("a's entries", |v| {
            ship(v, &id).is_some_and(|s| s.entries.len() == 1)
        })
        .await;

    // Added later: the whole current state, plan and entries.
    owner.crew().add(&id, &b.me()).unwrap();
    let v = b
        .until("the whole state", |v| {
            ship(v, &id).is_some_and(|s| s.plan.as_ref() == Some(&plan) && s.entries.len() == 1)
        })
        .await;
    assert_eq!(ship(&v, &id).unwrap().crew.len(), 2);

    // A leaves without taking their entries: they stay aboard, marked with A.
    a.crew().leave(&id, false).unwrap();
    assert!(a.crew().view().ships.is_empty());
    let v = b
        .until("a gone from the crew", |v| {
            ship(v, &id).is_some_and(|s| s.crew.len() == 1)
        })
        .await;
    let e = &ship(&v, &id).unwrap().entries;
    assert_eq!(
        (e[0].owner.as_str(), e[0].on_crew),
        (a.me().as_str(), false)
    );
    // The ship's owner may not be left.
    assert!(owner.crew().leave(&id, false).is_err());
    // Only the ship's owner adds crew.
    assert!(b.crew().add(&id, &a.me()).is_err());

    // Closed: the crew drops it.
    owner.crew().close_ship(&id).unwrap();
    let v = b.until("closed", |v| v.ships.is_empty()).await;
    assert_eq!(v.updates.last().unwrap().kind, UpdateKind::Closed);

    for p in [a, b, owner] {
        p.service.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn several_ships_in_one_session_each_have_their_own_crew() {
    let (host, a, b, c) = (
        Player::start().await,
        Player::start().await,
        Player::start().await,
        Player::start().await,
    );
    let invite = host.host("Host").await;
    for (p, h) in [(&a, "Able"), (&b, "Baker"), (&c, "Charlie")] {
        p.join(&invite, h).await;
    }
    a.ready_with(&[&b, &c]).await;
    b.ready_with(&[&a, &c]).await;

    let one = a.crew().open_ship("One").unwrap();
    let two = b.crew().open_ship("Two").unwrap();
    a.crew().add(&one, &b.me()).unwrap();
    b.crew().add(&two, &c.me()).unwrap();
    b.until("ship one", |v| ship(v, &one).is_some()).await;
    c.until("ship two", |v| ship(v, &two).is_some()).await;
    a.crew().send_plan(&one, json!("plan one")).unwrap();
    b.crew().send_plan(&two, json!("plan two")).unwrap();
    b.until("plan one", |v| {
        ship(v, &one).and_then(|s| s.plan.clone()) == Some(json!("plan one"))
    })
    .await;
    c.until("plan two", |v| {
        ship(v, &two).and_then(|s| s.plan.clone()) == Some(json!("plan two"))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(ship(&c.crew().view(), &one).is_none());
    assert!(ship(&a.crew().view(), &two).is_none());
    assert_eq!(b.crew().view().ships.len(), 2);

    for p in [a, b, c, host] {
        p.service.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_outlives_the_session() {
    let (owner, mate) = (Player::start().await, Player::start().await);
    let invite = owner.host("Owner").await;
    mate.join(&invite, "Mate").await;
    owner.ready_with(&[&mate]).await;
    let id = owner.crew().open_ship("Hauler").unwrap();
    owner.crew().add(&id, &mate.me()).unwrap();
    owner.crew().send_plan(&id, json!({ "grid": 1 })).unwrap();
    mate.until("the plan", |v| {
        ship(v, &id).is_some_and(|s| s.plan.is_some())
    })
    .await;

    // The host stops: the session ends for both (the host says bye, so the member does not
    // keep the ship while it tries the host again), and every shared ship goes with it.
    sc_service::fleet::host::stop_hosting(owner.service.fleet_host(), owner.service.fleet_client())
        .await;
    let v = owner.crew().view();
    assert!(v.ships.is_empty() && v.updates.is_empty(), "{v:?}");
    mate.until("the session over", |v| {
        v.ships.is_empty() && v.availability != Availability::Ready
    })
    .await;
    // Nothing written to the settings folder carries it.
    for p in [&owner, &mate] {
        for file in std::fs::read_dir(p.dir.path()).unwrap() {
            let text = std::fs::read(file.unwrap().path()).unwrap_or_default();
            assert!(!String::from_utf8_lossy(&text).contains("Hauler"));
        }
    }
    for p in [mate, owner] {
        p.service.close().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_member_with_a_v0_1_1_host_sends_no_crew_line_and_stays_connected() {
    // A host on fleet-proto 0.4.2 offers no `crew` and closes on a line it does not know.
    let relay = TestRelay::start(Options::default()).await;
    let player = Player::start().await;
    player.join(&relay.invite("code-1"), "Lark").await;
    let v = player
        .until("old host", |v| v.availability == Availability::OldHost)
        .await;
    assert_eq!(v.problem, Some(OLD_HOST));
    assert!(v.hint.is_none());
    assert_eq!(player.crew().open_ship("Hauler"), Err(OLD_HOST.to_owned()));
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(player.service.fleet().link().state, LinkState::Online);
    {
        let seen = relay.seen();
        assert!(seen.unexpected.is_empty(), "{:?}", seen.unexpected);
        // Peer to peer, the new client offers crew; the old host ignores it.
        assert!(seen.hellos[0].iter().any(|c| c == capability::CREW));
        assert!(!seen.cards.is_empty(), "cards still flow");
    }
    player.service.close().await;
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
    let seat = |m: &str, role| Seat {
        member: m.to_owned(),
        role,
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
                vec![
                    seat("u-me", fleet_proto::Role::Pilot),
                    seat("u-mate", fleet_proto::Role::Crew),
                ],
            ),
        ],
        unassigned: vec![],
    }
}

fn hosted(crew: bool) -> Options {
    let token = |t: char, user: &str| Token {
        token: t.to_string().repeat(43),
        user: user.to_owned(),
        event: None,
    };
    Options {
        hosted: Some(Hosted {
            tokens: vec![token('A', "u-me"), token('E', "u-mate")],
            users: vec![
                ("u-me".to_owned(), "Lark".to_owned()),
                ("u-mate".to_owned(), "Mate".to_owned()),
            ],
            events: vec![hosted_event()],
            bound: vec![],
        }),
        crew,
        ..Options::default()
    }
}

/// M2: a 0.2.0 Hardpoint on a relay whose welcome has no `crew` (the CIC relay on fleet-proto
/// 0.4.2) offers it, as the old relay ignores it, then sends no crew line and no crew key.
#[tokio::test(flavor = "multi_thread")]
async fn against_a_welcome_without_crew_nothing_crew_is_sent() {
    let relay = TestRelay::start(hosted(false)).await;
    let player = Player::start().await;
    player
        .join(&relay.connect_invite(&"A".repeat(43), None), "")
        .await;
    let v = player
        .until("hosted", |v| v.availability == Availability::Hosted)
        .await;
    assert_eq!(v.problem, Some(NEEDS_P2P));
    for refused in [
        player.crew().open_ship("Hauler").map(|_| ()),
        player.crew().add("ship-1", "u-2"),
        player.crew().leave("ship-1", false),
        player.crew().send_plan("ship-1", json!({})),
    ] {
        assert_eq!(refused, Err(NEEDS_P2P.to_owned()));
    }
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(player.service.fleet().link().state, LinkState::Online);
    {
        let seen = relay.seen();
        assert!(seen.unexpected.is_empty(), "{:?}", seen.unexpected);
        assert!(seen.crew_keys.is_empty() && seen.crew_lines == 0);
        assert!(
            seen.hellos
                .iter()
                .all(|h| h.iter().any(|c| c == capability::CREW)),
            "{:?}",
            seen.hellos
        );
    }
    player.service.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_hardpoints_share_a_ship_through_a_relay_that_takes_crew() {
    let relay = TestRelay::start(hosted(true)).await;
    let (owner, mate) = (Player::start().await, Player::start().await);
    owner
        .join(&relay.connect_invite(&"A".repeat(43), None), "")
        .await;
    mate.join(&relay.connect_invite(&"E".repeat(43), None), "")
        .await;
    for (p, other) in [(&owner, "u-mate"), (&mate, "u-me")] {
        p.until("crew ready", |v| {
            v.availability == Availability::Ready
                && v.candidates.iter().any(|c| c.member == other && c.ready)
        })
        .await;
    }
    let id = owner.crew().open_ship("Hauler").unwrap();
    owner.crew().add(&id, "u-mate").unwrap();
    let seen = mate.until("the ship", |v| ship(v, &id).is_some()).await;
    assert_eq!(ship(&seen, &id).unwrap().owner, "u-me");
    owner
        .crew()
        .send_plan(&id, json!({ "grid": [4, 5] }))
        .unwrap();
    mate.until("the plan", |v| {
        ship(v, &id).and_then(|s| s.plan.clone()) == Some(json!({ "grid": [4, 5] }))
    })
    .await;
    {
        let seen = relay.seen();
        assert!(seen.unexpected.is_empty(), "{:?}", seen.unexpected);
        let mut keys = seen.crew_keys.clone();
        keys.sort();
        assert_eq!(keys, ["u-mate", "u-me"], "each key checked for the event");
        assert!(seen.crew_lines >= 2);
    }
    for p in [owner, mate] {
        p.service.close().await;
    }
}

/// The Cargo tab on a shared ship: one letter sequence across all owners, the ship owner's
/// contracts first, then each member's (cargo build plan 3.7).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shared_ship_letters_its_contracts_across_all_owners() {
    let (owner, mate) = (Player::start().await, Player::start().await);
    let invite = owner.host("Owner").await;
    mate.join(&invite, "Mate").await;
    owner.ready_with(&[&mate]).await;
    mate.ready_with(&[&owner]).await;
    let cargo = |p: &Player, msg: Value| {
        p.service
            .cargo()
            .page_message(msg["type"].as_str().unwrap(), &msg, 1)
            .unwrap()
    };
    let add = |title: &str, dest: &str| json!({ "type": "cargo.add", "title": title, "source": "hand", "items": [{ "commodity": "Copper", "scu": 4, "pickup": "stanton.port-tressler", "destination": dest }] });
    // Each holds one contract, and each ledger calls its own A.
    cargo(&owner, add("Copper run", "nyx.levski"));
    cargo(
        &mate,
        add("Tungsten run", "stanton.microtech.nb-int-spaceport"),
    );
    let letters = |p: &Player| -> Vec<(String, String)> {
        let v = cargo(p, json!({ "type": "cargo.get" }));
        v["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["letter"].as_str().unwrap().to_owned(),
                    e["title"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    assert_eq!(
        letters(&mate),
        [("A".to_owned(), "Tungsten run".to_owned())]
    );

    let id = cargo(
        &owner,
        json!({ "type": "cargo.crew.open", "name": "Hauler" }),
    )["ship"]
        .as_str()
        .unwrap()
        .to_owned();
    cargo(
        &owner,
        json!({ "type": "cargo.crew.add", "ship": id, "member": mate.me() }),
    );
    mate.until("the ship", |v| ship(v, &id).is_some()).await;
    cargo(&mate, json!({ "type": "cargo.crew.use", "ship": id }));
    owner
        .until("the mate's contract", |v| {
            ship(v, &id).is_some_and(|s| s.entries.iter().any(|e| e.owner == mate.me()))
        })
        .await;
    mate.until("the owner's contract", |v| {
        ship(v, &id).is_some_and(|s| s.entries.iter().any(|e| e.owner == owner.me()))
    })
    .await;

    let want = [
        ("A".to_owned(), "Copper run".to_owned()),
        ("B".to_owned(), "Tungsten run".to_owned()),
    ];
    assert_eq!(letters(&owner), want, "A and B, not A and A");
    assert_eq!(letters(&mate), want);
    // A box recorded on the ship carries the ship letter.
    let mate_entry = cargo(&mate, json!({ "type": "cargo.get" }))["entries"][1]["id"].clone();
    cargo(
        &mate,
        json!({ "type": "cargo.ship", "className": "DRAK_Golem_OX" }),
    );
    cargo(
        &mate,
        json!({ "type": "cargo.box.add", "entry": mate_entry, "item": 0, "size": 2 }),
    );
    assert_eq!(
        cargo(&mate, json!({ "type": "cargo.get" }))["plan"]["queue"][0]["letter"],
        "B"
    );
    // Outside the shared ship, the mate's own ledger letters apply again.
    cargo(&mate, json!({ "type": "cargo.crew.use", "ship": null }));
    assert_eq!(
        letters(&mate),
        [("A".to_owned(), "Tungsten run".to_owned())]
    );

    for p in [mate, owner] {
        p.service.close().await;
    }
}

/// Boxes a crew member adds back to back on a shared ship all stay, on both sides: a crew
/// change that arrives between two adds must not put an older plan back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn boxes_added_back_to_back_on_a_shared_ship_all_stay() {
    let (owner, mate) = (Player::start().await, Player::start().await);
    let invite = owner.host("Owner").await;
    mate.join(&invite, "Mate").await;
    owner.ready_with(&[&mate]).await;
    mate.ready_with(&[&owner]).await;
    let cargo = |p: &Player, msg: Value| {
        p.service
            .cargo()
            .page_message(msg["type"].as_str().unwrap(), &msg, 1)
            .unwrap()
    };
    cargo(
        &mate,
        json!({ "type": "cargo.add", "title": "Bulk run", "source": "hand", "items": [{ "commodity": "Copper", "scu": 64, "pickup": "stanton.port-tressler", "destination": "nyx.levski" }] }),
    );
    let id = cargo(
        &owner,
        json!({ "type": "cargo.crew.open", "name": "Hauler" }),
    )["ship"]
        .as_str()
        .unwrap()
        .to_owned();
    cargo(
        &owner,
        json!({ "type": "cargo.crew.add", "ship": id, "member": mate.me() }),
    );
    mate.until("the ship", |v| ship(v, &id).is_some()).await;
    cargo(&mate, json!({ "type": "cargo.crew.use", "ship": id }));
    owner
        .until("the mate's contract", |v| {
            ship(v, &id).is_some_and(|s| s.entries.iter().any(|e| e.owner == mate.me()))
        })
        .await;
    let entry = cargo(&mate, json!({ "type": "cargo.get" }))["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["title"] == "Bulk run")
        .unwrap()["id"]
        .clone();
    cargo(
        &mate,
        json!({ "type": "cargo.ship", "className": "DRAK_Golem_OX" }),
    );
    let mut added = 0;
    for _ in 0..16 {
        let r = cargo(
            &mate,
            json!({ "type": "cargo.box.add", "entry": entry, "item": 0, "size": 2 }),
        );
        assert!(r["box"].is_number(), "{r}");
        added += 1;
    }
    let queued = |plan: &Value| plan["queue"].as_array().map_or(0, Vec::len);
    let mut seen = (0, 0);
    for _ in 0..200 {
        let mine = queued(&cargo(&mate, json!({ "type": "cargo.get" }))["plan"]);
        let theirs = ship(&owner.crew().view(), &id)
            .and_then(|s| s.plan.clone())
            .map_or(0, |p| queued(&p));
        seen = (mine, theirs);
        if seen == (added, added) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(seen, (added, added), "(the mate's queue, the owner's copy)");

    for p in [mate, owner] {
        p.service.close().await;
    }
}
