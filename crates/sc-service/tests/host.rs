//! Peer-to-peer hosting against a real socket on loopback: the host hub with raw members that
//! speak the wire protocol themselves, so a test can choose the source address, leave out the
//! TLS binding, send any card and watch every message that comes back.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use fleet_proto::card::{
    CARD_SCHEMA, Extra, ExtraValue, Extras, FieldValue, Fields, MAX_EXTRAS, Sharing, Tone,
};
use fleet_proto::crew::{CrewPart, CrewSecret};
use fleet_proto::hello::capability;
use fleet_proto::identity::ClientHandshake;
use fleet_proto::{Card, Hello, Identity, Message, Nonce, PublicKey, RefusalCode, Subscription};
use sc_service::fleet::bans::{BANS_FILE, BanStore};
use sc_service::fleet::host::{FleetHost, Limits};
use sc_service::fleet::{FleetHub, FleetViewStore, tls_binding};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf, split};
use tokio::net::{TcpSocket, TcpStream};
use tokio_rustls::client::TlsStream;

const LOOP: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
const OTHER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 2));
const WAIT: Duration = Duration::from_secs(5);

fn now_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

struct Host {
    host: Arc<FleetHost>,
    hub: Arc<FleetHub>,
    identity: Identity,
    port: u16,
    dir: tempfile::TempDir,
}

impl Host {
    async fn start(limits: Limits) -> Self {
        Self::start_in(
            tempfile::tempdir().unwrap(),
            limits,
            Identity::generate().unwrap(),
        )
        .await
    }

    async fn start_in(dir: tempfile::TempDir, limits: Limits, identity: Identity) -> Self {
        let hub = Arc::new(FleetHub::new(
            Arc::new(FleetViewStore::new(None)),
            identity.public(),
        ));
        let host = FleetHost::new(
            &identity,
            BanStore::new(Some(dir.path().join(BANS_FILE))),
            Arc::clone(&hub),
            LOOP,
            limits,
            Some(dir.path().join("app-settings.json")),
        );
        let port = host.start(0, "Host").await.unwrap();
        Self {
            host,
            hub,
            identity,
            port,
            dir,
        }
    }

    fn addr(&self) -> SocketAddr {
        SocketAddr::new(LOOP, self.port)
    }

    fn code(&self) -> String {
        self.host.code().unwrap()
    }

    async fn join(&self, handle: &str) -> Raw {
        let (raw, answer) = Raw::join_as(
            self,
            Identity::generate().unwrap(),
            LOOP,
            Some(&self.code()),
            handle,
        )
        .await;
        assert!(matches!(answer, Message::Joined { .. }), "{answer:?}");
        raw
    }

    async fn until(&self, what: &str, ok: impl Fn(&Self) -> bool) {
        let end = tokio::time::Instant::now() + WAIT;
        while !ok(self) {
            assert!(tokio::time::Instant::now() < end, "timed out: {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

struct Raw {
    identity: Identity,
    /// The capabilities the host's welcome gave.
    welcome: Vec<String>,
    reader: BufReader<ReadHalf<TlsStream<TcpStream>>>,
    writer: WriteHalf<TlsStream<TcpStream>>,
}

fn card(member: &str, fields: &[&'static str]) -> Card {
    Card {
        schema: CARD_SCHEMA,
        member: member.to_owned(),
        handle: "anything".to_owned(),
        sharing: Sharing {
            ship: true,
            ..Sharing::default()
        },
        state: None,
        fields: Fields(
            fields
                .iter()
                .map(|f| (*f, FieldValue::text("x", Tone::Ok)))
                .collect(),
        ),
        source: None,
        extra: Default::default(),
    }
}

impl Raw {
    /// TLS from `from`, the hello (with or without `tls-binding`), and the proof. `Err` is the
    /// host's refusal, or `None` when it closed.
    #[allow(clippy::result_large_err)]
    async fn connect(
        addr: SocketAddr,
        from: IpAddr,
        identity: Identity,
        server: PublicKey,
        bind: bool,
    ) -> Result<Self, Option<Message>> {
        let extra: &[&str] = if bind {
            &[capability::TLS_BINDING]
        } else {
            &[]
        };
        Self::connect_with(addr, from, identity, server, extra).await
    }

    /// As [`Self::connect`], offering `extra` beyond cards, subscribe and join.
    #[allow(clippy::result_large_err)]
    async fn connect_with(
        addr: SocketAddr,
        from: IpAddr,
        identity: Identity,
        server: PublicKey,
        extra: &[&str],
    ) -> Result<Self, Option<Message>> {
        let socket = TcpSocket::new_v4().unwrap();
        socket.bind(SocketAddr::new(from, 0)).unwrap();
        let tcp = socket.connect(addr).await.unwrap();
        let config = sc_service::tls::client_config().unwrap();
        let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
        let tls = tokio_rustls::TlsConnector::from(config)
            .connect(name, tcp)
            .await
            .map_err(|_| None)?;
        let binding = tls_binding(tls.get_ref().1).unwrap();
        let (r, w) = split(tls);
        let mut raw = Self {
            identity,
            welcome: vec![],
            reader: BufReader::new(r),
            writer: w,
        };
        let mut caps = vec![capability::CARDS, capability::SUBSCRIBE, capability::JOIN];
        caps.extend_from_slice(extra);
        let nonce = Nonce::random().unwrap();
        raw.send(&Message::ClientHello {
            hello: Hello::new("raw", &caps),
            key: raw.identity.public(),
            nonce,
        })
        .await;
        let (key, challenge, proof) = match raw.next().await {
            Some(Message::ServerHello {
                key,
                challenge,
                proof,
                ..
            }) => (key, challenge, proof),
            other => return Err(other),
        };
        let answer = ClientHandshake {
            identity: &raw.identity,
            nonce,
            pinned: Some(server),
            binding: Some(binding),
        }
        .answer(&key, &challenge, &proof, now_ms())
        .unwrap();
        raw.send(&Message::ClientProof { proof: answer }).await;
        match raw.next().await {
            Some(Message::Welcome { capabilities, .. }) => {
                raw.welcome = capabilities;
                Ok(raw)
            }
            other => Err(other),
        }
    }

    async fn join_as(
        host: &Host,
        identity: Identity,
        from: IpAddr,
        code: Option<&str>,
        handle: &str,
    ) -> (Self, Message) {
        let mut raw = Self::connect(host.addr(), from, identity, host.identity.public(), true)
            .await
            .unwrap();
        raw.send(&Message::Join {
            code: code.map(str::to_owned),
            handle: handle.to_owned(),
        })
        .await;
        let answer = raw.next().await.expect("an answer to join");
        (raw, answer)
    }

    fn member(&self) -> String {
        self.identity.public().to_string()
    }

    async fn send(&mut self, m: &Message) {
        self.writer.write_all(&m.encode()).await.unwrap();
        self.writer.flush().await.unwrap();
    }

    /// The next message, or `None` when the host closed or nothing came within [`WAIT`].
    async fn next(&mut self) -> Option<Message> {
        let mut line = Vec::new();
        match tokio::time::timeout(WAIT, self.reader.read_until(b'\n', &mut line)).await {
            Ok(Ok(n)) if n > 0 => Message::decode(&line).ok(),
            _ => None,
        }
    }

    /// Reads until a message `pick` takes, or `None`.
    async fn until<T>(&mut self, mut pick: impl FnMut(Message) -> Option<T>) -> Option<T> {
        while let Some(m) = self.next().await {
            if let Some(t) = pick(m) {
                return Some(t);
            }
        }
        None
    }

    /// The next card from `member`.
    async fn card_from(&mut self, member: &str) -> Option<Card> {
        self.until(|m| match m {
            Message::Card { card } if card.member == member => Some(card),
            _ => None,
        })
        .await
    }

    /// The refusal the host closes with.
    async fn refusal(&mut self) -> Option<RefusalCode> {
        self.until(|m| match m {
            Message::Refused { code, .. } => Some(code),
            _ => None,
        })
        .await
        .flatten()
    }
}

fn refusal_code(m: &Message) -> Option<RefusalCode> {
    match m {
        Message::Refused { code, .. } => *code,
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn three_members_join_see_each_other_and_get_no_roles_or_structure() {
    let host = Host::start(Limits::default()).await;
    let mut a = host.join("Lark").await;
    let mut b = host.join("Rook").await;
    let mut c = host.join("Wren").await;
    host.until("four members", |h| h.host.member_count() == 4)
        .await;

    for sender in [&mut a, &mut b, &mut c] {
        let me = sender.member();
        sender
            .send(&Message::Card {
                card: card(&me, &["ship.hull"]),
            })
            .await;
    }
    let (ma, mb, mc) = (a.member(), b.member(), c.member());
    for (viewer, others) in [
        (&mut a, [&mb, &mc]),
        (&mut b, [&ma, &mc]),
        (&mut c, [&ma, &mb]),
    ] {
        let mut seen = std::collections::HashSet::new();
        viewer
            .until(|m| {
                if let Message::Card { card } = m {
                    assert_ne!(card.handle, "anything", "the host rewrites the handle");
                    seen.insert(card.member);
                }
                others.iter().all(|o| seen.contains(*o)).then_some(())
            })
            .await
            .expect("a card from each other member");
    }

    // A roster with handles and keys, no roles, no units, no structure.
    let mut d = host.join("Kite").await;
    let mut saw_structure = false;
    let roster = d
        .until(|m| match m {
            Message::Roster { you, members } => Some((you, members)),
            Message::Structure { .. } => {
                saw_structure = true;
                None
            }
            _ => None,
        })
        .await
        .unwrap();
    assert!(roster.0.is_empty());
    assert_eq!(roster.1.len(), 5);
    assert!(
        roster
            .1
            .iter()
            .all(|e| e.role.is_none() && e.unit.is_none())
    );
    assert!(!saw_structure);
    // The host is admiral and seated in the tree kept in memory.
    let tree = host.host.tree().unwrap();
    let me = host.identity.public().to_string();
    assert_eq!(tree.admiral.as_deref(), Some(me.as_str()));
    assert!(tree.seat_of(&me).is_some());
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hello_without_the_tls_binding_is_refused() {
    let host = Host::start(Limits::default()).await;
    let refused = Raw::connect(
        host.addr(),
        LOOP,
        Identity::generate().unwrap(),
        host.identity.public(),
        false,
    )
    .await
    .err()
    .flatten();
    assert!(
        matches!(refused, Some(Message::Refused { .. })),
        "{refused:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codes_rotation_and_rejoin_by_key() {
    let host = Host::start(Limits::default()).await;
    let (_, wrong) = Raw::join_as(
        &host,
        Identity::generate().unwrap(),
        LOOP,
        Some("AAAA-BBBB-CCCC-DDDD"),
        "X",
    )
    .await;
    assert_eq!(refusal_code(&wrong), Some(RefusalCode::BadCode));

    let lark = Identity::generate().unwrap();
    let seed = lark.seed();
    let (mut a, joined) = Raw::join_as(&host, lark, LOOP, Some(&host.code()), "Lark").await;
    assert!(matches!(joined, Message::Joined { .. }));
    let old = host.code();
    let new = host.host.rotate().unwrap();
    assert_ne!(old, new);
    assert_eq!(new.len(), 19);

    let (_, stale) =
        Raw::join_as(&host, Identity::generate().unwrap(), LOOP, Some(&old), "Y").await;
    assert_eq!(refusal_code(&stale), Some(RefusalCode::BadCode));
    // Still connected: a card from a new member reaches the one joined before the rotation.
    let mut b = host.join("Rook").await;
    let mb = b.member();
    b.send(&Message::Card {
        card: card(&mb, &["ship.hull"]),
    })
    .await;
    assert!(a.card_from(&mb).await.is_some());

    // A drop, then a rejoin by key with no code, after the rotation.
    drop(a);
    host.until("lark dropped", |h| {
        h.host.view().members.iter().filter(|m| m.connected).count() == 1
    })
    .await;
    let (_, again) = Raw::join_as(&host, Identity::from_seed(seed), LOOP, None, "Lark").await;
    assert!(matches!(again, Message::Joined { .. }), "{again:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kick_bans_the_key_and_kills_the_code_while_others_stay() {
    let dir = tempfile::tempdir().unwrap();
    let hid = Identity::generate().unwrap();
    let hseed = hid.seed();
    let host = Host::start_in(dir, Limits::default(), hid).await;
    let bad = Identity::generate().unwrap();
    let bad_seed = bad.seed();
    let (mut a, _) = Raw::join_as(&host, bad, LOOP, Some(&host.code()), "Griefer").await;
    let mut b = host.join("Rook").await;
    let before = host.code();
    host.host.kick(&a.member()).unwrap();
    assert_eq!(a.refusal().await, Some(RefusalCode::Banned));
    assert_ne!(host.code(), before, "kick replaces the code");
    assert_eq!(host.host.bans().len(), 1);
    assert_eq!(host.host.bans()[0].handle, "Griefer");

    // Rook stays and still gets cards.
    let mut c = host.join("Wren").await;
    let mc = c.member();
    c.send(&Message::Card {
        card: card(&mc, &["ship.hull"]),
    })
    .await;
    assert!(b.card_from(&mc).await.is_some());

    // The banned key holding the current, valid code.
    let (_, banned) = Raw::join_as(
        &host,
        Identity::from_seed(bad_seed),
        LOOP,
        Some(&host.code()),
        "Griefer",
    )
    .await;
    assert_eq!(refusal_code(&banned), Some(RefusalCode::Banned));

    // The ban outlives the host: a new session reads it from the file.
    let Host { host: h, dir, .. } = host;
    h.stop().await;
    let host = Host::start_in(dir, Limits::default(), Identity::from_seed(hseed)).await;
    let (_, still) = Raw::join_as(
        &host,
        Identity::from_seed(bad_seed),
        LOOP,
        Some(&host.code()),
        "Griefer",
    )
    .await;
    assert_eq!(refusal_code(&still), Some(RefusalCode::Banned));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(host.dir.path().join(BANS_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
    }
    let key = Identity::from_seed(bad_seed).public().to_string();
    host.host.lift(&key).unwrap();
    let (_, back) = Raw::join_as(
        &host,
        Identity::from_seed(bad_seed),
        LOOP,
        Some(&host.code()),
        "Griefer",
    )
    .await;
    assert!(matches!(back, Message::Joined { .. }), "{back:?}");
    assert!(host.host.kick(&host.identity.public().to_string()).is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remove_drops_a_member_who_may_join_again_with_the_current_code() {
    let host = Host::start(Limits::default()).await;
    let id = Identity::generate().unwrap();
    let seed = id.seed();
    let (mut a, _) = Raw::join_as(&host, id, LOOP, Some(&host.code()), "Laggy").await;
    let code = host.code();
    host.host.remove(&a.member()).unwrap();
    assert_eq!(a.refusal().await, Some(RefusalCode::Kicked));
    assert_eq!(host.code(), code, "remove keeps the code");
    assert!(host.host.bans().is_empty());
    assert_eq!(host.host.member_count(), 1);
    // Forgotten: not by key.
    let (_, by_key) = Raw::join_as(&host, Identity::from_seed(seed), LOOP, None, "Laggy").await;
    assert_eq!(refusal_code(&by_key), Some(RefusalCode::SessionEnded));
    let (_, again) =
        Raw::join_as(&host, Identity::from_seed(seed), LOOP, Some(&code), "Laggy").await;
    assert!(matches!(again, Message::Joined { .. }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_card_for_another_member_id_is_not_relayed() {
    let host = Host::start(Limits::default()).await;
    let mut a = host.join("Lark").await;
    let mut b = host.join("Rook").await;
    let mb = b.member();
    let other = Identity::generate().unwrap().public().to_string();
    a.send(&Message::Card {
        card: card(&other, &["ship.hull"]),
    })
    .await;
    a.send(&Message::Card {
        card: card(&mb, &["ship.hull"]),
    })
    .await;
    let ma = a.member();
    a.send(&Message::Card {
        card: card(&ma, &["ship.fuel"]),
    })
    .await;
    let first = b
        .until(|m| match m {
            Message::Card { card } => Some(card),
            _ => None,
        })
        .await
        .unwrap();
    assert_eq!(first.member, ma, "only the card in a's own name");
    assert!(first.fields.get("ship.fuel").is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_code_flood_from_one_address_does_not_stop_another() {
    let host = Host::start(Limits::default()).await;
    for _ in 0..10 {
        let (_, m) = Raw::join_as(
            &host,
            Identity::generate().unwrap(),
            OTHER,
            Some("AAAA-BBBB-CCCC-DDDD"),
            "F",
        )
        .await;
        assert_eq!(refusal_code(&m), Some(RefusalCode::BadCode));
    }
    // Past the limit even the right code is refused from that address...
    let (_, blocked) = Raw::join_as(
        &host,
        Identity::generate().unwrap(),
        OTHER,
        Some(&host.code()),
        "F",
    )
    .await;
    match &blocked {
        Message::Refused { code, reason } => {
            assert_eq!(*code, Some(RefusalCode::BadCode));
            assert!(reason.contains("Too many"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
    // ...while another address joins.
    host.join("Lark").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rejoin_after_a_host_restart_is_told_the_session_ended() {
    let dir = tempfile::tempdir().unwrap();
    let hid = Identity::generate().unwrap();
    let hseed = hid.seed();
    let host = Host::start_in(dir, Limits::default(), hid).await;
    let id = Identity::generate().unwrap();
    let seed = id.seed();
    let (mut a, _) = Raw::join_as(&host, id, LOOP, Some(&host.code()), "Lark").await;
    let old = host.code();
    let Host { host: h, dir, .. } = host;
    h.stop().await;
    let bye = a
        .until(|m| matches!(m, Message::Bye { .. }).then_some(()))
        .await;
    assert!(bye.is_some(), "members are told the host stopped");
    let host = Host::start_in(dir, Limits::default(), Identity::from_seed(hseed)).await;
    assert_ne!(host.code(), old);
    let (_, ended) = Raw::join_as(&host, Identity::from_seed(seed), LOOP, None, "Lark").await;
    assert_eq!(refusal_code(&ended), Some(RefusalCode::SessionEnded));
    assert_ne!(
        RefusalCode::SessionEnded.hint(),
        RefusalCode::BadCode.hint()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn duplicate_handles_get_a_suffix() {
    let host = Host::start(Limits::default()).await;
    let mut handles = vec![];
    for wanted in ["Lark", "lark", "LARK", "Host"] {
        let (_, joined) = Raw::join_as(
            &host,
            Identity::generate().unwrap(),
            LOOP,
            Some(&host.code()),
            wanted,
        )
        .await;
        let Message::Joined { handle, .. } = joined else {
            panic!("{joined:?}")
        };
        handles.push(handle);
    }
    assert_eq!(handles, ["Lark", "lark-2", "LARK-3", "Host-2"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_loopback_self_join_counts_as_a_member_and_is_never_limited() {
    let limits = Limits {
        max_members: 3,
        max_failures: 1,
        ..Limits::default()
    };
    let host = Host::start(limits).await;
    // Block loopback for codes: one failure is the limit here.
    let (_, wrong) = Raw::join_as(
        &host,
        Identity::generate().unwrap(),
        LOOP,
        Some("AAAA-BBBB-CCCC-DDDD"),
        "F",
    )
    .await;
    assert_eq!(refusal_code(&wrong), Some(RefusalCode::BadCode));
    // The host's own key over loopback still joins, with a wrong code even.
    let own = Identity::from_seed(host.identity.seed());
    let (_, me) = Raw::join_as(&host, own, LOOP, Some("WRONG"), "Host").await;
    assert!(matches!(me, Message::Joined { .. }), "{me:?}");
    // The host counts: host and two members fill three places.
    for _ in 0..2 {
        let (_, j) = Raw::join_as(
            &host,
            Identity::generate().unwrap(),
            OTHER,
            Some(&host.code()),
            "M",
        )
        .await;
        assert!(matches!(j, Message::Joined { .. }), "{j:?}");
    }
    let (_, full) = Raw::join_as(
        &host,
        Identity::generate().unwrap(),
        OTHER,
        Some(&host.code()),
        "M",
    )
    .await;
    assert_eq!(refusal_code(&full), Some(RefusalCode::Full));
    let own = Identity::from_seed(host.identity.seed());
    let (_, again) = Raw::join_as(&host, own, LOOP, None, "Host").await;
    assert!(matches!(again, Message::Joined { .. }), "{again:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn senders_are_asked_for_what_their_viewers_want_and_viewers_get_only_that() {
    let host = Host::start(Limits::default()).await;
    let mut viewer = host.join("Lark").await;
    let mut sender = host.join("Rook").await;
    viewer
        .send(&Message::Subscribe {
            subscription: Subscription::of(["ship.hull"]),
        })
        .await;
    let asked = sender
        .until(|m| match m {
            Message::Subscribe { subscription } if subscription.fields.len() == 1 => {
                Some(subscription)
            }
            _ => None,
        })
        .await
        .unwrap();
    assert!(asked.wants("ship.hull"));
    let ms = sender.member();
    sender
        .send(&Message::Card {
            card: card(&ms, &["ship.hull", "ship.fuel"]),
        })
        .await;
    let got = viewer.card_from(&ms).await.unwrap();
    assert_eq!(got.fields.ids().collect::<Vec<_>>(), ["ship.hull"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn slow_and_silent_connections_are_capped_and_timed_out() {
    let limits = Limits {
        handshake: Duration::from_millis(400),
        join: Duration::from_millis(800),
        max_pending: 2,
        ..Limits::default()
    };
    let host = Host::start(limits).await;
    let mut idle = vec![];
    for _ in 0..2 {
        idle.push(TcpStream::connect(host.addr()).await.unwrap());
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    // A third, over the cap, is closed at once.
    let mut third = TcpStream::connect(host.addr()).await.unwrap();
    let mut byte = [0u8; 1];
    let n = tokio::time::timeout(
        Duration::from_millis(300),
        tokio::io::AsyncReadExt::read(&mut third, &mut byte),
    )
    .await
    .expect("closed before the handshake timeout")
    .unwrap_or(0);
    assert_eq!(n, 0);
    // The silent two are dropped after the handshake limit, and a member joins again.
    for mut s in idle {
        let n = tokio::time::timeout(
            Duration::from_secs(2),
            tokio::io::AsyncReadExt::read(&mut s, &mut byte),
        )
        .await
        .expect("dropped after the handshake limit")
        .unwrap_or(0);
        assert_eq!(n, 0);
    }
    // Welcomed but no join: dropped after the join limit.
    let mut quiet = Raw::connect(
        host.addr(),
        LOOP,
        Identity::generate().unwrap(),
        host.identity.public(),
        true,
    )
    .await
    .unwrap();
    assert!(quiet.next().await.is_none());
    host.join("Lark").await;
    let _ = &host.hub;
}

/// A member on fleet-proto 0.5.0: offers `crew`, and announces its crew key once joined.
struct CrewMember {
    raw: Raw,
    event: String,
    secret: CrewSecret,
}

impl Host {
    async fn join_crew(&self, handle: &str) -> CrewMember {
        let mut raw = Raw::connect_with(
            self.addr(),
            LOOP,
            Identity::generate().unwrap(),
            self.identity.public(),
            &[capability::TLS_BINDING, capability::CREW],
        )
        .await
        .unwrap();
        raw.send(&Message::Join {
            code: Some(self.code()),
            handle: handle.to_owned(),
        })
        .await;
        let Some(Message::Joined { event, .. }) = raw.next().await else {
            panic!("not joined");
        };
        let secret = CrewSecret::generate().unwrap();
        raw.send(&Message::CrewKey(secret.announce(&raw.identity, &event)))
            .await;
        CrewMember { raw, event, secret }
    }
}

impl CrewMember {
    /// Reads until the roster lists `count` members, each of `members` with a crew key.
    async fn until_crew(
        &mut self,
        count: usize,
        members: &[String],
    ) -> Vec<fleet_proto::RosterEntry> {
        self.raw
            .until(|m| match m {
                Message::Roster { members: list, .. }
                    if list.len() == count
                        && members
                            .iter()
                            .all(|id| list.iter().any(|e| &e.member == id && e.crew.is_some())) =>
                {
                    Some(list)
                }
                _ => None,
            })
            .await
            .expect("a roster with the crew keys")
    }
}

/// Everything up to the next card from `member`, which comes after any crew line sent before it.
async fn crew_before_card(raw: &mut Raw, member: &str) -> Vec<CrewPart> {
    let mut crew = vec![];
    raw.until(|m| match m {
        Message::Crew(part) => {
            crew.push(part);
            None
        }
        Message::Card { card } if card.member == member => Some(()),
        _ => None,
    })
    .await
    .expect("the card");
    crew
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn crew_lines_go_only_to_the_named_members_that_offered_crew() {
    let host = Host::start(Limits::default()).await;
    // A Hardpoint v0.1.1 member: no `crew` in its hello; any crew line would close it.
    let mut old = host.join("Old").await;
    let mut owner = host.join_crew("Owner").await;
    let mut mate = host.join_crew("Mate").await;
    let mut other = host.join_crew("Other").await;
    // Capabilities: the host offers crew only to a side that offered it.
    assert!(!old.welcome.iter().any(|c| c == capability::CREW));
    assert!(owner.raw.welcome.iter().any(|c| c == capability::CREW));

    // A crew key signed for another event is not carried.
    let wrong = CrewSecret::generate().unwrap();
    other
        .raw
        .send(&Message::CrewKey(
            wrong.announce(&other.raw.identity, "p2p-other"),
        ))
        .await;
    let ids = [owner.raw.member(), mate.raw.member()];
    let roster = owner.until_crew(5, &ids).await;
    let entry = |m: &str| roster.iter().find(|e| e.member == m).unwrap().clone();
    assert!(entry(&old.member()).crew.is_none());
    assert!(entry(&other.raw.member()).crew.is_none());
    let mate_key = entry(&mate.raw.member()).crew.unwrap();
    assert!(mate_key.verify(&mate.raw.identity.public(), &owner.event));

    // Addressed to the mate and the old member: only the mate gets it.
    let to = vec![
        (mate.raw.member(), mate_key.key),
        (old.member(), CrewSecret::generate().unwrap().public()),
    ];
    let plan = br#"{"grid":"secret"}"#;
    let me = owner.raw.member();
    let parts =
        fleet_proto::crew::seal(&owner.raw.identity, &me, &owner.event, 1, &to, plan).unwrap();
    for p in &parts {
        owner.raw.send(&Message::Crew(p.clone())).await;
    }
    // A line claiming another sender is dropped.
    let mut forged = parts[0].clone();
    forged.from = other.raw.member();
    owner.raw.send(&Message::Crew(forged)).await;
    owner
        .raw
        .send(&Message::Card {
            card: card(&me, &["ship.hull"]),
        })
        .await;

    let got = crew_before_card(&mut mate.raw, &me).await;
    assert_eq!(got, parts);
    let opened = fleet_proto::crew::open(
        &mate.secret,
        &mate.raw.member(),
        &mate.event,
        &owner.raw.identity.public(),
        &got[0],
    )
    .unwrap();
    assert_eq!(opened, plan);
    assert!(crew_before_card(&mut other.raw, &me).await.is_empty());
    assert!(crew_before_card(&mut old, &me).await.is_empty());
    // The old member is still connected: it gets the next card too.
    owner
        .raw
        .send(&Message::Card {
            card: card(&me, &["ship.hull"]),
        })
        .await;
    assert!(old.card_from(&me).await.is_some());
    assert_eq!(host.host.member_count(), 5);
}

/// The contract board is CIC only: a peer-to-peer host never offers `contracts` or `ask`, so a
/// new member sends it nothing of the board.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_host_offers_no_contract_board() {
    let host = Host::start(Limits::default()).await;
    let raw = Raw::connect_with(
        host.addr(),
        LOOP,
        Identity::generate().unwrap(),
        host.identity.public(),
        &[
            capability::TLS_BINDING,
            capability::CREW,
            capability::CONTRACTS,
            capability::ASK,
        ],
    )
    .await
    .unwrap();
    assert!(raw.welcome.iter().any(|c| c == capability::CREW));
    assert!(
        !raw.welcome
            .iter()
            .any(|c| c == capability::CONTRACTS || c == capability::ASK),
        "{:?}",
        raw.welcome
    );
}

impl Host {
    /// A member whose hello offers `caps` beside cards, subscribe, join and the TLS binding.
    async fn join_with(&self, handle: &str, caps: &[&str]) -> Raw {
        let mut offered = vec![capability::TLS_BINDING];
        offered.extend_from_slice(caps);
        let identity = Identity::generate().unwrap();
        let mut raw = Raw::connect_with(
            self.addr(),
            LOOP,
            identity,
            self.identity.public(),
            &offered,
        )
        .await
        .unwrap();
        raw.send(&Message::Join {
            code: Some(self.code()),
            handle: handle.to_owned(),
        })
        .await;
        let answer = raw.next().await.expect("an answer to join");
        assert!(matches!(answer, Message::Joined { .. }), "{answer:?}");
        raw
    }
}

impl Raw {
    async fn send_line(&mut self, line: &[u8]) {
        self.writer.write_all(line).await.unwrap();
        self.writer.flush().await.unwrap();
    }

    /// Waits until the host asks this sender for `extra`.
    async fn asked_for(&mut self, extra: &str) -> Subscription {
        self.until(|m| match m {
            Message::Subscribe { subscription } if subscription.wants(extra) => Some(subscription),
            _ => None,
        })
        .await
        .expect("asked for the extra")
    }

    /// Waits until the host asks this sender for exactly `wanted`.
    async fn asked_exactly(&mut self, wanted: &Subscription) {
        self.until(|m| match m {
            Message::Subscribe { subscription } if subscription == *wanted => Some(()),
            _ => None,
        })
        .await
        .expect("asked for exactly the union of the viewers' subscriptions");
    }
}

fn heart() -> Extra {
    Extra::new("my.heartrate", ExtraValue::Number(72.0))
}

/// Plan 3d: the host relays an extra to a viewer that asked for it and reads extras, and to
/// no one else; the roster says who reads them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extras_reach_only_the_viewers_that_ask_for_them_and_read_them() {
    let host = Host::start(Limits::default()).await;
    let mut old = host.join("Old").await;
    let mut viewer = host.join_with("Lark", &[capability::EXTRAS]).await;
    let mut other = host.join_with("Kite", &[capability::EXTRAS]).await;
    let mut sender = host.join_with("Rook", &[capability::EXTRAS]).await;
    assert!(viewer.welcome.iter().any(|c| c == capability::EXTRAS));
    assert!(!old.welcome.iter().any(|c| c == capability::EXTRAS));

    let wants_heart = Subscription::of(["ship.hull", "my.heartrate"]);
    viewer
        .send(&Message::Subscribe {
            subscription: wants_heart.clone(),
        })
        .await;
    old.send(&Message::Subscribe {
        subscription: wants_heart.clone(),
    })
    .await;
    other
        .send(&Message::Subscribe {
            subscription: Subscription::of(["ship.hull"]),
        })
        .await;
    // A viewer without a subscription counts as every card field, so the ask narrows to this
    // union only once the host has all three subscriptions; old's alone already asks for the
    // heart rate, which would let the card go before the viewer's is applied.
    sender.asked_exactly(&wants_heart).await;

    let ms = sender.member();
    let mut c = card(&ms, &["ship.hull"]);
    c.extra = Extras::new([heart(), Extra::new("game.ping", ExtraValue::Number(31.0))]);
    sender.send(&Message::Card { card: c }).await;

    let got = viewer.card_from(&ms).await.unwrap();
    assert_eq!(got.extra.items(), [heart()]);
    assert_eq!(got.fields.ids().collect::<Vec<_>>(), ["ship.hull"]);
    let got = other.card_from(&ms).await.unwrap();
    assert!(got.extra.is_empty(), "not asked for");
    let got = old.card_from(&ms).await.unwrap();
    assert!(got.extra.is_empty(), "an older Hardpoint is sent none");
    assert_eq!(got.fields.ids().collect::<Vec<_>>(), ["ship.hull"]);

    host.host.kick(&other.member()).unwrap();
    let roster = viewer
        .until(|m| match m {
            Message::Roster { members, .. } if members.iter().any(|e| e.extras) => Some(members),
            _ => None,
        })
        .await
        .unwrap();
    let entry = |m: &str| roster.iter().find(|e| e.member == m).unwrap().extras;
    assert!(entry(&viewer.member()) && entry(&ms));
    assert!(!entry(&old.member()));
}

/// The caps hold at the host: a sender that ignores them has its extras dropped there, and the
/// fixed fields still arrive.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_host_applies_the_extras_caps_to_what_it_relays() {
    let host = Host::start(Limits::default()).await;
    let mut viewer = host.join_with("Lark", &[capability::EXTRAS]).await;
    let mut sender = host.join_with("Rook", &[capability::EXTRAS]).await;
    let mut ids: Vec<String> = (0..=MAX_EXTRAS).map(|i| format!("v.n{i:03}")).collect();
    ids.push("my.heartrate".to_owned());
    let all: Vec<&str> = std::iter::once("ship.hull")
        .chain(ids.iter().map(String::as_str))
        .collect();
    viewer
        .send(&Message::Subscribe {
            subscription: Subscription::of(all),
        })
        .await;
    sender.asked_for("v.n000").await;
    let ms = sender.member();
    let line = |extra: serde_json::Value| {
        let mut v = serde_json::to_value(Message::Card {
            card: card(&ms, &["ship.hull"]),
        })
        .unwrap();
        v["card"]["extra"] = extra;
        let mut line = serde_json::to_vec(&v).unwrap();
        line.push(b'\n');
        line
    };

    let many: Vec<serde_json::Value> = (0..=MAX_EXTRAS)
        .map(|i| serde_json::json!({ "id": format!("v.n{i:03}"), "value": 1 }))
        .collect();
    sender
        .send_line(&line(serde_json::Value::Array(many)))
        .await;
    let got = viewer.card_from(&ms).await.unwrap();
    assert_eq!(
        got.extra.items().len(),
        MAX_EXTRAS,
        "over the count: the first ones kept"
    );
    assert!(
        got.extra.get("v.n000").is_some()
            && got.extra.get(&format!("v.n{MAX_EXTRAS:03}")).is_none()
    );
    assert_eq!(got.fields.ids().collect::<Vec<_>>(), ["ship.hull"]);

    sender
        .send_line(&line(serde_json::json!([
            { "id": "v.n000", "value": "x".repeat(500) },
            { "id": "my.heartrate", "value": 72 },
            { "id": "v.n001", "value": "<script>1</script>" },
            { "id": "v.n002", "value": { "nested": true } }
        ])))
        .await;
    let got = viewer.card_from(&ms).await.unwrap();
    assert_eq!(
        got.extra.ids().collect::<Vec<_>>(),
        ["my.heartrate", "v.n001"]
    );
    assert_eq!(
        got.extra.get("v.n001").unwrap().value,
        ExtraValue::Text("<script>1</script>".into()),
        "text, carried as text: the page draws it escaped"
    );
}
