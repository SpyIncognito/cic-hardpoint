//! The service end to end on a replayed game: the bus, the pages and a portal or dashboard page.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use sc_core::engine::EngineOptions;
use sc_game::{GameAction, GameApi, RecordedFrame, ReplayGame, ReplayOptions};
use sc_service::{Service, ServiceOptions, busfile};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct Rig {
    service: Service,
    game: Arc<ReplayGame>,
    dir: tempfile::TempDir,
}

impl Rig {
    async fn start() -> Self {
        Self::start_full(None).await
    }

    /// `frames`: what the replayed game sends, one every 20 ms, in a loop.
    async fn start_full(frames: Option<Vec<Value>>) -> Self {
        Self::start_with(frames, &[]).await
    }

    /// [`Rig::start_full`], with `more` in the game's action list.
    async fn start_with(frames: Option<Vec<Value>>, more: &[&str]) -> Self {
        let frame = json!({ "vehicle": { "state": {
            "name": "Test ship",
            "lights_enabled": true,
            "master_mode": { "mode": "VEHICLE_MASTER_MODE_NAVIGATION" },
            "flight": { "state": { "gear": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED" }, "instruments": { "speed": 42, "quantum_fuel": 0.64 } },
            "shields": { "level": 0.9, "faces": [0.9, 0.5, 0.2, 1] },
            "annunciators": { "qdrv": "ANNUNCIATOR_STATE_MINOR_ON", "cool": "ANNUNCIATOR_STATE_MAJOR_FLASHING" },
        } } });
        let list = frames.unwrap_or_else(|| vec![frame; 50]);
        let frames = list
            .into_iter()
            .zip(0..)
            .map(|(frame, i)| RecordedFrame {
                t: f64::from(i) * 20.0,
                frame,
            })
            .collect();
        let actions = [
            "v_lights",
            "v_lights_off",
            "v_power_set_off",
            "v_master_mode_set_scm",
            // Not in the reviewed list, as an action a later game adds would be.
            "v_new_in_a_later_game",
        ]
        .iter()
        .chain(more)
        .map(|&name| GameAction {
            name: name.into(),
            category: "test".into(),
            holdable: false,
        })
        .collect();
        let options = ReplayOptions {
            loop_playback: true,
            actions,
            ..ReplayOptions::default()
        };
        let game = Arc::new(ReplayGame::new(frames, options).unwrap());
        let dir = tempfile::tempdir().unwrap();
        let service = Service::start(ServiceOptions {
            port: 0,
            settings_dir: Some(dir.path().to_owned()),
            shipped_dir: None,
            bus_file: dir.path().join("bus.json"),
            game: Some(Arc::clone(&game) as Arc<dyn GameApi>),
            engine: EngineOptions::default(),
            game_address: None,
            fleet_connector: None,
            relay: sc_service::relay::RelayOptions::default(),
        })
        .await
        .unwrap();
        Self { service, game, dir }
    }

    fn triggers(&self) -> Vec<String> {
        self.game
            .trigger_calls()
            .into_iter()
            .map(|c| c.name)
            .collect()
    }

    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.service.port())
    }

    async fn get(&self, path: &str) -> (u16, String, String) {
        let mut tcp = TcpStream::connect(("127.0.0.1", self.service.port()))
            .await
            .unwrap();
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        tcp.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        tcp.read_to_string(&mut response).await.unwrap();
        let (head, body) = response.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head.to_ascii_lowercase(), body.to_owned())
    }

    async fn page(&self, origin: &str) -> Result<Socket, WsError> {
        let mut request = format!("ws://127.0.0.1:{}/portal", self.service.port())
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("origin", origin.parse().unwrap());
        tokio_tungstenite::connect_async(request)
            .await
            .map(|(ws, _)| ws)
    }

    async fn portal(&self, client: &str) -> Page {
        let mut ws = self.page(&self.origin()).await.unwrap();
        send(
            &mut ws,
            &json!({ "type": "hello", "token": self.service.token().as_str(), "client": client }),
        )
        .await;
        Page { ws, seen: vec![] }
    }

    async fn bus(&self) -> Socket {
        let url = format!("ws://127.0.0.1:{}", self.service.bus_port());
        tokio_tungstenite::connect_async(url).await.unwrap().0
    }

    fn bus_token(&self) -> String {
        busfile::read(&self.dir.path().join("bus.json"))
            .unwrap()
            .unwrap()
            .token
    }
}

async fn send(ws: &mut Socket, msg: &Value) {
    ws.send(Message::Text(msg.to_string().into()))
        .await
        .unwrap();
}

/// The next JSON message, or `None` when the socket closed (or nothing came within 3 s).
async fn next(ws: &mut Socket) -> Option<Value> {
    loop {
        match tokio::time::timeout(Duration::from_secs(3), ws.next())
            .await
            .ok()??
        {
            Ok(Message::Text(t)) => return Some(serde_json::from_str(&t).unwrap()),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

const UNTIL_DEADLINE: Duration = Duration::from_secs(20);

/// The next JSON message, or `None` when the socket closed or the deadline passed.
async fn next_by(ws: &mut Socket, deadline: tokio::time::Instant) -> Option<Value> {
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await.ok()?? {
            Ok(Message::Text(t)) => return Some(serde_json::from_str(&t).unwrap()),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

struct Page {
    ws: Socket,
    seen: Vec<Value>,
}

impl Page {
    async fn until(&mut self, mut found: impl FnMut(&Value) -> bool) -> Value {
        if let Some(m) = self.seen.iter().find(|m| found(m)) {
            return m.clone();
        }
        // One deadline for the whole wait, not per message: a scenario may stay quiet for seconds
        // on a slow runner before the awaited push comes.
        let deadline = tokio::time::Instant::now() + UNTIL_DEADLINE;
        loop {
            let m = next_by(&mut self.ws, deadline).await.unwrap_or_else(|| {
                panic!(
                    "the message did not come; seen {:?}",
                    self.seen
                        .iter()
                        .map(|m| m["type"].to_string() + " " + &m["id"].to_string())
                        .collect::<Vec<_>>()
                )
            });
            self.seen.push(m.clone());
            if found(&m) {
                return m;
            }
        }
    }

    async fn call(&mut self, id: u32, msg: Value) -> Value {
        let mut msg = msg;
        msg["id"] = json!(id);
        send(&mut self.ws, &msg).await;
        self.until(|m| m["type"] == "result" && m["id"] == id).await["result"].clone()
    }

    async fn drain(&mut self, for_ms: u64) {
        let until = tokio::time::Instant::now() + Duration::from_millis(for_ms);
        while let Ok(Some(Ok(Message::Text(t)))) =
            tokio::time::timeout_at(until, self.ws.next()).await
        {
            self.seen.push(serde_json::from_str(&t).unwrap());
        }
    }
}

#[tokio::test]
async fn the_bus_greets_refuses_and_runs_calls() {
    let rig = Rig::start().await;
    let file = busfile::read(&rig.dir.path().join("bus.json"))
        .unwrap()
        .unwrap();
    assert_eq!(
        (file.port, file.pid, file.version),
        (rig.service.bus_port(), std::process::id(), 1)
    );

    let mut wrong = rig.bus().await;
    send(
        &mut wrong,
        &json!({ "type": "hello", "token": "0".repeat(64), "version": 1, "client": "t" }),
    )
    .await;
    assert_eq!(
        next(&mut wrong).await,
        Some(json!({ "type": "refused", "reason": "wrong token" }))
    );
    assert_eq!(next(&mut wrong).await, None);

    let mut early = rig.bus().await;
    send(
        &mut early,
        &json!({ "type": "call", "id": 1, "call": { "op": "abort" } }),
    )
    .await;
    assert_eq!(
        next(&mut early).await,
        Some(json!({ "type": "refused", "reason": "expected hello" }))
    );

    let mut ws = rig.bus().await;
    send(
        &mut ws,
        &json!({ "type": "hello", "token": rig.bus_token(), "version": 1, "client": "t" }),
    )
    .await;
    let welcome = next(&mut ws).await.unwrap();
    assert_eq!(welcome["type"], "welcome");
    assert!(welcome["sections"].is_array() && welcome["running"].is_null());

    let calls = [
        json!({ "op": "press", "action": "spaceship_radar.v_invoke_ping" }),
        json!({ "op": "press", "action": "v_self_destruct" }),
        json!({ "op": "set", "toggle": "lights", "to": "maybe" }),
        json!({ "op": "explode" }),
        json!({ "op": "abort" }),
        json!({ "op": "sequences.save", "sequence": { "id": "BAD", "name": "", "steps": [] } }),
        json!({ "op": "sequences.list" }),
    ];
    for (id, call) in calls.iter().enumerate() {
        send(&mut ws, &json!({ "type": "call", "id": id, "call": call })).await;
    }
    let mut results = std::collections::BTreeMap::new();
    while results.len() < calls.len() {
        let m = next(&mut ws).await.unwrap();
        if m["type"] == "result" {
            results.insert(m["id"].as_u64().unwrap(), m);
        }
    }
    assert_eq!(
        results[&0]["result"],
        json!({ "ok": true, "status": "done" })
    );
    // A bus client times its own hold and says confirmed; a plain press of an action set to
    // hold is refused.
    assert_eq!(results[&1]["result"]["status"], "needs-confirm");
    assert_eq!(results[&2]["error"], "to must be on or off");
    assert_eq!(results[&3]["error"], "unknown op \"explode\"");
    assert_eq!(results[&4]["result"], false);
    assert_eq!(
        results[&5]["result"],
        json!([
            "The id must be 1 to 40 lower-case letters, digits, - or _",
            "The name must be 1 to 40 characters",
            "A sequence needs at least one step"
        ])
    );
    assert!(
        results[&6]["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == "landing_prep")
    );
    assert_eq!(rig.triggers(), ["v_invoke_ping"]);

    // Pushes follow the welcome.
    let mut state = false;
    for _ in 0..20 {
        state |= next(&mut ws).await.unwrap()["type"] == "state";
    }
    assert!(state);

    let mut big = rig.bus().await;
    send(
        &mut big,
        &json!({ "type": "hello", "token": rig.bus_token(), "version": 1, "client": "t" }),
    )
    .await;
    next(&mut big).await.unwrap();
    big.send(Message::Text(
        "x".repeat(sc_service::bus::MAX_MESSAGE_BYTES + 1).into(),
    ))
    .await
    .unwrap();
    let code = loop {
        match big.next().await {
            Some(Ok(Message::Close(frame))) => break frame.map(|f| f.code),
            Some(Ok(_)) => {}
            other => panic!("expected a close, got {other:?}"),
        }
    };
    assert_eq!(code, Some(CloseCode::Size));

    let bus_file = rig.dir.path().join("bus.json");
    rig.service.close().await;
    assert!(!bus_file.exists());
}

#[tokio::test]
async fn the_bus_says_which_presses_need_a_hold() {
    let rig = Rig::start().await;
    let mut ws = rig.bus().await;
    send(
        &mut ws,
        &json!({ "type": "hello", "token": rig.bus_token(), "version": 1, "client": "t" }),
    )
    .await;
    let welcome = next(&mut ws).await.unwrap();
    assert_eq!(welcome["type"], "welcome");
    assert_eq!(
        welcome["confirmGroup"],
        json!(sc_core::catalog::current().hold_actions())
    );
    assert_eq!(
        welcome["reviewedActions"],
        json!(sc_core::catalog::current().reviewed_actions())
    );
    let reviewed = welcome["reviewedActions"].as_array().unwrap();
    assert!(reviewed.contains(&json!("v_lights")));
    assert!(!reviewed.contains(&json!("v_new_in_a_later_game")));

    send(
        &mut ws,
        &json!({ "type": "call", "id": 1, "call": { "op": "actions" } }),
    )
    .await;
    let result = loop {
        let m = next(&mut ws).await.unwrap();
        if m["type"] == "result" {
            break m["result"].clone();
        }
    };
    let holds: Vec<(&str, bool)> = result
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["name"].as_str().unwrap(),
                a["needsHold"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        holds,
        [
            ("v_lights", false),
            ("v_lights_off", false),
            ("v_power_set_off", true),
            ("v_master_mode_set_scm", false),
            // Decision J: no hold unless the action's option says so.
            ("v_new_in_a_later_game", false),
        ]
    );
    assert_eq!(
        result[0],
        json!({ "name": "v_lights", "category": "test", "holdable": false, "needsHold": false })
    );
    rig.service.close().await;
}

#[tokio::test]
async fn serves_the_pages_and_only_the_vendor_folder() {
    let rig = Rig::start().await;
    for path in ["/", "/portal", "/dash", "/dash?tab=main"] {
        let (status, head, body) = rig.get(path).await;
        assert_eq!(status, 200, "{path}");
        assert!(
            body.contains(rig.service.token().as_str()) && !body.contains("__TOKEN__"),
            "{path}"
        );
        for header in [
            "cache-control: no-store",
            "x-frame-options: deny",
            "x-content-type-options: nosniff",
        ] {
            assert!(head.contains(header), "{path} {header}");
        }
        let policy = head
            .lines()
            .find_map(|l| l.strip_prefix("content-security-policy: "))
            .unwrap_or_else(|| panic!("{path}: no policy"));
        let nonce = policy
            .split("'nonce-")
            .nth(1)
            .and_then(|n| n.split('\'').next())
            .unwrap();
        assert_eq!(nonce.len(), 64, "{policy}");
        assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
        assert!(policy.contains("img-src 'self' data: blob:;"), "{policy}");
        assert!(!body.contains("__NONCE__"), "{path}");
        let scripts = body.matches("<script").count();
        assert!(scripts > 0);
        assert_eq!(
            body.matches(&format!("<script nonce=\"{nonce}\"")).count(),
            scripts,
            "{path}"
        );
        // The same nonce for the whole launch, and never the token.
        assert_ne!(nonce, rig.service.token().as_str());
        assert!(rig.get(path).await.1.contains(nonce));
    }
    assert!(rig.get("/portal").await.2.contains("Hardpoint Portal"));
    let (status, head, _) = rig.get("/vendor/gridstack/gridstack-all.js").await;
    assert_eq!(status, 200);
    assert!(head.contains("content-type: text/javascript"));
    for bad in [
        "/vendor/../dash.html",
        "/vendor/%2e%2e/dash.html",
        "/vendor/..%2fportal.html",
        "/vendor/gridstack",
        "/vendor/%00",
        "/mfd",
        "/nope",
    ] {
        assert_eq!(rig.get(bad).await.0, 404, "{bad}");
    }
}

#[tokio::test]
async fn a_portal_page_needs_the_origin_and_the_token() {
    let rig = Rig::start().await;
    assert!(rig.page("http://evil.example").await.is_err());
    let mut ws = rig.page(&rig.origin()).await.unwrap();
    send(
        &mut ws,
        &json!({ "type": "hello", "token": "x".repeat(64) }),
    )
    .await;
    assert_eq!(next(&mut ws).await, None);
}

#[tokio::test]
async fn a_portal_page_gets_status_and_catalog_and_runs_actions() {
    let rig = Rig::start().await;
    let mut p = rig.portal("portal").await;
    let status = p
        .until(|m| m["type"] == "status" && m["status"]["inShip"] == true)
        .await["status"]
        .clone();
    assert_eq!(status["ship"], "Test ship");
    let faces: Vec<&Value> = status["shields"]["faces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| &f["text"])
        .collect();
    assert_eq!(faces, ["90%", "50%", "20%", "100%"]);
    assert!(status["fuel"].as_array().unwrap().contains(
        &json!({ "label": "Quantum fuel", "text": "64%", "tone": "ok", "fraction": 0.64 })
    ));
    let catalog = p.until(|m| m["type"] == "catalog").await;
    assert_eq!(catalog["fromGame"], true);
    let off = catalog["gameActions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "v_power_set_off")
        .unwrap();
    assert_eq!(off["confirm"], true);
    // Each action carries its default label: the shipped file's where the game has no name for it.
    assert_eq!(off["label"], "Power: all off");

    assert_eq!(
        p.call(1, json!({ "type": "press", "action": "v_power_set_off" }))
            .await["status"],
        "needs-confirm",
        "hold is the action's: a plain press of an action set to hold is refused"
    );
    let result = p.until(|m| m["type"] == "result" && m["id"] == 1).await;
    assert_eq!(result["actor"], "portal");

    p.call(
        2,
        json!({ "type": "hold.start", "action": "v_power_set_off" }),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(1600)).await;
    assert_eq!(
        p.call(
            3,
            json!({ "type": "press", "action": "v_power_set_off", "confirmed": true })
        )
        .await,
        json!({ "ok": true, "status": "done" })
    );
    assert_eq!(rig.triggers(), ["v_power_set_off"]);

    tokio::time::sleep(Duration::from_millis(1000)).await;
    for id in 10..18 {
        send(
            &mut p.ws,
            &json!({ "id": id, "type": "press", "action": "v_lights" }),
        )
        .await;
    }
    p.until(|m| m["type"] == "result" && m["id"] == 17).await;
    p.drain(1500).await;
    // The cap counts every press that arrives, the refused plain press of power off among them.
    assert_eq!(rig.triggers().len(), 6);
    assert!(
        p.seen
            .iter()
            .any(|m| m["type"] == "notice" && m["text"].as_str().unwrap().contains("Too many"))
    );
}

#[tokio::test]
async fn a_dashboard_page_edits_imports_and_exports() {
    let rig = Rig::start().await;
    let mut p = rig.portal("dash").await;
    let mut other = rig.portal("dash").await;
    other.call(1, json!({ "type": "dash.get" })).await;
    p.drain(300).await;
    assert!(!p.seen.iter().any(|m| m["type"] == "values"));
    assert_eq!(
        p.call(1, json!({ "type": "dash.get" })).await["tabs"][0]["id"],
        "main"
    );
    let dashboard = p.until(|m| m["type"] == "dashboard").await;
    assert_eq!(dashboard["limits"]["columns"], 24);
    let values = p
        .until(|m| m["type"] == "values" && m["inShip"] == true)
        .await;
    assert_eq!(values["values"]["ship.speed"]["text"], "42.0 m/s");
    assert_eq!(values["values"]["caution.cool"]["lamp"], "major-flash");
    assert_eq!(values["toggles"]["gear"]["lamp"], "on");

    let widget = |action: &str| json!({ "id": "x", "kind": "action", "x": 0, "y": 0, "w": 2, "h": 2, "bind": { "kind": "action", "id": action }, "look": "square" });
    let bad = p.call(2, json!({ "type": "dash.saveTab", "tab": { "id": "t", "name": "T", "rows": 14, "widgets": [widget("not an id")] } })).await;
    assert_eq!(
        bad,
        json!(["Tab \"T\", widget 1 (\"x\"): unknown game action \"not an id\""])
    );
    p.until(|m| {
        m["type"] == "notice" && m["text"].as_str().unwrap().contains("unknown game action")
    })
    .await;
    // An action the game does not list is kept on the board (decision C).
    let kept = p.call(29, json!({ "type": "dash.saveTab", "tab": { "id": "t", "name": "T", "rows": 14, "widgets": [widget("v_not_real")] } })).await;
    assert_eq!(kept, json!([]));

    let file = json!({ "schemaVersion": 1, "tabs": [{ "id": "shared", "name": "Shared", "rows": 14, "widgets": [widget("v_power_set_off")] }] }).to_string();
    assert_eq!(
        p.call(
            3,
            json!({ "type": "dash.import", "text": file, "confirm": true })
        )
        .await["applied"],
        false
    );
    let shown = p
        .call(4, json!({ "type": "dash.import", "text": file }))
        .await;
    assert_eq!(shown["summary"]["holdButtons"], 1);
    assert_eq!(
        p.call(
            5,
            json!({ "type": "dash.import", "text": file, "confirm": true })
        )
        .await["applied"],
        true
    );
    let exported = p.call(6, json!({ "type": "dash.export" })).await;
    let text: Value = serde_json::from_str(exported["text"].as_str().unwrap()).unwrap();
    assert_eq!(text["tabs"][0]["id"], "shared");
    let saved: Value = serde_json::from_str(
        &std::fs::read_to_string(rig.dir.path().join("dashboards.json")).unwrap(),
    )
    .unwrap();
    // The file holds every dashboard; the export is the one on screen. The old button opened as
    // its action's widget, so both are version 5.
    assert_eq!(saved["schemaVersion"], 5);
    assert_eq!(saved["dashboards"][0]["tabs"], text["tabs"]);
    assert_eq!(text["schemaVersion"], 5);
    assert_eq!(text["tabs"][0]["widgets"][0]["widget"], "v_power_set_off");
    // Every open dashboard page hears of the change, not only the one that made it.
    other
        .until(|m| m["type"] == "dashboard" && m["dashboard"]["tabs"][0]["id"] == "shared")
        .await;
}

#[tokio::test]
async fn a_dashboard_page_sets_how_times_are_shown_and_every_page_hears() {
    let rig = Rig::start().await;
    let file = rig.dir.path().join("app-settings.json");
    std::fs::write(&file, r#"{ "splash": false }"#).unwrap();
    let mut p = rig.portal("dash").await;
    let mut other = rig.portal("dash").await;
    other.call(1, json!({ "type": "dash.get" })).await;
    p.call(1, json!({ "type": "dash.get" })).await;
    let first = p.until(|m| m["type"] == "time").await;
    assert_eq!(first["time"], json!({ "zone": "auto", "clock": "24h" }));
    assert!(
        first["zones"]
            .as_array()
            .unwrap()
            .contains(&json!("America/Denver"))
    );

    let bad = p
        .call(
            2,
            json!({ "type": "time.set", "time": { "zone": "America/Nowhere", "clock": "24h" } }),
        )
        .await;
    assert_eq!(
        bad["problems"],
        json!(["Unknown time zone \"America/Nowhere\": pick one from the list"])
    );
    assert_eq!(bad["time"]["zone"], "auto");
    p.until(|m| m["type"] == "notice" && m["text"].as_str().unwrap().contains("Unknown time zone"))
        .await;

    let good = json!({ "zone": "America/Denver", "clock": "12h" });
    let set = p.call(3, json!({ "type": "time.set", "time": good })).await;
    assert_eq!(
        (set["problems"].clone(), set["time"].clone()),
        (json!([]), good.clone())
    );
    other
        .until(|m| m["type"] == "time" && m["time"] == good)
        .await;
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved, json!({ "splash": false, "time": good }));
}

/// A bus client after its welcome; `capabilities` goes in its hello.
async fn bus_client(rig: &Rig, capabilities: Value) -> Socket {
    let mut ws = rig.bus().await;
    send(
        &mut ws,
        &json!({ "type": "hello", "token": rig.bus_token(), "version": 1, "client": "test", "capabilities": capabilities }),
    )
    .await;
    assert_eq!(next(&mut ws).await.unwrap()["type"], "welcome");
    ws
}

/// Every message a bus client gets within `for_ms`.
async fn received(ws: &mut Socket, for_ms: u64) -> Vec<Value> {
    let until = tokio::time::Instant::now() + Duration::from_millis(for_ms);
    let mut seen = Vec::new();
    while let Ok(Some(Ok(m))) = tokio::time::timeout_at(until, ws.next()).await {
        if let Message::Text(t) = m {
            seen.push(serde_json::from_str(&t).unwrap());
        }
    }
    seen
}

#[tokio::test]
async fn keybind_functions_are_gone_and_a_client_that_says_keys_is_never_asked() {
    let rig = Rig::start().await;
    // An older plugin still says it can press keys, beside a capability nobody knows.
    let mut plugin = bus_client(&rig, json!(["future", "keys"])).await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    let dashboard = p.until(|m| m["type"] == "dashboard").await;
    assert!(dashboard.get("keybinds").is_none());
    assert!(dashboard["kinds"].get("keybind").is_none());
    let values = p.until(|m| m["type"] == "values").await;
    assert!(values.get("keys").is_none());

    // A page that still sends a keybind gets the answer any unknown message gets.
    assert_eq!(
        p.call(2, json!({ "type": "keybind", "fn": "pips-engine-up" }))
            .await,
        Value::Null
    );
    let pushed = received(&mut plugin, 300).await;
    assert!(
        pushed.iter().all(|m| m["type"] != "keybind"),
        "no keybind push: {pushed:?}"
    );
    // The plugin's calls are served as before.
    send(
        &mut plugin,
        &json!({ "type": "call", "id": 1, "call": { "op": "abort" } }),
    )
    .await;
    let answer = loop {
        let m = next(&mut plugin).await.expect("a result");
        if m["type"] == "result" {
            break m;
        }
    };
    assert_eq!(answer["result"], false);
    assert!(rig.triggers().is_empty());
}

#[tokio::test]
async fn the_values_carry_recording_only_while_the_app_records() {
    let rig = Rig::start().await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    let first = p.until(|m| m["type"] == "values").await;
    assert!(first.get("recording").is_none());

    rig.service.set_recording(true);
    p.until(|m| m["type"] == "values" && m["recording"] == true)
        .await;
    rig.service.set_recording(false);
    let after = p
        .until(|m| m["type"] == "values" && m.get("recording").is_none())
        .await;
    assert!(after.get("keys").is_none());
}

#[tokio::test]
async fn the_fleet_panel_offers_joining_the_consent_and_the_viewers_groups() {
    let rig = Rig::start().await;
    let mut page = rig.portal("dash").await;
    page.call(1, json!({ "type": "dash.get" })).await;
    let fleet = page.until(|m| m["type"] == "fleet").await;
    let me = rig.service.fleet_client().public_key();
    assert_eq!(fleet["me"]["member"], me.to_string());
    assert_eq!(fleet["me"]["fingerprint"], me.fingerprint());
    assert_eq!(fleet["link"]["state"], "none");
    assert_eq!(fleet["link"]["consent"], json!([]));
    assert_eq!(fleet["sharing"], false);
    assert_eq!(fleet["layout"], "personal");
    assert_eq!(fleet["groups"][0]["name"], "Ungrouped");
    assert_eq!(fleet["wings"][0]["groups"][0]["name"], "Ungrouped");
    assert!(fleet.get("demo").is_none());

    // The send consent, field by field, and its preview.
    let r = page
        .call(
            2,
            json!({ "type": "fleet.consent", "fields": ["ship.shields", "char.health"] }),
        )
        .await;
    assert_eq!(r["problems"], json!([]));
    page.until(|m| {
        m["type"] == "fleet" && m["link"]["consent"] == json!(["ship.shields", "char.health"])
    })
    .await;
    let r = page.call(3, json!({ "type": "fleet.preview" })).await;
    assert_eq!(r["card"]["member"], me.to_string());
    let fields: Vec<&str> = r["card"]["fields"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(fields, ["ship.shields", "char.health"]);
    let saved = std::fs::read_to_string(rig.dir.path().join("fleet-consent.json")).unwrap();
    assert!(saved.contains("ship.shields"), "{saved}");
    let r = page
        .call(
            4,
            json!({ "type": "fleet.consent", "fields": ["ship.secret"] }),
        )
        .await;
    assert_eq!(r["problems"].as_array().unwrap().len(), 1);

    // A bad invite is answered at once.
    let r = page
        .call(
            5,
            json!({ "type": "fleet.join", "invite": "https://x", "handle": "Lark" }),
        )
        .await;
    assert_eq!(r["problems"], json!(["an invite starts with cic://"]));

    // The viewer's own groups.
    let added = page
        .call(6, json!({ "type": "fleet.group.add", "name": "Wing 1" }))
        .await;
    assert_eq!(added["problems"], json!([]));
    let r = page
        .call(7, json!({ "type": "fleet.group.add", "name": "<b>" }))
        .await;
    assert_eq!(r["problems"].as_array().unwrap().len(), 1);
    page.until(|m| m["type"] == "fleet" && m["groups"][0]["name"] == "Wing 1")
        .await;
    let saved = std::fs::read_to_string(rig.dir.path().join("fleet-view.json")).unwrap();
    assert!(saved.contains("\"Wing 1\""));
    assert!(rig.dir.path().join("fleet-identity.key").exists());

    // Structure changes are made in the CIC portal: a page that still asks gets the
    // unknown-message error, and no change is made.
    for (id, msg) in [
        (
            8,
            json!({ "type": "fleet.change", "change": { "op": "place", "member": "m", "unit": null, "role": null } }),
        ),
        (9, json!({ "type": "fleet.moves", "member": "m" })),
    ] {
        let kind = msg["type"].as_str().unwrap().to_owned();
        let mut msg = msg;
        msg["id"] = json!(id);
        send(&mut page.ws, &msg).await;
        let answer = page.until(|m| m["type"] == "result" && m["id"] == id).await;
        assert_eq!(answer["error"], format!("unknown fleet message {kind}"));
        assert!(answer.get("result").is_none_or(Value::is_null), "{answer}");
    }
    rig.service.close().await;
}

/// A Corsair as a synthetic stream: wings and gear, coupled available, ESP not available, no
/// VTOL. The recordings are scrubbed, so class names are made up to look like the game's.
fn corsair_frame() -> Value {
    json!({ "vehicle": { "state": {
        "name": "Corsair",
        "class_name": "DRAK_Corsair",
        "manufacturer": "Drake Interplanetary",
        "master_mode": { "mode": "VEHICLE_MASTER_MODE_SCM" },
        "flight": {
            "state": { "gear": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED", "transformation": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED" },
            "settings": { "ifcs_coupled": { "enabled": true, "active": true }, "ifcs_esp": {}, "ifcs_g_safe": { "enabled": true } },
        },
    } } })
}

#[tokio::test]
async fn values_carry_the_ship_and_its_greyed_functions_and_a_ship_change_switches_the_dashboard() {
    let rig = Rig::start_full(Some(vec![corsair_frame(); 50])).await;
    let mut p = rig.portal("dash").await;
    let got = p.call(1, json!({ "type": "dash.get" })).await;
    // The default board holds widgets and looks, so it is version 5 (0.4.2).
    assert_eq!(got["schemaVersion"], 5, "the page still gets one dashboard");
    let values = p
        .until(|m| {
            m["type"] == "values" && m["ship"].is_object() && m["support"]["esp"].is_object()
        })
        .await;
    assert_eq!(values["ship"]["key"], "Drake Interplanetary / Corsair");
    assert_eq!(values["ship"]["className"], "DRAK_Corsair");
    assert_eq!(values["ship"]["dashboard"], Value::Null);
    assert_eq!(
        values["support"]["esp"],
        json!({ "state": "unavailable", "reason": "not available" })
    );
    // A greyed toggle's click is the game's own toggle, never set-to-state.
    assert_eq!(
        values["toggles"]["esp"]["click"],
        json!({ "type": "press", "action": "v_ifcs_toggle_esp" })
    );
    assert!(values["support"].get("gear").is_none());

    // Make the Corsair's dashboard from the current ship; it is shown at once.
    let made = p.call(2, json!({ "type": "dash.createForShip" })).await;
    assert_eq!(made["problems"], json!([]));
    assert_eq!(made["dashboard"]["theme"], "drake");
    let push = p
        .until(|m| m["type"] == "dashboard" && m["board"]["id"] == "drak_corsair")
        .await;
    assert_eq!(push["dashboards"].as_array().unwrap().len(), 2);
    assert_eq!(
        push["generic"]["tabs"][0]["id"], "main",
        "for detached windows"
    );
    assert_eq!(push["pinned"], true);
    let list = p.call(3, json!({ "type": "dash.list" })).await;
    assert_eq!(list["active"], "drak_corsair");
    assert_eq!(list["switchOnShipChange"], false);
    assert_eq!(
        p.call(4, json!({ "type": "dash.remove", "dashboard": "generic" }))
            .await["problems"],
        json!(["The generic dashboard cannot be removed"])
    );
    // Once the ship is recognised (2 s), a hand pick of the generic one stays, switching on or
    // not, until the ship changes.
    p.drain(2600).await;
    p.call(5, json!({ "type": "dash.setSwitch", "on": true }))
        .await;
    p.call(6, json!({ "type": "dash.select", "dashboard": "generic" }))
        .await;
    p.drain(1500).await;
    assert_eq!(rig.service.dashboards().list().active, "generic");
    let file: Value = serde_json::from_str(
        &std::fs::read_to_string(rig.dir.path().join("dashboards.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(file["switchOnShipChange"], true);
    assert_eq!(file["dashboards"][1]["ship"]["className"], "DRAK_Corsair");
    // Learned support is saved for the class name and the game's build key.
    let r = p
        .call(
            7,
            json!({ "type": "support.reset", "className": "DRAK_Corsair" }),
        )
        .await;
    assert_eq!(r["problems"], json!([]));
    rig.service.close().await;
}

#[tokio::test]
async fn a_ship_shows_its_friendly_name_or_the_users_own_everywhere() {
    let frame = json!({ "vehicle": { "state": {
        "name": "DRAK_Corsair_877723283935",
        "class_name": "DRAK_Corsair",
        "master_mode": { "mode": "VEHICLE_MASTER_MODE_SCM" },
    } } });
    let rig = Rig::start_full(Some(vec![frame; 400])).await;
    let file = rig.dir.path().join("app-settings.json");
    std::fs::write(&file, r#"{ "splash": false }"#).unwrap();
    let mut p = rig.portal("dash").await;
    let mut other = rig.portal("dash").await;
    other.call(1, json!({ "type": "dash.get" })).await;
    p.call(1, json!({ "type": "dash.get" })).await;
    let names = p.until(|m| m["type"] == "shipNames").await;
    assert_eq!(names["names"], json!({}));
    let values = p
        .until(|m| m["type"] == "values" && m["ship"].is_object())
        .await;
    assert_eq!(values["values"]["ship.name"]["text"], "Drake Corsair");
    assert_eq!(values["ship"]["name"], "Drake Corsair");
    assert_eq!(values["ship"]["key"], "Drake Interplanetary / Corsair");
    let status = p
        .until(|m| m["type"] == "status" && m["status"]["inShip"] == true)
        .await;
    assert_eq!(status["status"]["ship"], "Drake Corsair");

    let bad = p
        .call(
            2,
            json!({ "type": "shipNames.set", "className": "DRAK_Corsair", "name": "<b>" }),
        )
        .await;
    assert_eq!(bad["problems"].as_array().unwrap().len(), 1);
    p.until(|m| m["type"] == "notice" && m["text"].as_str().unwrap().contains("ship name"))
        .await;

    let set = p
        .call(
            3,
            json!({ "type": "shipNames.set", "className": "DRAK_Corsair", "name": "Old Betsy" }),
        )
        .await;
    assert_eq!(set["problems"], json!([]));
    other
        .until(|m| m["type"] == "shipNames" && m["names"]["DRAK_Corsair"] == "Old Betsy")
        .await;
    let values = p
        .until(|m| m["type"] == "values" && m["ship"]["name"] == "Old Betsy")
        .await;
    assert_eq!(values["values"]["ship.name"]["text"], "Old Betsy");
    assert_eq!(values["ship"]["derivedName"], "Drake Corsair");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(
        saved,
        json!({ "splash": false, "shipNames": { "DRAK_Corsair": "Old Betsy" } })
    );

    let made = p.call(4, json!({ "type": "dash.createForShip" })).await;
    assert_eq!(made["dashboard"]["name"], "Old Betsy");
    let push = p
        .until(|m| m["type"] == "dashboard" && m["board"]["id"] == "drak_corsair")
        .await;
    assert_eq!(push["dashboards"][1]["shipName"], "Old Betsy");

    let clear = p
        .call(
            5,
            json!({ "type": "shipNames.set", "className": "DRAK_Corsair", "name": "" }),
        )
        .await;
    assert_eq!(clear["problems"], json!([]));
    p.until(|m| m["type"] == "values" && m["ship"]["name"] == "Drake Corsair")
        .await;
    let push = p
        .until(|m| m["type"] == "dashboard" && m["dashboards"][1]["shipName"] == "Drake Corsair")
        .await;
    assert_eq!(
        push["dashboards"][1]["name"], "Old Betsy",
        "the dashboard keeps its own name"
    );
    rig.service.close().await;
}

#[tokio::test]
async fn a_new_ship_with_switching_on_shows_its_dashboard_after_two_seconds() {
    let mut frames = vec![json!({ "vehicle": { "state": { "class_name": "ANVL_Arrow" } } }); 200];
    frames.extend(vec![corsair_frame(); 400]);
    let rig = Rig::start_full(Some(frames)).await;
    let store = rig.service.dashboards();
    let known = sc_service::dashboard::Known::default();
    let corsair = sc_service::dashboard::ShipRef {
        manufacturer: "Drake Interplanetary".into(),
        model: "Corsair".into(),
        class_name: Some("DRAK_Corsair".into()),
    };
    store.create_for_ship(corsair, None, None, &known).unwrap();
    store.select("generic", true).unwrap();
    store.set_switch(Some(&json!(true))).unwrap();
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    // 4 s of Arrow (no dashboard: generic), then the Corsair: its own after 2 s.
    let push = p
        .until(|m| m["type"] == "dashboard" && m["board"]["id"] == "drak_corsair")
        .await;
    assert_eq!(push["board"]["ship"]["model"], "Corsair");
    assert_eq!(push["pinned"], false);
    let saved: Value = serde_json::from_str(
        &std::fs::read_to_string(rig.dir.path().join("ship-support.json")).unwrap(),
    )
    .unwrap();
    let ships: Vec<&str> = saved["ships"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["className"].as_str().unwrap())
        .collect();
    assert!(ships.contains(&"ANVL_Arrow"));
    // No game build key: what a ship reports is learned whatever the game's action list.
    assert!(saved["ships"][0].get("build").is_none());
    rig.service.close().await;
}

/// The rule (owner, 18 Dec 2026): telemetry may be shown and shared, but no telemetry change on
/// its own may send a game action. Every kind of change the 5.0 telemetry brings is played,
/// with a dashboard page, a portal page and a bus client open and ship switching on: the game
/// must receive no trigger at all. The contract inputs ride along: a hauling session in the game
/// log, a capture press and pasted text fill the ledger and send nothing either.
#[tokio::test]
async fn no_telemetry_change_alone_sends_an_action() {
    let ship = |class: &str, lights: bool, gear: &str, qt: &str| {
        json!({ "vehicle": { "state": {
            "name": class, "class_name": class, "lights_enabled": lights,
            "flight": { "state": { "gear": gear }, "instruments": { "speed": 10 } },
            "power": { "engines": lights, "weapons": !lights },
            "quantum_travel": { "state": qt, "spool_ratio": 0.5, "destination": { "id": "Place", "display_name": "Place" } },
            "annunciators": { "misl": "ANNUNCIATOR_STATE_MAJOR_FLASHING" },
            "doors": { "open_state": if lights { "DOOR_OPEN_STATE_OPENED" } else { "DOOR_OPEN_STATE_CLOSED" }, "lock_state": "DOOR_LOCK_STATE_LOCKED" },
            "shields": { "level": 0.8, "faces": [1.4, 0.5, -0.2, 0.3] },
        } } })
    };
    let actor = |contract: Option<Value>, events: &[&str]| {
        let mut state = json!({
            "operator_mode": "ACTOR_OPERATOR_MODE_COMBAT", "crime_stat": 3,
            "location": { "hierarchy": [{ "id": "Stanton", "display_name": "Stanton" }], "armistice_zone": true },
        });
        if let Some(c) = contract {
            state["tracked_contract"] = c;
        }
        let events: Vec<Value> = events.iter().map(|t| json!({ "type": t })).collect();
        json!({
            "actor": {
                "state": state,
                "vitals": { "health": { "current": 0, "max": 100 }, "heart_rate": if events.is_empty() { 300.0 } else { 72.0 }, "body_temperature": { "current": 41.5, "max": 100 }, "gravity": 0.9 },
                "environment": { "breathable_atmosphere": events.is_empty(), "external_temperature": -95.0 },
            },
            "events": { "events": events },
            "game": { "state": "GAME_STATE_IN_GAME", "menu_open": true },
        })
    };
    let merge = |mut a: Value, b: Value| {
        a.as_object_mut()
            .unwrap()
            .extend(b.as_object().unwrap().clone());
        a
    };
    let deployed = "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED";
    let moving = "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTING";
    let contract =
        json!({ "revision": 1, "details": { "title": "Delivery", "objectives_total": 1 } });
    let frames = [
        merge(
            ship(
                "ANVL_Carrack",
                true,
                deployed,
                "QUANTUM_TRAVEL_STATE_ALIGNING",
            ),
            actor(
                Some(contract.clone()),
                &["GAME_EVENT_TYPE_ACTOR_ENTER_SEAT"],
            ),
        ),
        merge(
            ship(
                "ANVL_Carrack",
                false,
                moving,
                "QUANTUM_TRAVEL_STATE_TRAVELING",
            ),
            actor(Some(json!({ "revision": 2 })), &[]),
        ),
        merge(
            ship(
                "DRAK_Cutter",
                true,
                deployed,
                "QUANTUM_TRAVEL_STATE_COOLDOWN",
            ),
            actor(None, &["GAME_EVENT_TYPE_ACTOR_DOWNED"]),
        ),
        actor(
            None,
            &[
                "GAME_EVENT_TYPE_ACTOR_LEAVE_SEAT",
                "GAME_EVENT_TYPE_ACTOR_DEAD",
            ],
        ),
        json!({ "game": { "state": "GAME_STATE_LOADING" } }),
        merge(
            ship("DRAK_Cutter", false, moving, "QUANTUM_TRAVEL_STATE_OFF"),
            actor(Some(contract), &["GAME_EVENT_TYPE_ACTOR_RESPAWN"]),
        ),
    ];
    let frames: Vec<Value> = frames.iter().cycle().take(60).cloned().collect();
    let rig = Rig::start_full(Some(frames)).await;
    let mut page = rig.portal("dash").await;
    send(
        &mut page.ws,
        &json!({ "type": "dash.setSwitch", "id": 1, "on": true }),
    )
    .await;
    send(&mut page.ws, &json!({ "type": "dash.get", "id": 2 })).await;
    // Every widget library look on a tab of its own, as the page draws them while frames play.
    let value = |look: &str, id: &str, x: u32, y: u32, w: u32, h: u32| json!({ "id": format!("{look}-{x}-{y}"), "kind": "readout", "x": x, "y": y, "w": w, "h": h, "bind": { "kind": "value", "id": id }, "look": look });
    let fixed = |kind: &str, look: &str, x: u32, y: u32, w: u32, h: u32| json!({ "id": format!("{look}-{x}-{y}"), "kind": kind, "x": x, "y": y, "w": w, "h": h, "bind": { "kind": kind }, "look": look });
    let toggle = |look: &str, id: &str, x: u32, y: u32| json!({ "id": format!("{look}-{x}-{y}"), "kind": "toggle", "x": x, "y": y, "w": 4, "h": 3, "bind": { "kind": "toggle", "id": id }, "look": look });
    let library = json!([
        value("column", "actor.body_temperature", 0, 0, 2, 4),
        value("dial", "actor.external_temperature", 2, 0, 3, 3),
        value("trace", "actor.heart_rate", 5, 0, 4, 3),
        value("sweep", "actor.heart_rate", 9, 0, 4, 3),
        value("tape", "ship.heading", 13, 0, 8, 2),
        value("state-tile", "actor.breathable", 21, 0, 3, 2),
        value("state-tile", "actor.gravity", 21, 2, 3, 2),
        value("boost-meter", "ship.boost_reserves", 13, 2, 6, 3),
        value("silhouette", "actor.health", 0, 4, 6, 8),
        value("zone-chips", "location.armistice", 6, 4, 6, 2),
        toggle("gear-tile", "gear", 12, 5),
        toggle("doors", "door_locks", 16, 5),
        fixed("shields", "combat", 0, 12, 6, 6),
        fixed("shields", "ring", 6, 12, 6, 6),
        fixed("shields", "facebars", 12, 12, 6, 6),
        fixed("status", "session", 18, 12, 6, 6),
        fixed("config", "tiles", 0, 18, 8, 6),
        fixed("power", "pip-stack", 8, 18, 9, 5),
    ]);
    let saved = page.call(10, json!({ "type": "dash.saveTab", "tab": { "id": "library", "name": "Library", "rows": 24, "widgets": library } })).await;
    assert_eq!(saved, json!([]));
    let _portal = rig.portal("portal").await;
    let mut bus = rig.bus().await;
    send(
        &mut bus,
        &json!({ "type": "hello", "token": rig.bus_token(), "client": "deck" }),
    )
    .await;
    page.until(|m| m["type"] == "values").await;
    let install = rig.dir.path().join("StarCitizen");
    let log = install.join("LIVE").join("Game.log");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    std::fs::write(&log, "").unwrap();
    send(
        &mut page.ws,
        &json!({ "type": "game.set", "id": 3, "installFolder": install.to_string_lossy() }),
    )
    .await;
    // The reader picks the log up from its end, then reads what the game writes.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    std::fs::write(&log, include_str!("fixtures/gamelog-hauling-session.log")).unwrap();
    send(
        &mut page.ws,
        &json!({ "type": "contract.capture", "id": 4 }),
    )
    .await;
    send(&mut page.ws, &json!({ "type": "contract.parseText", "id": 5, "text": "Deliver Copper to Levski: 0/2 SCU" })).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(rig.triggers().is_empty(), "{:?}", rig.triggers());
    // The telemetry's tracked "Delivery" and the logged hauling contract.
    let ledger = rig.service.contracts().ledger();
    assert!(ledger.entries.iter().any(|e| e.title == "Delivery"));
    assert!(
        ledger
            .entries
            .iter()
            .any(|e| e.mission_id.as_deref() == Some("5e6f7a8b-1111-4c2d-9e3f-aabbccddeeff"))
    );
}

/// A settings folder as Hardpoint v0.1.1 left it still loads: its time, ship names, relay and
/// hosting settings stand, and the game connection reads as the defaults.
#[tokio::test]
async fn a_v0_1_1_settings_folder_keeps_working() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app-settings.json");
    std::fs::write(&file, include_str!("fixtures/app-settings-v0.1.1.json")).unwrap();
    let game = Arc::new(ReplayGame::new(vec![], ReplayOptions::default()).unwrap());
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
    let mut ws = {
        let mut request = format!("ws://127.0.0.1:{}/portal", service.port())
            .into_client_request()
            .unwrap();
        let origin = format!("http://127.0.0.1:{}", service.port());
        request
            .headers_mut()
            .insert("origin", origin.parse().unwrap());
        tokio_tungstenite::connect_async(request).await.unwrap().0
    };
    send(
        &mut ws,
        &json!({ "type": "hello", "token": service.token().as_str(), "client": "dash" }),
    )
    .await;
    send(&mut ws, &json!({ "type": "dash.get", "id": 1 })).await;
    let mut page = Page { ws, seen: vec![] };
    let time = page.until(|m| m["type"] == "time").await;
    assert_eq!(time["time"]["zone"], "Europe/London");
    let names = page.until(|m| m["type"] == "shipNames").await;
    assert_eq!(names["names"]["DRAK_Corsair"], "Old Betsy");
    let game = page.until(|m| m["type"] == "gameConnection").await;
    assert_eq!(game["address"], "127.0.0.1:2942");
    assert_eq!(game["passphraseSet"], false);
    // The Cargo and Map tabs start on, with an empty ledger and the first-run screen.
    let cargo = page.until(|m| m["type"] == "cargo").await;
    assert_eq!(
        (cargo["enabled"].as_bool(), cargo["firstRun"].as_bool()),
        (Some(true), Some(true))
    );
    assert_eq!(cargo["entries"], json!([]));
    assert!(!dir.path().join("cargo.json").exists());
    assert_eq!(service.fleet_host().setup().0, 47530);
    // Nothing was rewritten just by loading.
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        include_str!("fixtures/app-settings-v0.1.1.json")
    );
    service.close().await;
}

/// The port lock switch and the ATC buttons send nothing until pressed; Lock sends the explicit
/// lock action, Unlock needs its hold, and an ATC look is refused on any other action.
#[tokio::test]
async fn a_dashboard_with_ports_and_atc_buttons_sends_nothing_until_pressed() {
    let rig = Rig::start().await;
    let mut p = rig.portal("dash").await;
    let atc = |id: &str, x: u32, action: &str, look: &str| json!({ "id": id, "kind": "action", "x": x, "y": 3, "w": 3, "h": 3, "bind": { "kind": "action", "id": action }, "look": look });
    let widgets = json!([
        { "id": "ports", "kind": "ports", "x": 0, "y": 0, "w": 5, "h": 2, "bind": { "kind": "ports" }, "look": "switch" },
        atc("atc", 0, "v_atc_request", "atc-framed"),
        atc("load", 3, "v_atc_loading_area_request", "atc-teal"),
        atc("dock", 6, "v_toggle_docking_request", "atc-line"),
    ]);
    let saved = p.call(1, json!({ "type": "dash.saveTab", "tab": { "id": "atc", "name": "ATC", "rows": 14, "widgets": widgets } })).await;
    assert_eq!(saved, json!([]));
    let refused = p.call(2, json!({ "type": "dash.saveTab", "tab": { "id": "bad", "name": "Bad", "rows": 14, "widgets": [atc("x", 0, "mobiglas", "atc-teal")] } })).await;
    assert!(refused.to_string().contains("the atc-teal look is for v_atc_request, v_atc_loading_area_request, v_toggle_docking_request only"), "{refused}");
    p.call(6, json!({ "type": "dash.get" })).await;
    p.until(|m| m["type"] == "values" && m["inShip"] == true)
        .await;
    p.drain(2500).await;
    assert!(rig.triggers().is_empty(), "{:?}", rig.triggers());

    assert_eq!(
        p.call(3, json!({ "type": "press", "action": "v_lock_all_ports" }))
            .await["ok"],
        true
    );
    let unheld = p
        .call(
            4,
            json!({ "type": "press", "action": "v_unlock_all_ports", "confirmed": true }),
        )
        .await;
    assert_eq!(unheld["ok"], false, "{unheld}");
    assert_eq!(
        p.call(5, json!({ "type": "press", "action": "v_atc_request" }))
            .await["ok"],
        true
    );
    assert_eq!(rig.triggers(), ["v_lock_all_ports", "v_atc_request"]);
}

/// The port light's last sent command is the service's: every dashboard page gets it on connect
/// and when a press is taken anywhere; a refused press leaves it, and a new service starts empty.
#[tokio::test]
async fn every_dashboard_page_sees_the_same_last_sent_port_command() {
    let last = |m: &Value| m["type"] == "ports";
    let rig = Rig::start().await;
    let mut a = rig.portal("a").await;
    let mut b = rig.portal("b").await;
    for p in [&mut a, &mut b] {
        p.call(1, json!({ "type": "dash.get" })).await;
        assert_eq!(p.until(last).await["sent"], Value::Null);
    }

    let pressed = a
        .call(2, json!({ "type": "press", "action": "v_lock_all_ports" }))
        .await;
    assert_eq!(pressed["ok"], true, "{pressed}");
    for p in [&mut a, &mut b] {
        p.until(|m| last(m) && m["sent"] == "v_lock_all_ports")
            .await;
    }

    let unheld = b
        .call(
            3,
            json!({ "type": "press", "action": "v_unlock_all_ports", "confirmed": true }),
        )
        .await;
    assert_eq!(unheld["ok"], false, "{unheld}");
    a.drain(500).await;
    b.drain(500).await;
    for p in [&a, &b] {
        let sent: Vec<_> = p
            .seen
            .iter()
            .filter(|m| last(m))
            .map(|m| m["sent"].clone())
            .collect();
        assert_eq!(sent, [Value::Null, json!("v_lock_all_ports")]);
    }

    let mut c = rig.portal("c").await;
    c.call(1, json!({ "type": "dash.get" })).await;
    assert_eq!(c.until(last).await["sent"], "v_lock_all_ports");

    b.call(
        4,
        json!({ "type": "hold.start", "action": "v_unlock_all_ports" }),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(1600)).await;
    let held = b
        .call(
            5,
            json!({ "type": "press", "action": "v_unlock_all_ports", "confirmed": true }),
        )
        .await;
    assert_eq!(held["ok"], true, "{held}");
    for p in [&mut a, &mut b, &mut c] {
        p.until(|m| last(m) && m["sent"] == "v_unlock_all_ports")
            .await;
    }
    assert_eq!(rig.triggers(), ["v_lock_all_ports", "v_unlock_all_ports"]);

    let fresh = Rig::start().await;
    let mut d = fresh.portal("d").await;
    d.call(1, json!({ "type": "dash.get" })).await;
    assert_eq!(d.until(last).await["sent"], Value::Null);
}

/// A port lock press the Stream Deck bus sends, and the game takes, moves the same light every
/// dashboard page shows; the plugin does its own Unlock hold where the option says.
#[tokio::test]
async fn a_bus_port_lock_press_moves_the_dashboard_light() {
    let rig = Rig::start().await;
    let mut page = rig.portal("dash").await;
    page.call(1, json!({ "type": "dash.get" })).await;
    let last = |m: &Value| m["type"] == "ports";
    assert_eq!(page.until(last).await["sent"], Value::Null);

    let mut bus = rig.bus().await;
    send(
        &mut bus,
        &json!({ "type": "hello", "token": rig.bus_token(), "version": 1, "client": "t" }),
    )
    .await;
    assert_eq!(next(&mut bus).await.unwrap()["type"], "welcome");
    let mut call = async |id: u32, call: Value| {
        send(&mut bus, &json!({ "type": "call", "id": id, "call": call })).await;
        loop {
            let m = next(&mut bus).await.unwrap();
            if m["type"] == "result" && m["id"] == id {
                return m["result"].clone();
            }
        }
    };

    // The plugin times its own hold and says confirmed; a plain press of an action set to hold
    // is refused and leaves the light.
    let unconfirmed = call(1, json!({ "op": "press", "action": "v_unlock_all_ports" })).await;
    assert_eq!(unconfirmed["status"], "needs-confirm", "{unconfirmed}");
    let locked = call(2, json!({ "op": "press", "action": "v_lock_all_ports" })).await;
    assert_eq!(locked["ok"], true, "{locked}");
    page.until(|m| last(m) && m["sent"] == "v_lock_all_ports")
        .await;
    let toggle = call(
        3,
        json!({ "op": "press", "action": "v_toggle_all_portlocks", "confirmed": true }),
    )
    .await;
    assert_eq!(toggle["ok"], true, "{toggle}");
    let unlocked = call(
        4,
        json!({ "op": "press", "action": "v_unlock_all_ports", "confirmed": true }),
    )
    .await;
    assert_eq!(unlocked["ok"], true, "{unlocked}");
    page.until(|m| last(m) && m["sent"] == "v_unlock_all_ports")
        .await;

    let sent: Vec<_> = page
        .seen
        .iter()
        .filter(|m| last(m))
        .map(|m| m["sent"].clone())
        .collect();
    assert_eq!(
        sent,
        [
            Value::Null,
            json!("v_lock_all_ports"),
            json!("v_unlock_all_ports")
        ]
    );
}

/// A raw HTTP request with extra header lines; the status and body.
async fn http(rig: &Rig, method: &str, path: &str, headers: &str) -> (u16, String) {
    let mut tcp = TcpStream::connect(("127.0.0.1", rig.service.port()))
        .await
        .unwrap();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{headers}Content-Length: 0\r\nConnection: close\r\n\r\n"
    );
    tcp.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    tcp.read_to_string(&mut response).await.unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    (
        head.split(' ').nth(1).unwrap().parse().unwrap(),
        body.to_owned(),
    )
}

#[tokio::test]
async fn the_widgets_endpoint_needs_the_token_and_reload_rereads_the_folder() {
    let rig = Rig::start().await;
    let token = rig.service.token().as_str().to_owned();
    let auth = format!("Authorization: Bearer {token}\r\n");
    assert_eq!(http(&rig, "GET", "/api/widgets", "").await.0, 401);
    let wrong = format!("Authorization: Bearer {}\r\n", "0".repeat(64));
    assert_eq!(http(&rig, "GET", "/api/widgets", &wrong).await.0, 401);
    let elsewhere = format!("{auth}Origin: http://evil.example\r\n");
    assert_eq!(http(&rig, "GET", "/api/widgets", &elsewhere).await.0, 401);

    let (status, body) = http(&rig, "GET", "/api/widgets", &auth).await;
    assert_eq!(status, 200);
    let before: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(before["format"], 3);
    let widgets = |m: &Value| m["format3"]["widgets"].as_array().unwrap().len();
    let built_in = widgets(&before);

    put_widgets(&rig, "mine", &nav_guns());
    put_widgets(
        &rig,
        "old",
        &json!({ "format": 2, "widget": { "id": "old" } }),
    );
    assert_eq!(http(&rig, "POST", "/api/widgets/reload", "").await.0, 401);
    let (status, body) = http(&rig, "POST", "/api/widgets/reload", &auth).await;
    assert_eq!(status, 200);
    let after: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(widgets(&after), built_in + 1);
    let old: Vec<&Value> = after["format3"]["report"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["file"] == "widgets/old.json")
        .collect();
    assert_eq!(old.len(), 1, "{old:?}");
    assert!(
        old[0]["reason"].as_str().unwrap().contains("format 2"),
        "{old:?}"
    );
    assert!(rig.triggers().is_empty());
}

/// A player's widgets file, widgets/<name>.json.
fn put_widgets(rig: &Rig, name: &str, file: &Value) {
    let dir = rig.dir.path().join("widgets");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.json")), file.to_string()).unwrap();
}

/// A rocker that fires any action on each side, such as NAV mode on one and guns on the other.
fn nav_guns() -> Value {
    json!({ "format": 3, "widgets": { "nav-guns": {
        "name": "NAV / guns", "category": "Mine", "data": "master_mode",
        "types": { "rocker": { "states": {
            "left": { "action": "v_master_mode_set_nav" },
            "right": { "action": "v_set_guns_mode" } } } } } } })
}

#[tokio::test]
async fn the_page_engine_and_the_built_in_widget_files_are_served() {
    let rig = Rig::start().await;
    let (status, head, body) = rig.get("/widget-engine.js").await;
    assert_eq!(status, 200);
    assert!(head.contains("content-type: text/javascript"), "{head}");
    assert!(head.contains("x-content-type-options: nosniff"), "{head}");
    assert!(body.contains("HP_WIDGETS"));
    // The key layer's module, under the same script rules as the engine.
    let (status, head, body) = rig.get("/widget-key.js").await;
    assert_eq!(status, 200);
    assert!(head.contains("content-type: text/javascript"), "{head}");
    assert!(head.contains("x-content-type-options: nosniff"), "{head}");
    assert!(!body.is_empty());
    // The editor's module, the same.
    let (status, head, body) = rig.get("/widget-editor.js").await;
    assert_eq!(status, 200);
    assert!(head.contains("content-type: text/javascript"), "{head}");
    assert!(body.contains("HP_WEDIT"));
    let (status, head, body) = rig.get("/widgets/doors.json").await;
    assert_eq!(status, 200);
    assert!(head.contains("content-type: application/json"), "{head}");
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["id"], "doors");
    for bad in [
        "/widgets/doors",
        "/widgets/Pulse.json",
        "/widgets/..%2fdash.html",
        "/widgets/none.json",
        "/widgets/.json",
    ] {
        assert_eq!(rig.get(bad).await.0, 404, "{bad}");
    }
}

#[tokio::test]
async fn the_dashboard_shows_life_from_the_games_events_with_fleet_sharing_off() {
    let downed = json!({
        "actor": { "state": { "health": { "current": 0.8 } } },
        "events": { "events": [ { "type": "GAME_EVENT_TYPE_ACTOR_DOWNED" } ] },
    });
    let rig = Rig::start_full(Some(vec![downed; 50])).await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    let values = p
        .until(|m| m["type"] == "values" && m["values"]["actor.life"]["text"] == "DOWNED")
        .await;
    assert_eq!(values["values"]["actor.life"]["tone"], "warn");
    assert!(rig.triggers().is_empty());
}

#[tokio::test]
async fn actor_life_reaches_the_page_as_text_for_each_event() {
    for (event, text) in [
        ("GAME_EVENT_TYPE_ACTOR_SPAWN", "UP"),
        ("GAME_EVENT_TYPE_ACTOR_DOWNED", "DOWNED"),
        ("GAME_EVENT_TYPE_ACTOR_DEAD", "DEAD"),
        ("GAME_EVENT_TYPE_ACTOR_RESPAWN", "RESPAWNED"),
    ] {
        let frame = json!({
            "actor": { "state": { "health": { "current": 0.8 } } },
            "events": { "events": [ { "type": event } ] },
        });
        let rig = Rig::start_full(Some(vec![frame; 50])).await;
        let mut p = rig.portal("dash").await;
        p.call(1, json!({ "type": "dash.get" })).await;
        let values = p
            .until(|m| m["type"] == "values" && m["values"]["actor.life"]["text"] == text)
            .await;
        assert_eq!(
            values["values"]["actor.life"]["freshness"], "fresh",
            "{event}"
        );
    }
}

async fn http_json(rig: &Rig, method: &str, path: &str, headers: &str, body: &str) -> (u16, Value) {
    let mut tcp = TcpStream::connect(("127.0.0.1", rig.service.port()))
        .await
        .unwrap();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    tcp.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    tcp.read_to_string(&mut response).await.unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, serde_json::from_str(body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn the_editor_routes_need_the_token_and_save_only_what_the_loader_takes() {
    let rig = Rig::start().await;
    let token = rig.service.token().as_str().to_owned();
    let auth = format!("Authorization: Bearer {token}\r\n");
    let elsewhere = format!("{auth}Origin: http://evil.example\r\n");
    let copy = r#"{ "from": "lights", "to": "my-lights" }"#;
    for headers in ["", elsewhere.as_str()] {
        assert_eq!(
            http_json(&rig, "POST", "/api/widgets/duplicate", headers, copy)
                .await
                .0,
            401
        );
        assert_eq!(
            http_json(&rig, "GET", "/api/widgets/lights/source", headers, "")
                .await
                .0,
            401
        );
        assert_eq!(
            http_json(&rig, "POST", "/api/widgets/lights/save", headers, "{}")
                .await
                .0,
            401
        );
    }
    let file = rig.dir.path().join("widgets/my-lights.json");
    assert!(!file.exists());
    assert_eq!(
        http_json(&rig, "POST", "/api/widgets/duplicate", &auth, "not json")
            .await
            .0,
        400
    );

    let (status, body) = http_json(&rig, "GET", "/api/widgets/lights/source", &auth, "").await;
    assert_eq!(status, 200);
    assert_eq!(body["builtIn"], true);
    assert_eq!(
        http_json(&rig, "GET", "/api/widgets/..%2fdash/source", &auth, "")
            .await
            .0,
        404
    );

    let (status, body) = http_json(&rig, "POST", "/api/widgets/duplicate", &auth, copy).await;
    assert_eq!(status, 200);
    assert_eq!(body["ok"], true, "{body}");
    let source: Value = serde_json::from_str(body["source"].as_str().unwrap()).unwrap();
    assert_eq!(source["widgets"]["my-lights"]["data"], "lights");
    let (_, again) = http_json(&rig, "POST", "/api/widgets/duplicate", &auth, copy).await;
    assert_eq!(again["ok"], false);

    let before = std::fs::read(&file).unwrap();
    let mut bad = source.clone();
    bad["format"] = json!(2);
    let ask = json!({ "source": bad.to_string() }).to_string();
    let (_, refused) = http_json(&rig, "POST", "/api/widgets/my-lights/save", &auth, &ask).await;
    assert_eq!(refused["ok"], false);
    assert_eq!(std::fs::read(&file).unwrap(), before);

    let mut good = source.clone();
    good["widgets"]["my-lights"]["name"] = json!("My lights");
    let ask = json!({ "source": good.to_string() }).to_string();
    let (_, saved) = http_json(&rig, "POST", "/api/widgets/my-lights/save", &auth, &ask).await;
    assert_eq!(saved["ok"], true, "{saved}");
    let model: Value =
        serde_json::from_str(&http(&rig, "GET", "/api/widgets", &auth).await.1).unwrap();
    let mine = model["format3"]["widgets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "my-lights")
        .unwrap();
    assert_eq!(mine["name"], "My lights");

    let (_, built_in) = http_json(&rig, "POST", "/api/widgets/lights/save", &auth, &ask).await;
    assert_eq!(built_in["ok"], false);
}

/// Decision G: a push on a switch latches. Each press reads the gear first and sends the
/// opposite set action: retract while down, deploy while up.
#[tokio::test]
async fn the_landing_gears_push_sends_the_opposite_of_what_the_gear_reads() {
    let gear_actions = [
        "v_toggle_landing_system",
        "v_deploy_landing_system",
        "v_retract_landing_system",
    ];
    for (reads, sends) in [
        (
            "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED",
            "v_retract_landing_system",
        ),
        (
            "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED",
            "v_deploy_landing_system",
        ),
    ] {
        let frame = json!({ "vehicle": { "state": {
            "name": "Test ship",
            "flight": { "state": { "gear": reads } },
        } } });
        let rig = Rig::start_with(Some(vec![frame; 50]), &gear_actions).await;
        let mut p = rig.portal("dash").await;
        p.call(1, json!({ "type": "dash.get" })).await;
        p.until(|m| m["type"] == "values" && m["modes"]["gear"]["position"].is_string())
            .await;
        let press = json!({ "id": 2, "type": "widget.press", "widget": "gear", "look": "push", "press": "push" });
        let answer = p.call(2, press).await;
        assert_eq!(answer["ok"], true, "{reads}: {answer}");
        assert_eq!(rig.triggers(), [sends], "{reads}");
    }
}

/// Hold is a key on the action only: the door-lock latch locks on a plain press and needs the
/// hold to unlock, as v_unlock_all_doors is set to hold and v_lock_all_doors is not. The service
/// reads the hold of the action it really sends, so a bezel's `set` obeys it too.
#[tokio::test]
async fn a_latch_holds_only_to_enter_the_state_whose_action_is_set_to_hold() {
    let actions = [
        "v_lock_all_doors",
        "v_unlock_all_doors",
        "v_toggle_all_doorlocks",
    ];
    for locked in [true, false] {
        let lock_state = if locked {
            "DOOR_LOCK_STATE_LOCKED"
        } else {
            "DOOR_LOCK_STATE_UNLOCKED"
        };
        let frame = json!({ "vehicle": { "state": {
            "name": "Test ship", "doors": { "lock_state": lock_state },
        } } });
        let rig = Rig::start_with(Some(vec![frame; 50]), &actions).await;
        let mut p = rig.portal("dash").await;
        p.call(1, json!({ "type": "dash.get" })).await;
        let model = p
            .call(2, json!({ "type": "widget.model", "widget": "door_locks" }))
            .await;
        let (look, state) = model["choices"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|c| {
                let states = c["controls"][0]["states"].as_array()?;
                let s = states.iter().find(|s| s["holdFollows"] == true)?;
                Some((c["id"].clone(), s["name"].as_str()?.to_owned()))
            })
            .expect("a door-lock choice whose state holds by the side it enters");
        let key = "v_unlock_all_doors";
        let holds_at = format!("door_locks|{}|main|{state}", look.as_str().unwrap());
        // A push from before the first frame reads no lock state; wait for the one that does,
        // and require its hold to agree with it: the action to hold for, or false.
        let values = p
            .until(|m| {
                m["type"] == "values"
                    && m["toggles"]["door_locks"]["on"] == locked
                    && !m["holds"][&holds_at].is_null()
            })
            .await;
        let want = if locked {
            json!("v_unlock_all_doors")
        } else {
            json!(false)
        };
        assert_eq!(values["holds"][&holds_at], want, "{lock_state}");
        let toggle = &values["toggles"]["door_locks"];
        assert_eq!(toggle["holdTo"], json!({ "off": "v_unlock_all_doors" }));
        assert_eq!(
            toggle["hold"].as_str(),
            locked.then_some("v_unlock_all_doors")
        );
        let press = |id: u32, confirmed: bool| {
            json!({ "id": id, "type": "widget.press", "widget": "door_locks", "look": look,
                "state": state, "confirmed": confirmed })
        };
        let plain = p.call(3, press(3, false)).await;
        if !locked {
            assert_eq!(plain["ok"], true, "locking is a plain press: {plain}");
            assert_eq!(rig.triggers(), ["v_lock_all_doors"]);
            continue;
        }
        assert_eq!(plain["ok"], false, "unlocking needs the hold: {plain}");
        let set = p
            .call(
                4,
                json!({ "type": "set", "toggle": "door_locks", "to": "off" }),
            )
            .await;
        assert_eq!(set["ok"], false, "a bezel's set obeys it too: {set}");
        assert!(rig.triggers().is_empty(), "{:?}", rig.triggers());
        p.call(5, json!({ "type": "hold.start", "action": key }))
            .await;
        tokio::time::sleep(Duration::from_millis(1600)).await;
        let held = p.call(6, press(6, true)).await;
        assert_eq!(held["ok"], true, "{held}");
        assert_eq!(rig.triggers(), ["v_unlock_all_doors"]);
    }
}

/// A ship's press (`"inSeat": true`, ATC) is refused out of a ship and sends in one; an emote
/// (`"inSeat": false`) sends either way.
#[tokio::test]
async fn a_seat_press_is_refused_on_foot_and_sends_in_a_ship_while_an_emote_always_sends() {
    let actions = ["v_atc_request", "emote_wave"];
    let on_foot = json!({ "actor": { "vitals": { "heart_rate": 70 } } });
    let rig = Rig::start_with(Some(vec![on_foot; 50]), &actions).await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    p.until(|m| m["type"] == "values" && m["inShip"] == false)
        .await;
    let press = |id: u32, widget: &str| json!({ "id": id, "type": "widget.press", "widget": widget, "look": "push-round", "press": "push" });
    let atc = p.call(2, press(2, "v_atc_request")).await;
    assert_eq!(
        (&atc["ok"], &atc["status"]),
        (&json!(false), &json!("not-in-vehicle")),
        "{atc}"
    );
    let wave = p.call(3, press(3, "emote_wave")).await;
    assert_eq!(wave["ok"], true, "{wave}");
    assert_eq!(rig.triggers(), ["emote_wave"]);

    let rig = Rig::start_with(None, &actions).await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    p.until(|m| m["type"] == "values" && m["inShip"] == true)
        .await;
    let atc = p.call(2, press(2, "v_atc_request")).await;
    assert_eq!(atc["ok"], true, "{atc}");
    assert_eq!(rig.triggers(), ["v_atc_request"]);
}

/// The bus's setMode is a seat press, refused on foot as the bus's press and set are.
#[tokio::test]
async fn a_bus_set_mode_is_refused_on_foot() {
    let on_foot = json!({ "actor": { "vitals": { "heart_rate": 70 } } });
    let rig = Rig::start_with(Some(vec![on_foot; 50]), &["v_master_mode_set_nav"]).await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    p.until(|m| m["type"] == "values" && m["inShip"] == false)
        .await;
    let mut bus = rig.bus().await;
    send(
        &mut bus,
        &json!({ "type": "hello", "token": rig.bus_token(), "version": 1, "client": "t" }),
    )
    .await;
    assert_eq!(next(&mut bus).await.unwrap()["type"], "welcome");
    let call = json!({ "type": "call", "id": 1, "call": { "op": "setMode", "to": "NAV" } });
    send(&mut bus, &call).await;
    let result = loop {
        let m = next(&mut bus).await.unwrap();
        if m["type"] == "result" && m["id"] == 1 {
            break m["result"].clone();
        }
    };
    assert_eq!(result["status"], "not-in-vehicle", "{result}");
    assert!(
        result["message"]
            .as_str()
            .is_some_and(|m| m.starts_with("Only in a ship's seat")),
        "{result}"
    );
    assert!(rig.triggers().is_empty());
}

// ------------------------------------------------------------------ press types (plan 1e)

async fn put_and_reload(rig: &Rig, name: &str, file: &Value) {
    put_widgets(rig, name, file);
    let auth = format!("Authorization: Bearer {}\r\n", rig.service.token().as_str());
    let (status, body) = http(rig, "POST", "/api/widgets/reload", &auth).await;
    assert_eq!(status, 200);
    let model: Value = serde_json::from_str(&body).unwrap();
    let mine: Vec<&Value> = model["format3"]["report"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["level"] == "refused" && f["file"].as_str().unwrap().contains(name))
        .collect();
    assert!(mine.is_empty(), "{mine:?}");
}

/// A control's last press, as every page is sent it with the values.
async fn last_press(p: &mut Page, key: &str, state: Value) -> Value {
    let values = p
        .until(|m| m["type"] == "values" && m["presses"][key] == state)
        .await;
    values["presses"][key].clone()
}

/// A press on a widget's type choice and state; the values seen before it are dropped, so a
/// later wait reads what came after.
async fn press_look(p: &mut Page, id: u32, widget: &str, look: &str, state: &str) -> Value {
    p.seen.clear();
    let press = json!({ "type": "widget.press", "widget": widget, "look": look, "state": state });
    p.call(id, press).await
}

#[tokio::test]
async fn a_single_press_on_request_atc_fires() {
    let rig = Rig::start_with(None, &["v_atc_request"]).await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    for (id, look) in [(2, "push-round"), (3, "push-square-atc")] {
        let answer = press_look(&mut p, id, "v_atc_request", look, "pressed").await;
        assert_eq!(answer["ok"], true, "{look}: {answer}");
    }
    assert_eq!(rig.triggers(), ["v_atc_request", "v_atc_request"]);
}

#[tokio::test]
async fn a_latch_on_an_action_the_game_never_reports_goes_round_from_its_last_press() {
    let actions = ["v_ifcs_command_on", "v_ifcs_command_off"];
    let rig = Rig::start_with(None, &actions).await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    let press_id = "v_ifcs_command_toggle|latch|main";
    let mut shown = Vec::new();
    for id in 2..5 {
        let answer = press_look(&mut p, id, "v_ifcs_command_toggle", "latch", "next").await;
        assert_eq!(answer["ok"], true, "{answer}");
        let values = p
            .until(|m| m["type"] == "values" && m["presses"][press_id].is_string())
            .await;
        shown.push(values["presses"][press_id].as_str().unwrap().to_owned());
        p.seen.clear();
    }
    assert_eq!(
        rig.triggers(),
        [
            "v_ifcs_command_on",
            "v_ifcs_command_off",
            "v_ifcs_command_on"
        ]
    );
    assert_ne!(shown[0], shown[1], "{shown:?}");
    assert_eq!(shown[0], shown[2], "{shown:?}");
}

#[tokio::test]
async fn a_nav_guns_rocker_fires_each_side_shows_the_last_press_and_its_board_saves() {
    let rig = Rig::start_with(None, &["v_master_mode_set_nav", "v_set_guns_mode"]).await;
    put_and_reload(&rig, "nav-guns", &nav_guns()).await;
    let mut p = rig.portal("dash").await;
    let model = p.call(1, json!({ "type": "widgets.get" })).await;
    assert!(
        model["format3"]["widgets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["id"] == "nav-guns")
    );
    let placed = json!([{ "id": "ng", "kind": "widget", "widget": "nav-guns", "look": "rocker",
                          "x": 0, "y": 0, "w": 2, "h": 2 }]);
    let saved = p
        .call(2, json!({ "type": "dash.saveTab", "tab": { "id": "ng", "name": "NG", "rows": 14, "widgets": placed } }))
        .await;
    assert_eq!(saved, json!([]), "a warning, never a refusal");
    p.call(3, json!({ "type": "dash.get" })).await;
    for (id, side) in [(4, "left"), (5, "right")] {
        let answer = press_look(&mut p, id, "nav-guns", "rocker", side).await;
        assert_eq!(answer["ok"], true, "{side}: {answer}");
        last_press(&mut p, "nav-guns|rocker|main", json!(side)).await;
    }
    assert_eq!(rig.triggers(), ["v_master_mode_set_nav", "v_set_guns_mode"]);
}

/// A hold-to-press button held down while Reload runs sends nothing: the press would otherwise
/// be timed under the old widgets and resolved under the new ones. A hold started after the
/// reload sends as usual, on a plain action press and on a widget look's press alike.
#[tokio::test]
async fn a_hold_that_spans_a_widget_reload_sends_nothing() {
    let rig = Rig::start().await;
    let mut p = rig.portal("dash").await;
    let mut other = rig.portal("editor").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    let action = json!({ "type": "press", "action": "v_power_set_off", "confirmed": true });
    let look = json!({ "type": "widget.press", "widget": "v_power_set_off",
        "look": "push-round", "state": "pressed", "confirmed": true });
    let mut id = 10;
    let mut sent = Vec::new();
    for press in [&action, &look] {
        id += 10;
        p.call(
            id,
            json!({ "type": "hold.start", "action": "v_power_set_off" }),
        )
        .await;
        other
            .call(id + 1, json!({ "type": "widgets.reload" }))
            .await;
        tokio::time::sleep(Duration::from_millis(1600)).await;
        let spanned = p.call(id + 2, press.clone()).await;
        assert_eq!(spanned["ok"], false, "{press}: {spanned}");
        assert_eq!(rig.triggers(), sent, "{press}");

        p.call(
            id + 3,
            json!({ "type": "hold.start", "action": "v_power_set_off" }),
        )
        .await;
        tokio::time::sleep(Duration::from_millis(1600)).await;
        let held = p.call(id + 4, press.clone()).await;
        assert_eq!(held["ok"], true, "{press}: {held}");
        sent.push("v_power_set_off".to_owned());
        assert_eq!(rig.triggers(), sent, "{press}");
    }
}

/// A player's own data in their actions.json reads live, as their catalog files did: a value they
/// add, and a shipped path they mend after a game patch (decision E), which shows its mark. Both
/// through the values push and in widgets3.get.
#[tokio::test]
async fn a_players_added_value_and_mended_path_read_live_through_the_service_and_widgets3() {
    let frame = json!({ "vehicle": { "state": {
        "name": "Test ship",
        "cabin": { "temperature": 21.5 },
        "flight": { "instruments": { "airspeed": 99 } },
    } } });
    let rig = Rig::start_full(Some(vec![frame; 50])).await;
    std::fs::write(
        rig.dir.path().join("actions.json"),
        r#"{ "format": 3, "data": {
            "ship.cabin_temp": { "label": "Cabin temp", "short": "CAB", "kind": "number",
                "dataKind": "number", "path": "vehicle.state.cabin.temperature", "unit": "C",
                "inSeat": true, "category": "Ship" },
            "ship.speed": { "path": "vehicle.state.flight.instruments.airspeed" } } }"#,
    )
    .unwrap();
    let loaded = rig.service.widgets().reload().await;
    assert_eq!(loaded.errors, [], "nothing in the player's file is refused");
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    let values = p
        .until(|m| m["type"] == "values" && m["values"]["ship.cabin_temp"]["freshness"] == "fresh")
        .await;
    let cabin = &values["values"]["ship.cabin_temp"];
    assert!(cabin["text"].as_str().unwrap().contains("21.5"), "{cabin}");
    let speed = &values["values"]["ship.speed"];
    assert_eq!(speed["text"], "99.0 m/s", "the mended path is read");
    assert_eq!(speed["override"], true, "and shows its mark");

    let v3 = p.call(2, json!({ "type": "widgets3.get" })).await;
    let generated = v3["generated"].as_array().unwrap();
    assert!(
        generated.iter().any(|g| g[0] == "ship.cabin_temp"),
        "the added value is a widget"
    );
    let marks = v3["overrides"].as_array().unwrap();
    assert!(
        marks.iter().any(|m| m["id"] == "ship.speed"
            && m["repaired"] == true
            && m["file"] == "actions.json"),
        "{marks:?}"
    );
    let tile = p
        .call(
            3,
            json!({ "type": "widget3.model", "widget": "ship.cabin_temp" }),
        )
        .await;
    assert_eq!(tile["data"], "ship.cabin_temp");
}

/// A value and a switch with one id read and press by their own inSeat, as in format 2: the
/// gimbals-locked reading is not the seat's, its actions are. On foot the reading shows and the
/// press, and a bezel's set, are refused; in a seat both work.
#[tokio::test]
async fn the_gimbals_locked_reading_shows_on_foot_and_its_press_needs_the_seat() {
    let actions = [
        "v_weapon_gimbals_state_toggle",
        "v_weapon_gimbals_state_set_locked",
        "v_weapon_gimbals_state_set_unlocked",
    ];
    for seated in [false, true] {
        let mut frame = json!({
            "actor": { "state": { "health": 1.0 } },
            "weapons": { "settings": { "gimbals_locked": true } },
        });
        if seated {
            frame["vehicle"] = json!({ "state": { "name": "Test ship" } });
        }
        let rig = Rig::start_with(Some(vec![frame; 50]), &actions).await;
        let mut p = rig.portal("dash").await;
        p.call(1, json!({ "type": "dash.get" })).await;
        let values = p
            .until(|m| {
                m["type"] == "values" && m["values"]["weapons.gimbals_locked"]["text"] == "ON"
            })
            .await;
        assert_eq!(values["outOfSeat"], !seated, "{values}");
        let press = json!({ "id": 2, "type": "widget.press", "widget": "weapons.gimbals_locked",
            "look": "push", "press": "push" });
        let answer = p.call(2, press).await;
        assert_eq!(answer["ok"], seated, "seated {seated}: {answer}");
        let set = json!({ "type": "set", "toggle": "weapons.gimbals_locked", "to": "off" });
        let bezel = p.call(3, set).await;
        assert_eq!(
            bezel["ok"], seated,
            "a bezel's set, seated {seated}: {bezel}"
        );
        if !seated {
            assert_eq!(answer["status"], "not-in-vehicle", "{answer}");
            assert_eq!(bezel["status"], "not-in-vehicle", "{bezel}");
        }
        let sent = if seated {
            vec!["v_weapon_gimbals_state_set_unlocked"; 2]
        } else {
            Vec::new()
        };
        assert_eq!(rig.triggers(), sent, "seated {seated}");
    }
}

/// Debug logging, through the service: nothing is written while the setting is off; while on, a
/// press writes what was sent and the game's reply, and a press Hardpoint refuses (out of the
/// seat, a hold let go early) writes the reason, all to hardpoint-debug.log.
#[tokio::test]
async fn debug_logging_writes_sends_replies_and_refusals_to_the_file_only_while_on() {
    let file = |rig: &Rig| {
        std::fs::read_to_string(rig.dir.path().join("hardpoint-debug.log")).unwrap_or_default()
    };
    let rig = Rig::start_with(None, &["v_master_mode_set_scm"]).await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    press_look(&mut p, 2, "master_mode", "rocker", "right").await;
    assert_eq!(rig.triggers(), ["v_master_mode_set_scm"]);
    assert_eq!(
        file(&rig),
        "",
        "nothing is written while the setting is off"
    );

    let on = p.call(3, json!({ "type": "debug.set", "on": true })).await;
    assert_eq!(on["on"], true);
    assert_eq!(
        p.call(4, json!({ "type": "debug.get" })).await,
        json!({ "on": true })
    );
    press_look(&mut p, 5, "master_mode", "rocker", "right").await;
    let log = file(&rig);
    let line = |words: &str| {
        log.lines()
            .find(|l| l.contains(words))
            .unwrap_or_else(|| panic!("no line with {words}:\n{log}"))
            .to_owned()
    };
    assert!(
        line(" sent [")
            .ends_with("sent [master_mode, type rocker, state right] v_master_mode_set_scm")
    );
    assert!(line(" reply [").ends_with("v_master_mode_set_scm: ok"));
    p.call(
        6,
        json!({ "type": "hold.start", "action": "v_self_destruct" }),
    )
    .await;
    p.call(
        7,
        json!({ "type": "hold.end", "action": "v_self_destruct", "widget": "x" }),
    )
    .await;
    let log = file(&rig);
    assert!(
        log.contains("refused [x] v_self_destruct: let go before the hold filled"),
        "{log}"
    );

    // Out of the seat the service refuses a seat press, and says so.
    let on_foot = json!({ "actor": { "vitals": { "heart_rate": 70 } } });
    let rig = Rig::start_with(Some(vec![on_foot; 50]), &["v_atc_request"]).await;
    let mut p = rig.portal("dash").await;
    p.call(1, json!({ "type": "dash.get" })).await;
    p.until(|m| m["type"] == "values" && m["inShip"] == false)
        .await;
    p.call(2, json!({ "type": "debug.set", "on": true })).await;
    press_look(&mut p, 3, "v_atc_request", "push-round", "pressed").await;
    let log = file(&rig);
    assert!(
        log.lines().any(|l| l
            .contains(" refused [v_atc_request, type push-round, state pressed] not-in-vehicle")),
        "{log}"
    );
    assert!(!log.contains(" sent ["), "nothing was sent: {log}");
}
