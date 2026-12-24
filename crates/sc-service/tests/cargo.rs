//! The Cargo and Map tabs end to end on a replayed game: the Ling hauling contract of the LIVE
//! 5.0.0 hauling test (sc-cargo's fixtures), tracked at Levski in a Golem OX, its page pasted,
//! its boxes recorded and placed, routed, done, and kept across a restart. No game action is sent.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use sc_core::engine::EngineOptions;
use sc_game::{GameApi, RecordedFrame, ReplayGame, ReplayOptions};
use sc_service::{Service, ServiceOptions};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const LING_TITLE: &str =
    "Cargo Hauling Opportunity with Ling Hauling | Levski > NB Int. Spaceport [100 Rep] [BP]";
const LING_PAGE: &str = include_str!("../../sc-cargo/tests/fixtures/ling-contract-page.txt");
const NBIS: &str = "stanton.microtech.nb-int-spaceport";

/// A frame in the Golem OX at Levski with the Ling contract tracked (revision 1).
fn at_levski() -> Value {
    json!({
        "vehicle": { "state": { "name": "Golem OX", "class_name": "DRAK_Golem_OX" } },
        "actor": { "state": {
            "location": { "hierarchy": [
                { "id": "NyxSolarSystem", "display_name": "Nyx System" },
                { "id": "Nyx_Levski", "display_name": "Levski" },
            ] },
            "tracked_contract": { "revision": 1, "details": {
                "contract_id": "f7cb7b85", "title": LING_TITLE, "giver_name": "Ling Family Hauling",
                "current_objective": { "text": "Deliver 0/24 SCU of Distilled Spirits to Stanton System" },
                "objectives_total": 4,
            } },
        } },
    })
}

async fn start(dir: &Path, frames: Vec<Value>) -> (Service, Arc<ReplayGame>) {
    let frames = frames
        .into_iter()
        .zip(0..)
        .map(|(frame, i)| RecordedFrame {
            t: f64::from(i) * 20.0,
            frame,
        })
        .collect();
    let game = Arc::new(
        ReplayGame::new(
            frames,
            ReplayOptions {
                loop_playback: true,
                ..ReplayOptions::default()
            },
        )
        .unwrap(),
    );
    let service = Service::start(ServiceOptions {
        port: 0,
        settings_dir: Some(dir.to_owned()),
        shipped_dir: None,
        bus_file: dir.join("bus.json"),
        game: Some(Arc::clone(&game) as Arc<dyn GameApi>),
        engine: EngineOptions::default(),
        game_address: None,
        fleet_connector: None,
        relay: sc_service::relay::RelayOptions::default(),
    })
    .await
    .unwrap();
    (service, game)
}

struct Page {
    ws: Socket,
    next_id: u32,
    last: Option<Value>,
}

impl Page {
    async fn open(service: &Service) -> Page {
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
        ws.send(Message::Text(hello.to_string().into()))
            .await
            .unwrap();
        let mut page = Page {
            ws,
            next_id: 1,
            last: None,
        };
        page.call(json!({ "type": "dash.get" })).await;
        page
    }

    async fn next(&mut self, deadline: tokio::time::Instant) -> Value {
        loop {
            let m = tokio::time::timeout_at(deadline, self.ws.next())
                .await
                .expect("a message in time")
                .unwrap()
                .unwrap();
            if let Message::Text(t) = m {
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["type"] == "cargo" {
                    self.last = Some(v.clone());
                }
                return v;
            }
        }
    }

    async fn call(&mut self, mut msg: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        msg["id"] = json!(id);
        self.ws
            .send(Message::Text(msg.to_string().into()))
            .await
            .unwrap();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            let m = self.next(deadline).await;
            if m["type"] == "result" && m["id"] == id {
                assert!(m.get("error").is_none(), "{msg} failed: {m}");
                return m["result"].clone();
            }
        }
    }

    /// The cargo push once `ok` holds for it.
    async fn cargo(&mut self, ok: impl Fn(&Value) -> bool) -> Value {
        if let Some(v) = self.last.clone().filter(|v| ok(v)) {
            return v;
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            let m = self.next(deadline).await;
            if m["type"] == "cargo" && ok(&m) {
                return m;
            }
        }
    }
}

fn items(v: &Value) -> &Vec<Value> {
    v["entries"][0]["items"].as_array().unwrap()
}

#[tokio::test]
async fn the_ling_contract_through_the_cargo_and_map_tabs_and_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (service, game) = start(dir.path(), vec![at_levski(); 20]).await;
    let mut page = Page::open(&service).await;

    // Telemetry: the ship, where the player is, and the tracked contract as entry A.
    let v = page
        .cargo(|v| {
            v["entries"].as_array().is_some_and(|e| e.len() == 1)
                && v["here"]["place"] == "nyx.levski"
        })
        .await;
    assert_eq!(v["enabled"], true);
    assert_eq!(v["firstRun"], true);
    assert_eq!(v["ship"]["className"], "DRAK_Golem_OX");
    assert_eq!(v["ship"]["auto"], true);
    assert_eq!(v["plan"]["grids"][0]["cells"]["d"], 8);
    let a = &v["entries"][0];
    assert_eq!(
        (a["letter"].as_str(), a["owner"].as_str()),
        (Some("A"), Some("you"))
    );
    assert_eq!(items(&v)[0]["destination"]["source"], "title");

    // The contract page, pasted: read, matched against the place list, then added. It joins A.
    let read = page
        .call(json!({ "type": "contract.parseText", "text": LING_PAGE }))
        .await;
    let found = read["read"]["page"]["items"].as_array().unwrap().clone();
    assert_eq!(found.len(), 4);
    let texts: Vec<Value> = found
        .iter()
        .flat_map(|i| [i["pickup"].clone(), i["destination"].clone()])
        .collect();
    let matched = page
        .call(json!({ "type": "cargo.match", "texts": texts }))
        .await;
    let place = |n: usize| matched["places"][n]["place"].as_str().unwrap().to_owned();
    assert_eq!(place(1), NBIS);
    let add: Vec<Value> = found.iter().enumerate().map(|(n, i)| json!({ "commodity": i["commodity"], "scu": i["total"], "pickup": place(2 * n), "destination": place(2 * n + 1) })).collect();
    let added = page.call(json!({ "type": "cargo.add", "title": LING_TITLE, "largest": 8, "source": "page", "items": add })).await;
    assert_eq!(added["merged"], true, "{added}");
    let v = page
        .cargo(|v| {
            v["entries"][0]["items"]
                .as_array()
                .is_some_and(|i| i.len() == 4)
        })
        .await;
    assert_eq!(
        v["entries"].as_array().unwrap().len(),
        1,
        "never a second entry"
    );
    assert_eq!(items(&v)[1]["pickup"]["place"], "stanton.port-tressler");
    assert_eq!(items(&v)[0]["destination"]["source"], "page");

    // The route from Levski: pick up here, the gateway, pick up at another location, the drop.
    let kinds: Vec<(String, bool, i64)> = v["route"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["kind"].as_str().unwrap().to_owned(),
                s["here"].as_bool().unwrap(),
                s["free"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("pickup".into(), true, 40),
            ("gateway".into(), false, 40),
            ("pickup".into(), false, 22),
            ("drop".into(), false, 64)
        ]
    );
    assert_eq!(
        v["entries"][0]["steps"],
        json!([1, 3, 4]),
        "the gateway is no step of a contract"
    );
    assert_eq!(v["route"]["steps"][0]["current"], true);

    // The boxes the game gave: 12 x 2 SCU, queued until Auto-place.
    let entry = v["entries"][0]["id"].as_str().unwrap().to_owned();
    for _ in 0..12 {
        let r = page
            .call(json!({ "type": "cargo.box.add", "entry": entry, "item": 0, "size": 2 }))
            .await;
        assert!(r["box"].is_number(), "{r}");
    }
    let v = page
        .cargo(|v| v["plan"]["queue"].as_array().is_some_and(|q| q.len() == 12))
        .await;
    assert_eq!(items(&v)[0]["check"]["kind"], "match");
    assert!(v["plan"]["boxes"].as_array().unwrap().is_empty());
    // − on a queued box takes it off the queue; + again.
    let r = page
        .call(json!({ "type": "cargo.box.minus", "entry": entry, "item": 0, "size": 2 }))
        .await;
    assert_eq!(r["queued"], true);
    page.call(json!({ "type": "cargo.box.add", "entry": entry, "item": 0, "size": 2 }))
        .await;
    let r = page.call(json!({ "type": "cargo.autoplace" })).await;
    assert_eq!(
        (r["placed"].as_u64(), r["unplaced"].as_u64()),
        (Some(12), Some(0))
    );
    let v = page
        .cargo(|v| v["plan"]["boxes"].as_array().is_some_and(|b| b.len() == 12))
        .await;
    assert_eq!(items(&v)[0]["aboard"], true);

    // By hand: a 1 SCU box of Souvenirs on top of a placed box. The box under it cannot go.
    let boxes = v["plan"]["boxes"].as_array().unwrap().clone();
    let covers = |b: &Value, x: u64, y: u64| {
        (b["cell"]["x"].as_u64().unwrap()
            ..b["cell"]["x"].as_u64().unwrap() + b["extent"]["x"].as_u64().unwrap())
            .contains(&x)
            && (b["cell"]["y"].as_u64().unwrap()
                ..b["cell"]["y"].as_u64().unwrap() + b["extent"]["y"].as_u64().unwrap())
                .contains(&y)
    };
    let under = boxes
        .iter()
        .find(|b| {
            b["cell"]["z"] == 0
                && b["extent"]["z"] == 1
                && !boxes.iter().any(|o| {
                    o["cell"]["z"] == 1
                        && covers(
                            o,
                            b["cell"]["x"].as_u64().unwrap(),
                            b["cell"]["y"].as_u64().unwrap(),
                        )
                })
        })
        .expect("a box with room on top")
        .clone();
    let r = page
        .call(json!({ "type": "cargo.box.add", "entry": entry, "item": 3, "size": 1 }))
        .await;
    let one = r["box"].clone();
    let at = json!({ "type": "cargo.box.place", "box": one, "grid": under["grid"], "x": under["cell"]["x"], "y": under["cell"]["y"], "extent": { "x": 1, "y": 1, "z": 1 } });
    let r = page.call(at).await;
    assert_eq!(r["cell"]["z"], 1, "{r}");
    let r = page
        .call(json!({ "type": "cargo.box.remove", "box": under["id"] }))
        .await;
    assert_eq!(r["onTop"], json!([one]), "refused: {r}");
    // A place that breaks the support rule is refused too.
    let r = page
        .call(json!({ "type": "cargo.box.add", "entry": entry, "item": 3, "size": 1 }))
        .await;
    let r = page.call(json!({ "type": "cargo.box.place", "box": r["box"], "grid": under["grid"], "x": 9, "y": 0, "extent": { "x": 1, "y": 1, "z": 1 } })).await;
    assert_eq!(r["refused"], "Outside the grid");

    // ROUTE: the order follows the stops. Event mode on.
    page.call(json!({ "type": "cargo.route" })).await;
    page.call(json!({ "type": "cargo.event", "on": true }))
        .await;
    let v = page
        .cargo(|v| v["routed"] == true && v["eventMode"] == true)
        .await;
    assert_eq!(
        v["entries"][0]["atFirstDrop"], false,
        "Levski is not the drop-off"
    );

    // Mark done: kept, its boxes off the grid, until cleared.
    page.call(json!({ "type": "cargo.done", "entry": entry }))
        .await;
    let v = page.cargo(|v| v["entries"][0]["state"] == "done").await;
    assert!(v["plan"]["boxes"].as_array().unwrap().is_empty());
    assert_eq!(v["entries"][0]["doneBy"], "player");
    page.call(json!({ "type": "cargo.setting", "firstRunSeen": true }))
        .await;
    page.cargo(|v| v["firstRun"] == false).await;
    assert!(
        game.trigger_calls().is_empty(),
        "the tabs never send a game action"
    );
    drop(page);
    service.close().await;

    // Kept across a restart: the done entry, its letter, the event mode and the first run seen.
    let saved = std::fs::read_to_string(dir.path().join("cargo.json")).unwrap();
    assert!(saved.contains("Ling Hauling") && !saved.contains("history"));
    let (service, game) = start(dir.path(), vec![json!({ "vehicle": { "state": { "name": "Golem OX", "class_name": "DRAK_Golem_OX" } } }); 5]).await;
    let mut page = Page::open(&service).await;
    let v = page
        .cargo(|v| v["entries"].as_array().is_some_and(|e| e.len() == 1))
        .await;
    assert_eq!(
        (
            v["entries"][0]["letter"].as_str(),
            v["entries"][0]["state"].as_str()
        ),
        (Some("A"), Some("done"))
    );
    assert_eq!(
        (v["eventMode"].as_bool(), v["firstRun"].as_bool()),
        (Some(true), Some(false))
    );
    // Clear: gone, with no history kept.
    page.call(json!({ "type": "cargo.clear", "entry": entry }))
        .await;
    page.cargo(|v| v["entries"].as_array().is_some_and(Vec::is_empty))
        .await;
    assert!(game.trigger_calls().is_empty());
    drop(page);
    service.close().await;
    assert!(
        !std::fs::read_to_string(dir.path().join("cargo.json"))
            .unwrap()
            .contains("Ling")
    );
}

#[tokio::test]
async fn the_cargo_tab_setting_hides_both_tabs_and_keeps_the_ledger() {
    let dir = tempfile::tempdir().unwrap();
    let (service, _game) = start(dir.path(), vec![at_levski(); 5]).await;
    let mut page = Page::open(&service).await;
    page.cargo(|v| v["entries"].as_array().is_some_and(|e| e.len() == 1))
        .await;
    page.call(json!({ "type": "cargo.setting", "tab": false }))
        .await;
    let v = page.cargo(|v| v["enabled"] == false).await;
    assert_eq!(
        v["entries"].as_array().unwrap().len(),
        1,
        "the ledger stays"
    );
    let settings: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join("app-settings.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(settings["cargo"]["tab"], false);
    // The crew picker says plainly that ship sharing needs a fleet session.
    let r = page
        .call(json!({ "type": "cargo.crew.open", "name": "Golem OX" }))
        .await;
    assert!(
        r["problems"][0].as_str().unwrap().contains("fleet session"),
        "{r}"
    );
    // The tabs' files are served; nothing else under /tabs.
    for (path, want) in [
        ("/tabs/cargo.js", 200),
        ("/tabs/map.js", 200),
        ("/tabs/cargo.css", 200),
        ("/tabs/cargo-logic.js", 200),
        ("/tabs/..%2Fdash.html", 404),
        ("/tabs/nope.js", 404),
    ] {
        let status = get_status(service.port(), path).await;
        assert_eq!(status, want, "{path}");
    }
    drop(page);
    service.close().await;
}

async fn get_status(port: u16, path: &str) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    tcp.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .await
    .unwrap();
    let mut response = String::new();
    tcp.read_to_string(&mut response).await.unwrap();
    response.split(' ').nth(1).unwrap().parse().unwrap()
}

/// A place the list lacks: "place not known" until the player picks its planet or moon, once;
/// the route then groups it with that body, and the pick is remembered on this PC.
#[tokio::test]
async fn an_unknown_place_takes_the_body_the_player_picks_and_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let (service, _game) = start(dir.path(), vec![at_levski(); 5]).await;
    let mut page = Page::open(&service).await;
    let m = page
        .call(json!({ "type": "cargo.match", "texts": ["Hidden Outpost Zeta"] }))
        .await;
    assert!(m["places"][0]["place"].is_null(), "place not known");
    let bodies = page.call(json!({ "type": "cargo.bodies" })).await;
    assert!(
        bodies["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["id"] == "stanton.daymar" && b["desc"] == "Daymar (Crusader, Stanton)")
    );
    // From the add form: pick Daymar, then add the contract with that place.
    let r = page.call(json!({ "type": "cargo.place.body", "text": "Hidden Outpost Zeta", "body": "stanton.daymar" })).await;
    let zeta = r["place"].as_str().unwrap().to_owned();
    assert_eq!(r["desc"], "Hidden Outpost Zeta on Daymar");
    let add = json!({ "type": "cargo.add", "title": "Zeta drop", "source": "hand", "items": [{ "commodity": "Copper", "scu": 4, "pickup": "nyx.levski", "destination": zeta }] });
    page.call(add).await;
    let v = page
        .cargo(|v| {
            v["entries"]
                .as_array()
                .is_some_and(|e| e.iter().any(|e| e["title"] == "Zeta drop"))
        })
        .await;
    let stop = v["route"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["kind"] == "drop" && s["place"] == zeta.as_str())
        .cloned()
        .expect("a drop at the place");
    assert_eq!(
        stop["group"]["id"], "stanton.crusader",
        "grouped with Daymar's planet"
    );
    // On a card: an item whose destination is not known takes a body the same way.
    let entry = v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["title"] == "Zeta drop")
        .unwrap()["id"]
        .clone();
    let r = page.call(json!({ "type": "cargo.place.body", "text": "Quiet Ridge", "body": "stanton.yela", "entry": entry, "item": 0, "field": "pickup" })).await;
    let ridge = r["place"].as_str().unwrap().to_owned();
    page.cargo(|v| {
        v["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["items"][0]["pickup"]["place"] == ridge.as_str())
    })
    .await;
    drop(page);
    service.close().await;
    let saved = std::fs::read_to_string(dir.path().join("cargo-places.json")).unwrap();
    assert!(saved.contains("Hidden Outpost Zeta") && saved.contains("stanton.daymar"));

    // Remembered: after a restart the same text matches the place on Daymar.
    let (service, _game) = start(dir.path(), vec![at_levski(); 5]).await;
    let mut page = Page::open(&service).await;
    let m = page
        .call(json!({ "type": "cargo.match", "texts": ["Hidden Outpost Zeta"] }))
        .await;
    assert_eq!(m["places"][0]["place"], zeta.as_str());
    drop(page);
    service.close().await;
}

const ROOKIE: &str = "Rookie | <EM3>DIRECT</EM3> Small Haul | microTech Logistics Depot S4LD01 > Port Tressler <EM4>[BP]*</EM4>";

/// The log reader alone, with no page open: the accept and its two objectives are in the ledger
/// and on disk at once, with the title's pickup and both drops.
#[tokio::test]
async fn a_log_fed_contract_is_on_disk_with_no_page_open() {
    use sc_service::contracts::gamelog::LogEvent;
    let dir = tempfile::tempdir().unwrap();
    let (service, _game) = start(
        dir.path(),
        vec![json!({ "game": { "state": "GAME_STATE_IN_GAME" } }); 5],
    )
    .await;
    let c = service.contracts();
    c.apply(
        LogEvent::Accepted {
            mission_id: "m-0001".into(),
            title: ROOKIE.into(),
        },
        1,
    );
    for (n, what) in ["Waste", "Scrap"].iter().enumerate() {
        c.apply(
            LogEvent::Objective {
                mission_id: "m-0001".into(),
                objective_id: format!("dropoff_00aa_{n}"),
                text: format!("Deliver 0/7 SCU of {what} to Port Tressler"),
            },
            2,
        );
    }
    let file = dir.path().join("cargo.json");
    let mut saved = String::new();
    for _ in 0..100 {
        saved = std::fs::read_to_string(&file).unwrap_or_default();
        if saved.contains("Scrap") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let v: Value = serde_json::from_str(&saved).expect("cargo.json written");
    let items = &v["ledger"]["entries"][0]["items"];
    assert_eq!(items.as_array().unwrap().len(), 2);
    for (n, what) in ["Waste", "Scrap"].iter().enumerate() {
        assert_eq!(items[n]["commodity"], *what);
        assert_eq!(items[n]["scu_total"], 7);
        assert_eq!(
            items[n]["pickup"]["place"],
            "stanton.microtech.microtech-logistics-depot-s4ld01"
        );
        assert_eq!(items[n]["destination"]["place"], "stanton.port-tressler");
    }
    service.close().await;
}

fn seated(on: bool) -> Value {
    if on {
        json!({ "vehicle": { "state": { "name": "Golem OX", "class_name": "DRAK_Golem_OX" } } })
    } else {
        json!({ "actor": { "state": { "location": { "hierarchy": [{ "id": "RR_MIC_LEO", "display_name": "Port Tressler" }] } } } })
    }
}

/// Out of the seat at the freight elevator: the last seated ship stays, kept across a restart,
/// and boxes record with no ship known at all.
#[tokio::test]
async fn the_last_seated_ship_stays_and_boxes_never_need_a_ship() {
    let dir = tempfile::tempdir().unwrap();
    // No ship known yet: a contract's boxes still record and wait to be placed.
    let (service, _game) = start(dir.path(), vec![seated(false); 5]).await;
    let mut page = Page::open(&service).await;
    let add = json!({ "type": "cargo.add", "title": "Copper run", "source": "hand", "items": [{ "commodity": "Copper", "scu": 4, "pickup": "stanton.port-tressler", "destination": "nyx.levski" }] });
    let entry = page.call(add).await["entry"].clone();
    let r = page
        .call(json!({ "type": "cargo.box.add", "entry": entry, "item": 0, "size": 4 }))
        .await;
    assert!(r["box"].is_number(), "{r}");
    let v = page
        .cargo(|v| v["plan"]["queue"].as_array().is_some_and(|q| q.len() == 1))
        .await;
    assert!(v["ship"].is_null());
    drop(page);
    service.close().await;

    // Seated once: that ship is the last seated, and the waiting box moves onto it.
    let (service, _game) = start(dir.path(), vec![seated(true); 5]).await;
    let mut page = Page::open(&service).await;
    let v = page
        .cargo(|v| v["ship"]["className"] == "DRAK_Golem_OX")
        .await;
    assert_eq!(v["ship"]["from"], "seated");
    let v = page
        .cargo(|v| {
            v["plan"]["queue"].as_array().is_some_and(|q| q.len() == 1)
                && v["plan"]["ship_class"] == "DRAK_Golem_OX"
        })
        .await;
    assert!(v["plan"]["grids"].as_array().is_some_and(|g| !g.is_empty()));
    drop(page);
    service.close().await;

    // Out of the seat after a restart: still the Golem, shown as last seated, and changeable.
    let (service, _game) = start(dir.path(), vec![seated(false); 5]).await;
    let mut page = Page::open(&service).await;
    let v = page
        .cargo(|v| v["ship"]["className"] == "DRAK_Golem_OX")
        .await;
    assert_eq!(
        (v["ship"]["from"].as_str(), v["ship"]["lastSeated"].as_str()),
        (Some("lastSeated"), Some("DRAK_Golem_OX"))
    );
    page.call(json!({ "type": "cargo.ship", "className": "DRAK_Cutlass_Black" }))
        .await;
    let v = page
        .cargo(|v| v["ship"]["className"] == "DRAK_Cutlass_Black")
        .await;
    assert_eq!(v["ship"]["from"], "picked");
    drop(page);
    service.close().await;
}

fn rookie_frame(objective: &str, done: u32) -> Value {
    json!({ "actor": { "state": { "tracked_contract": { "revision": 1 + done, "details": {
        "contract_id": "0000aa11", "title": ROOKIE, "current_objective": { "text": objective },
        "objectives_completed": done, "objectives_total": 2,
    } } } } })
}

/// A direct connection gives only the current objective: the contract shows 1 of 2 known; the
/// player adds Scrap on the same card; when Scrap becomes the current objective it joins it.
#[tokio::test]
async fn a_telemetry_only_contract_takes_the_players_item_and_the_next_objective_joins_it() {
    let dir = tempfile::tempdir().unwrap();
    let (service, _game) = start(
        dir.path(),
        vec![rookie_frame("Deliver 0/7 SCU of Waste to Port Tressler", 0); 5],
    )
    .await;
    let mut page = Page::open(&service).await;
    let v = page
        .cargo(|v| v["entries"].as_array().is_some_and(|e| e.len() == 1))
        .await;
    let e = &v["entries"][0];
    assert_eq!(
        (
            e["items"].as_array().unwrap().len(),
            e["objectivesTotal"].as_u64()
        ),
        (1, Some(2)),
        "1 of 2 known"
    );
    assert_eq!(e["plainTitle"], "Rookie | DIRECT Small Haul");
    assert_eq!(
        e["items"][0]["pickup"]["place"],
        "stanton.microtech.microtech-logistics-depot-s4ld01"
    );
    let entry = e["id"].clone();
    let r = page.call(json!({ "type": "cargo.item.add", "entry": entry, "commodity": "Scrap", "scu": 7, "pickup": "stanton.microtech.microtech-logistics-depot-s4ld01", "destination": "stanton.port-tressler" })).await;
    let scrap = r["item"].clone();
    page.cargo(|v| {
        v["entries"][0]["items"]
            .as_array()
            .is_some_and(|i| i.len() == 2)
    })
    .await;
    drop(page);
    service.close().await;

    let (service, _game) = start(
        dir.path(),
        vec![rookie_frame("Deliver 3/7 SCU of Scrap to Port Tressler", 1); 5],
    )
    .await;
    let mut page = Page::open(&service).await;
    let v = page
        .cargo(|v| {
            v["entries"][0]["items"]
                .as_array()
                .is_some_and(|i| i.iter().any(|i| i["done"] == 3))
        })
        .await;
    assert_eq!(
        v["entries"].as_array().unwrap().len(),
        1,
        "no second contract"
    );
    let items = v["entries"][0]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "no second Scrap");
    let s = items.iter().find(|i| i["id"] == scrap).unwrap();
    assert_eq!(
        (
            s["commodity"].as_str(),
            s["total"].as_u64(),
            s["done"].as_u64(),
            s["byPlayer"].as_bool()
        ),
        (Some("Scrap"), Some(7), Some(3), Some(true))
    );
    // The player corrects and removes their own item, never the game's.
    let r = page
        .call(json!({ "type": "cargo.item.edit", "entry": entry, "item": 0, "scu": 9 }))
        .await;
    assert!(!r["problems"].as_array().unwrap().is_empty());
    page.call(json!({ "type": "cargo.item.edit", "entry": entry, "item": scrap, "scu": 8 }))
        .await;
    page.cargo(|v| {
        v["entries"][0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["total"] == 8)
    })
    .await;
    page.call(json!({ "type": "cargo.item.remove", "entry": entry, "item": scrap }))
        .await;
    page.cargo(|v| {
        v["entries"][0]["items"]
            .as_array()
            .is_some_and(|i| i.len() == 1)
    })
    .await;
    let names = page.call(json!({ "type": "cargo.commodities" })).await;
    assert!(
        names["commodities"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "Scrap")
    );
    drop(page);
    service.close().await;
}

fn in_ship(class: &str) -> Value {
    json!({ "vehicle": { "state": { "name": "Ship", "class_name": class } } })
}

fn grid_labels(v: &Value) -> Vec<String> {
    v["plan"]["grids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["label"].as_str().unwrap().to_owned())
        .collect()
}

fn placed_on(v: &Value) -> Vec<(u64, String)> {
    v["plan"]["boxes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["id"].as_u64().unwrap(),
                b["grid"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// A hand pick holds while the player stays in the ship they were in; sitting in a different
/// ship clears it, and "Follow the game" clears it at once.
#[tokio::test]
async fn sitting_in_another_ship_clears_the_hand_pick() {
    let dir = tempfile::tempdir().unwrap();
    let (service, _game) = start(dir.path(), vec![in_ship("DRAK_Golem_OX"); 5]).await;
    let mut page = Page::open(&service).await;
    page.cargo(|v| v["ship"]["className"] == "DRAK_Golem_OX")
        .await;
    page.call(json!({ "type": "cargo.ship", "className": "DRAK_Cutlass_Black_BIS2950" }))
        .await;
    let v = page
        .cargo(|v| v["ship"]["className"] == "DRAK_Cutlass_Black")
        .await;
    assert_eq!(v["ship"]["from"], "picked");
    assert_eq!(
        v["ship"]["maxBox"], 16.0,
        "the edition takes the chart's limit"
    );
    page.call(json!({ "type": "cargo.ship", "className": null }))
        .await;
    let v = page
        .cargo(|v| v["ship"]["className"] == "DRAK_Golem_OX")
        .await;
    assert_eq!(v["ship"]["from"], "seated");
    page.call(json!({ "type": "cargo.ship", "className": "DRAK_Cutlass_Black" }))
        .await;
    page.cargo(|v| v["ship"]["from"] == "picked").await;
    drop(page);
    service.close().await;

    // Back in the same ship after a restart: the pick still holds.
    let (service, _game) = start(dir.path(), vec![in_ship("DRAK_Golem_OX"); 5]).await;
    let mut page = Page::open(&service).await;
    let v = page.cargo(|v| v["ship"].is_object()).await;
    assert_eq!(v["ship"]["className"], "DRAK_Cutlass_Black");
    drop(page);
    service.close().await;

    // In a Galaxy: the game wins again.
    let (service, _game) = start(dir.path(), vec![in_ship("RSI_Galaxy"); 5]).await;
    let mut page = Page::open(&service).await;
    let v = page.cargo(|v| v["ship"]["className"] == "RSI_Galaxy").await;
    assert_eq!(v["ship"]["from"], "seated");
    assert_eq!(v["ship"]["moduleFromGame"], false);
    drop(page);
    service.close().await;
}

/// A cargo.json from Hardpoint 0.2 (a copy of a 0.2 demo file with Galaxy and Cutlass plans added in
/// that build's format) loads: the picked module class becomes the Galaxy with its cargo module,
/// the other Galaxy plan's box joins the queue, and the Cutlass edition's plan keeps its box.
#[tokio::test]
async fn a_cargo_file_from_0_2_loads_into_one_plan_per_ship() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cargo-0.2.json"),
        dir.path().join("cargo.json"),
    )
    .unwrap();
    let (service, _game) = start(dir.path(), vec![seated(false); 5]).await;
    let mut page = Page::open(&service).await;
    let v = page.cargo(|v| v["ship"].is_object()).await;
    assert!(v["fileProblem"].is_null(), "{}", v["fileProblem"]);
    assert_eq!(
        (v["ship"]["className"].as_str(), v["ship"]["from"].as_str()),
        (Some("RSI_Galaxy"), Some("picked"))
    );
    assert_eq!(v["ship"]["slots"][0]["selected"], "cargo");
    assert_eq!(v["ship"]["scu"], 720);
    assert_eq!(
        grid_labels(&v),
        ["Hangar 1", "Hangar 2", "Main elevator", "Port", "Starboard"]
    );
    assert_eq!(
        placed_on(&v),
        [(1, "grid-1".to_owned()), (2, "grid-4".to_owned())]
    );
    assert_eq!(v["plan"]["queue"].as_array().unwrap().len(), 2);
    assert!(
        v["plan"]["note"]
            .as_str()
            .unwrap()
            .starts_with("1 box from this ship's other plan")
    );
    assert_eq!(v["ship"]["gridPrefs"]["order"], "data");

    // The medical module: the hangar box stays, the side's box goes back to the queue.
    let r = page
        .call(json!({ "type": "cargo.module", "slot": "module", "option": "medical" }))
        .await;
    assert_eq!(r["back"], 1, "{r}");
    let v = page
        .cargo(|v| v["ship"]["slots"][0]["selected"] == "medical")
        .await;
    assert_eq!(placed_on(&v), [(1, "grid-1".to_owned())]);
    assert_eq!(v["plan"]["queue"].as_array().unwrap().len(), 3);
    assert!(
        v["plan"]["note"]
            .as_str()
            .unwrap()
            .contains("back in the queue")
    );
    let r = page
        .call(json!({ "type": "cargo.module", "slot": "module", "option": "refinery" }))
        .await;
    assert_eq!(r["problems"][0], "That module is not in the game yet");

    // The Cutlass Black edition's old plan is the Cutlass Black's, its box on the main hold.
    page.call(json!({ "type": "cargo.ship", "className": "DRAK_Cutlass_Black" }))
        .await;
    let v = page
        .cargo(|v| v["ship"]["className"] == "DRAK_Cutlass_Black")
        .await;
    assert_eq!(placed_on(&v), [(1, "main".to_owned())]);
    assert_eq!(v["ship"]["maxBox"], 16.0);

    // Back to the game: the last seated Golem with its twelve boxes.
    page.call(json!({ "type": "cargo.ship", "className": null }))
        .await;
    let v = page
        .cargo(|v| v["ship"]["className"] == "DRAK_Golem_OX")
        .await;
    assert_eq!(v["plan"]["boxes"].as_array().unwrap().len(), 12);
    drop(page);
    service.close().await;

    // The module is remembered per ship across a restart.
    let (service, _game) = start(dir.path(), vec![in_ship("RSI_Galaxy"); 5]).await;
    let mut page = Page::open(&service).await;
    let v = page.cargo(|v| v["ship"]["className"] == "RSI_Galaxy").await;
    assert_eq!(v["ship"]["slots"][0]["selected"], "medical");
    drop(page);
    service.close().await;
}

/// Per ship and module: grids off for auto-place, the player's unload order and the side names
/// swapped; auto-place says what it did with the gaps.
#[tokio::test]
async fn grid_settings_are_kept_per_ship_and_module() {
    let dir = tempfile::tempdir().unwrap();
    let (service, _game) = start(dir.path(), vec![in_ship("RSI_Galaxy"); 5]).await;
    let mut page = Page::open(&service).await;
    page.cargo(|v| v["ship"]["className"] == "RSI_Galaxy").await;
    assert_eq!(
        page.call(json!({ "type": "cargo.grid.swap" })).await["problems"][0],
        "This ship has no grids to swap"
    );
    page.call(json!({ "type": "cargo.module", "slot": "module", "option": "cargo" }))
        .await;
    page.call(json!({ "type": "cargo.grid.swap" })).await;
    page.call(json!({ "type": "cargo.grid.auto", "grid": "grid-3", "on": false }))
        .await;
    let v = page
        .cargo(|v| {
            v["ship"]["gridPrefs"]["swap"] == true && v["ship"]["gridPrefs"]["off"][0] == "grid-3"
        })
        .await;
    assert_eq!(grid_labels(&v)[3..], ["Starboard", "Port"]);
    assert_eq!(v["ship"]["gridPrefs"]["off"], json!(["grid-3"]));
    page.call(json!({ "type": "cargo.grid.unload", "ranks": { "grid-1": 2, "grid-2": 2, "grid-3": 1, "grid-4": 1, "grid-5": 1 } }))
        .await;
    let v = page
        .cargo(|v| v["ship"]["gridPrefs"]["order"] == "yours")
        .await;
    assert_eq!(v["ship"]["gridPrefs"]["ranks"]["grid-1"], 2);

    // Another module has its own settings.
    page.call(json!({ "type": "cargo.module", "slot": "module", "option": "none" }))
        .await;
    let v = page
        .cargo(|v| v["ship"]["slots"][0]["selected"] == "none")
        .await;
    assert_eq!(v["ship"]["gridPrefs"]["order"], "none");
    assert_eq!(v["ship"]["gridPrefs"]["off"], json!([]));

    let add = |title: &str, dest: &str| json!({ "type": "cargo.add", "title": title, "source": "hand", "items": [{ "commodity": "Copper", "scu": 2, "pickup": "stanton.port-tressler", "destination": dest }] });
    for (title, dest) in [("Copper one", "nyx.levski"), ("Copper two", NBIS)] {
        let entry = page.call(add(title, dest)).await["entry"].clone();
        page.call(json!({ "type": "cargo.box.add", "entry": entry, "item": 0, "size": 2 }))
            .await;
    }
    let r = page.call(json!({ "type": "cargo.autoplace" })).await;
    assert_eq!(
        (r["placed"].as_u64(), r["gaps"].as_u64()),
        (Some(2), Some(1)),
        "{r}"
    );
    assert_eq!(r["gapsDropped"], 0);
    drop(page);
    service.close().await;
}

/// A cargo.json from Hardpoint 0.2 has no share state or loaded marks: it loads with nothing shared,
/// every step not loaded and the location tick on, and a loaded tap is kept across a restart.
#[tokio::test]
async fn a_cargo_file_from_0_2_loads_with_nothing_shared() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cargo-0.2.json"),
        dir.path().join("cargo.json"),
    )
    .unwrap();
    let (service, _game) = start(dir.path(), vec![seated(false); 5]).await;
    let mut page = Page::open(&service).await;
    let v = page.cargo(|v| v["ship"].is_object()).await;
    assert!(v["fileProblem"].is_null(), "{}", v["fileProblem"]);
    assert_eq!(v["board"]["location"], true);
    assert_eq!(v["board"]["count"], 0);
    let entries = v["entries"].as_array().unwrap();
    assert!(!entries.is_empty());
    for e in entries {
        assert_eq!(e["board"]["state"], "off");
        for i in e["items"].as_array().unwrap() {
            assert_eq!(i["loaded"], false, "{i}");
        }
    }
    let (entry, item) = (
        entries[0]["id"].clone(),
        entries[0]["items"][0]["id"].clone(),
    );
    let r = page
        .call(json!({ "type": "cargo.loaded", "entry": entry, "item": item }))
        .await;
    assert_eq!(r["loaded"], true, "{r}");
    drop(page);
    service.close().await;
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("cargo.json")).unwrap())
            .unwrap();
    assert_eq!(saved["ledger"]["entries"][0]["items"][0]["loaded"], true);
    assert_eq!(saved["board"]["location"], true);
}

/// Three hand contracts, `counts[i]` 16 SCU boxes for route stop `i` (NB, Port Tressler, Levski),
/// on a Galaxy with its cargo module; returns the grids each stop's boxes went on.
async fn galaxy_load(counts: [u32; 3]) -> Vec<Vec<String>> {
    let dir = tempfile::tempdir().unwrap();
    let (service, _game) = start(dir.path(), vec![in_ship("RSI_Galaxy"); 5]).await;
    let mut page = Page::open(&service).await;
    page.cargo(|v| v["ship"]["className"] == "RSI_Galaxy").await;
    page.call(json!({ "type": "cargo.module", "slot": "module", "option": "cargo" }))
        .await;
    let mut entries = Vec::new();
    for (n, dest) in counts
        .iter()
        .zip([NBIS, "stanton.port-tressler", "nyx.levski"])
    {
        let pickup = if dest == "stanton.port-tressler" {
            NBIS
        } else {
            "stanton.port-tressler"
        };
        let add = json!({ "type": "cargo.add", "title": format!("To {dest}"), "source": "hand", "items": [{ "commodity": "Copper", "scu": n * 16, "pickup": pickup, "destination": dest }] });
        let entry = page.call(add).await["entry"].clone();
        for _ in 0..*n {
            page.call(json!({ "type": "cargo.box.add", "entry": entry, "item": 0, "size": 16 }))
                .await;
        }
        entries.push(entry);
    }
    let r = page.call(json!({ "type": "cargo.autoplace" })).await;
    assert_eq!(r["unplaced"], 0, "{r}");
    let v = page
        .cargo(|v| v["plan"]["boxes"].as_array().is_some_and(|b| !b.is_empty()))
        .await;
    let stops: Vec<&str> = v["route"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "drop")
        .map(|s| s["place"].as_str().unwrap())
        .collect();
    assert_eq!(stops, [NBIS, "stanton.port-tressler", "nyx.levski"]);
    let out = entries
        .iter()
        .map(|e| {
            v["plan"]["boxes"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|b| b["item"]["entry"] == *e)
                .map(|b| b["grid"].as_str().unwrap().to_owned())
                .collect()
        })
        .collect();
    drop(page);
    service.close().await;
    out
}

const FIRST_OFF: [&str; 3] = ["grid-1", "grid-2", "grid-3"];
const SIDES: [&str; 2] = ["grid-4", "grid-5"];

fn all_on(on: &[String], grids: &[&str]) -> bool {
    !on.is_empty() && on.iter().all(|g| grids.contains(&g.as_str()))
}

/// The Galaxy's unload order meets the route: earlier stops on the elevator and hangars (off
/// first) while they fit, the last stop on the sides (off last).
#[tokio::test]
async fn galaxy_light_load_through_the_service() {
    let on = galaxy_load([2, 1, 1]).await;
    assert!(all_on(&on[0], &FIRST_OFF), "{on:?}");
    assert!(all_on(&on[1], &FIRST_OFF), "{on:?}");
    assert!(all_on(&on[2], &SIDES), "{on:?}");
}

#[tokio::test]
async fn galaxy_middle_load_through_the_service() {
    let on = galaxy_load([10, 6, 2]).await;
    assert!(all_on(&on[0], &FIRST_OFF), "{on:?}");
    assert!(all_on(&on[1], &SIDES), "{on:?}");
    assert!(all_on(&on[2], &SIDES), "{on:?}");
}

#[tokio::test]
async fn galaxy_full_load_through_the_service() {
    let on = galaxy_load([15, 20, 10]).await;
    assert!(
        FIRST_OFF.iter().all(|g| on[0].iter().any(|o| o == g)),
        "{on:?}"
    );
    assert!(on[0].iter().any(|g| SIDES.contains(&g.as_str())), "{on:?}");
    assert!(all_on(&on[1], &SIDES), "{on:?}");
    assert!(all_on(&on[2], &SIDES), "{on:?}");
}
