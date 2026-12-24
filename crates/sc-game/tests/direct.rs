//! A direct connection to a game on another PC: the client against a simulated game server
//! over the network, with the passphrase and the game's documented answers.

mod fake_server;

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::time::{Duration, Instant};

use fake_server::{FakeServerOptions, closed_address, start_fake_server};
use futures_util::StreamExt;
use sc_game::passphrase::Passphrase;
use sc_game::{ConnectionProblem, GameApi, GameClient, GameClientOptions, LOCKOUT_WAIT};
use serde_json::json;
use tonic::Code;

/// This machine's address on its network, as another PC would dial it (no packet is sent).
/// Loopback when there is no network.
fn lan_ip() -> IpAddr {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("203.0.113.1:9").map(|()| s))
        .and_then(|s| s.local_addr())
        .map(|a| a.ip())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

fn client(address: &str, passphrase: Option<&str>) -> GameClient {
    GameClient::new(GameClientOptions {
        address: address.to_owned(),
        passphrase: passphrase.map(|p| Passphrase::parse(p).unwrap()),
        connect_timeout: Duration::from_millis(500),
        ..Default::default()
    })
    .unwrap()
}

/// A made-up passphrase of the game's shape (printable ASCII, word-dash-word), built at run time
/// so the source holds no literal credential.
fn made_up_passphrase(seed: u8) -> String {
    (0..3u8)
        .map(|i| char::from(b'a' + (seed + i * 7) % 26).to_string().repeat(5))
        .collect::<Vec<_>>()
        .join("-")
}

/// The passphrase the fake game takes.
fn right() -> String {
    made_up_passphrase(3)
}

fn options() -> FakeServerOptions {
    FakeServerOptions {
        frames: vec![json!({ "game": { "state": "GAME_STATE_IN_GAME" } })],
        actions: vec![json!({ "action_name": "v_lights", "category": "lights_controller" })],
        passphrase: Some(right()),
        bind: Some("0.0.0.0:0".to_owned()),
        ..Default::default()
    }
}

fn at_lan(server_address: &str) -> String {
    let port = server_address.rsplit(':').next().unwrap();
    format!("{}:{port}", lan_ip())
}

#[tokio::test]
async fn streams_from_a_game_at_a_network_address_with_the_bearer_passphrase() {
    let server = start_fake_server(options()).await;
    let game = client(&at_lan(&server.address), Some(right().as_str()));
    let frame = game.open_stream().next().await.unwrap().unwrap();
    assert_eq!(frame, json!({ "game": { "state": "GAME_STATE_IN_GAME" } }));
    assert_eq!(game.list_actions().await.len(), 1);
    assert_eq!(game.problem(), None);
    let headers = server.auth_headers();
    assert!(!headers.is_empty());
    assert!(
        headers
            .iter()
            .all(|h| h.as_deref() == Some(format!("Bearer {}", right()).as_str()))
    );
}

#[tokio::test]
async fn a_wrong_passphrase_stops_the_tries_until_a_new_one_is_given() {
    let server = start_fake_server(options()).await;
    let address = at_lan(&server.address);
    let game = client(&address, Some("wrong"));
    assert!(game.open_stream().next().await.unwrap().is_err());
    assert_eq!(game.problem(), Some(ConnectionProblem::WrongPassphrase));
    let calls = server.auth_headers().len();
    // Asked again: no more calls go out with the refused passphrase.
    assert!(game.open_stream().next().await.unwrap().is_err());
    assert!(game.list_actions().await.is_empty());
    assert_eq!(server.auth_headers().len(), calls);
    game.reconnect(&address, Some(Passphrase::parse(&right()).unwrap()))
        .unwrap();
    assert!(game.open_stream().next().await.unwrap().is_ok());
    assert_eq!(game.problem(), None);
}

#[tokio::test]
async fn a_lockout_is_waited_out_and_not_taken_as_a_wrong_passphrase() {
    let server = start_fake_server(FakeServerOptions {
        refuse_first: vec![Code::ResourceExhausted],
        ..options()
    })
    .await;
    let game = client(&at_lan(&server.address), Some(right().as_str()));
    let started = Instant::now();
    assert!(game.open_stream().next().await.unwrap().is_err());
    assert!(started.elapsed() >= LOCKOUT_WAIT && LOCKOUT_WAIT > Duration::from_secs(1));
    assert_eq!(game.problem(), Some(ConnectionProblem::LockedOut));
    assert!(game.open_stream().next().await.unwrap().is_ok());
}

#[tokio::test]
async fn unavailable_from_the_game_means_it_has_no_passphrase_yet() {
    let server = start_fake_server(FakeServerOptions {
        refuse_first: vec![Code::Unavailable],
        ..options()
    })
    .await;
    let game = client(&at_lan(&server.address), Some(right().as_str()));
    assert!(game.open_stream().next().await.unwrap().is_err());
    assert_eq!(game.problem(), Some(ConnectionProblem::NoPassphraseYet));
}

#[tokio::test]
async fn nothing_listening_is_reported_as_not_listening() {
    let game = client(&closed_address(), Some(right().as_str()));
    assert!(game.open_stream().next().await.unwrap().is_err());
    assert_eq!(game.problem(), Some(ConnectionProblem::NotListening));
    // A silent address (nothing answers at all) times out the same way.
    let silent = client("203.0.113.1:2942", None);
    assert!(silent.list_actions().await.is_empty());
    assert_eq!(silent.problem(), Some(ConnectionProblem::NotListening));
}

#[tokio::test]
async fn reconnecting_ends_open_streams_so_they_reopen_with_the_new_settings() {
    let server = start_fake_server(FakeServerOptions {
        after_frames: fake_server::AfterFrames::Hold,
        ..options()
    })
    .await;
    let address = at_lan(&server.address);
    let game = client(&address, Some(right().as_str()));
    let mut stream = game.open_stream();
    assert!(stream.next().await.unwrap().is_ok());
    game.reconnect(&address, Some(Passphrase::parse(&right()).unwrap()))
        .unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(2), stream.next()).await;
    assert!(matches!(ended, Ok(Some(Err(_)))));
}
