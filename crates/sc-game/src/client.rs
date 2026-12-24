use std::{sync::Mutex, time::Duration};

use serde::Serialize;
use tokio::sync::watch;

use futures_util::stream;
use http::uri::PathAndQuery;
use prost_reflect::DynamicMessage;
use serde_json::{Value as Json, json};
use tonic::{
    Code, Status, Streaming,
    client::Grpc,
    metadata::{Ascii, MetadataValue},
    transport::{Channel, Endpoint},
};

use crate::{
    lock,
    passphrase::Passphrase,
    schema::{self, DynamicCodec},
    types::{
        BoxFuture, FrameStream, GameAction, GameApi, StreamError, TriggerResult, TriggerStatus,
    },
};

#[derive(Debug, Clone)]
pub struct GameClientOptions {
    /// host:port of the game's telemetry server.
    pub address: String,
    pub list_timeout: Duration,
    pub trigger_timeout: Duration,
    /// Sent as `authorization: Bearer <passphrase>` on every call, and nowhere else.
    pub passphrase: Option<Passphrase>,
    /// How long to wait for the game's PC to take the connection.
    pub connect_timeout: Duration,
}

impl Default for GameClientOptions {
    fn default() -> Self {
        Self {
            address: schema::DEFAULT_ADDRESS.to_owned(),
            list_timeout: Duration::from_millis(1500),
            trigger_timeout: Duration::from_millis(2000),
            passphrase: None,
            connect_timeout: Duration::from_secs(3),
        }
    }
}

/// Why the game is not answering, as far as the client can tell. Never carries the passphrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionProblem {
    /// Nothing took the connection at the address, or it timed out: the game is not running, its
    /// telemetry is off, or (at another PC's address) it accepts connections from its own PC only.
    NotListening,
    /// The game has no passphrase yet (`UNAVAILABLE`).
    NoPassphraseYet,
    /// The game refused the passphrase, or none was given (`UNAUTHENTICATED`). The client stops
    /// trying until it is given a passphrase again.
    WrongPassphrase,
    /// The game is refusing every call for a moment after wrong passphrases
    /// (`RESOURCE_EXHAUSTED`). Not a wrong passphrase: the client waits and tries again.
    LockedOut,
}

/// After a burst of wrong passphrases the game refuses every call for up to one second (Star
/// Citizen SDK docs); waiting longer than that before the next try.
pub const LOCKOUT_WAIT: Duration = Duration::from_millis(1200);

/// The connection's current settings, swapped as a whole by [`GameClient::reconnect`].
struct Connection {
    grpc: Grpc<Channel>,
    passphrase: Option<Passphrase>,
}

#[derive(Debug, thiserror::Error)]
#[error("invalid game address {address:?}: {reason}")]
pub struct InvalidAddress {
    pub address: String,
    pub reason: String,
}

/// The live game over gRPC (plain HTTP/2). The connection is made on first use and remade by
/// tonic as needed, so a client can be created before the game runs.
pub struct GameClient {
    connection: Mutex<Option<Connection>>,
    list_timeout: Duration,
    trigger_timeout: Duration,
    connect_timeout: Duration,
    /// The last problem seen, cleared by the next answer from the game.
    problem: watch::Sender<Option<ConnectionProblem>>,
    /// Bumped by [`GameClient::reconnect`], which ends the streams opened before.
    generation: watch::Sender<u64>,
}

const STATUS_PREFIX: &str = "TRIGGER_GAME_ACTION_STATUS_";

impl GameClient {
    /// Must be called inside a tokio runtime.
    pub fn new(options: GameClientOptions) -> Result<Self, InvalidAddress> {
        let grpc = channel(&options.address, options.connect_timeout)?;
        Ok(Self {
            connection: Mutex::new(Some(Connection {
                grpc,
                passphrase: options.passphrase,
            })),
            list_timeout: options.list_timeout,
            trigger_timeout: options.trigger_timeout,
            connect_timeout: options.connect_timeout,
            problem: watch::channel(None).0,
            generation: watch::channel(0).0,
        })
    }

    /// Point the client at another address or passphrase. Open streams end, so the link
    /// reopens them with the new settings; a refused passphrase is tried again.
    pub fn reconnect(
        &self,
        address: &str,
        passphrase: Option<Passphrase>,
    ) -> Result<(), InvalidAddress> {
        let grpc = channel(address, self.connect_timeout)?;
        *lock(&self.connection) = Some(Connection { grpc, passphrase });
        self.problem.send_replace(None);
        self.generation.send_modify(|g| *g += 1);
        Ok(())
    }

    /// The last problem reaching the game, `None` once it answers.
    pub fn problem(&self) -> Option<ConnectionProblem> {
        *self.problem.borrow()
    }

    pub fn on_problem(&self) -> watch::Receiver<Option<ConnectionProblem>> {
        self.problem.subscribe()
    }

    /// Records the outcome of a call; the status as given.
    fn note(&self, outcome: Result<(), &Status>) {
        let problem = outcome.err().and_then(classify);
        self.problem.send_if_modified(|p| {
            let changed = *p != problem;
            *p = problem;
            changed
        });
    }

    /// A client for the game on this machine at the default address.
    pub fn local() -> Self {
        Self::new(GameClientOptions::default()).expect("the default address is valid")
    }

    /// The channel and the `authorization` header, or why no call is made: closed, or a
    /// refused passphrase not yet replaced (so wrong tries do not keep the game locked).
    fn call_parts(&self) -> Result<(Grpc<Channel>, Option<MetadataValue<Ascii>>), Status> {
        if self.problem() == Some(ConnectionProblem::WrongPassphrase) {
            return Err(Status::unauthenticated(
                "the game refused the passphrase; enter it again in Settings > Game connection",
            ));
        }
        let connection = lock(&self.connection);
        let connection = connection
            .as_ref()
            .ok_or_else(|| Status::unavailable("game client closed"))?;
        let header = match &connection.passphrase {
            Some(p) => Some(
                MetadataValue::try_from(p.bearer())
                    .map_err(|_| Status::invalid_argument("the passphrase cannot be sent"))?,
            ),
            None => None,
        };
        Ok((connection.grpc.clone(), header))
    }

    async fn unary(
        &self,
        path: &'static str,
        request: DynamicMessage,
        response: &str,
        timeout: Duration,
    ) -> Result<Json, Status> {
        let (mut grpc, header) = self.call_parts()?;
        let codec = DynamicCodec::new(schema::message(response));
        let call = async move {
            // A transport that is not ready means the game is not there to answer.
            grpc.ready().await.map_err(not_listening)?;
            let mut request = tonic::Request::new(request);
            request.set_timeout(timeout);
            authorize(&mut request, header);
            grpc.unary(request, PathAndQuery::from_static(path), codec)
                .await
        };
        // grpc-timeout asks the server to give up; this makes sure the client does too.
        let response = tokio::time::timeout(timeout, call)
            .await
            .map_err(|_| Status::deadline_exceeded("the game did not answer in time"))
            .and_then(|r| r);
        self.note(response.as_ref().map(|_| ()));
        Ok(schema::to_json(response?.get_ref()))
    }
}

impl GameApi for GameClient {
    fn open_stream(&self) -> FrameStream {
        let start = StreamState::Connecting(self.call_parts());
        let mut reconnected = self.generation.subscribe();
        reconnected.mark_unchanged();
        let problem = self.problem.clone();
        let note = move |outcome: Result<(), &Status>| {
            let p = outcome.err().and_then(classify);
            problem.send_if_modified(|was| std::mem::replace(was, p) != p);
        };
        Box::pin(stream::unfold(
            (start, reconnected, note),
            |(state, mut reconnected, note)| async move {
                let mut streaming = match state {
                    StreamState::Connecting(parts) => match open_telemetry(parts).await {
                        Ok(streaming) => streaming,
                        Err(status) => {
                            note(Err(&status));
                            if status.code() == Code::ResourceExhausted {
                                tokio::time::sleep(LOCKOUT_WAIT).await;
                            }
                            let item = Err(StreamError::from(status));
                            return Some((item, (StreamState::Done, reconnected, note)));
                        }
                    },
                    StreamState::Open(streaming) => streaming,
                    StreamState::Done => return None,
                };
                let message = tokio::select! {
                    message = streaming.message() => message,
                    _ = reconnected.changed() => {
                        let item = Err(StreamError::new("the game connection settings changed"));
                        return Some((item, (StreamState::Done, reconnected, note)));
                    }
                };
                match message {
                    Ok(Some(message)) => {
                        note(Ok(()));
                        let next = (StreamState::Open(streaming), reconnected, note);
                        Some((Ok(schema::to_json(&message)), next))
                    }
                    Ok(None) => None,
                    Err(status) => {
                        note(Err(&status));
                        let item = Err(StreamError::from(status));
                        Some((item, (StreamState::Done, reconnected, note)))
                    }
                }
            },
        ))
    }

    fn list_actions(&self) -> BoxFuture<'_, Vec<GameAction>> {
        Box::pin(async move {
            let request = DynamicMessage::new(schema::message("ListTriggerableActionsRequest"));
            let Ok(response) = self
                .unary(
                    schema::LIST_TRIGGERABLE_ACTIONS_PATH,
                    request,
                    "ListTriggerableActionsResponse",
                    self.list_timeout,
                )
                .await
            else {
                return Vec::new();
            };
            let actions = response.get("actions").and_then(Json::as_array);
            actions
                .into_iter()
                .flatten()
                .map(|action| GameAction {
                    name: string_field(action, "action_name"),
                    category: string_field(action, "category"),
                    holdable: action.get("holdable") == Some(&Json::Bool(true)),
                })
                .collect()
        })
    }

    fn trigger_action(&self, name: &str, hold_ms: Option<u32>) -> BoxFuture<'_, TriggerResult> {
        let mut request = json!({ "action_name": name });
        if let Some(hold_ms) = hold_ms {
            request["hold_ms"] = hold_ms.into();
        }
        Box::pin(async move {
            let request = schema::from_json(schema::message("TriggerGameActionRequest"), &request)
                .expect("the request matches the schema");
            let response = self
                .unary(
                    schema::TRIGGER_GAME_ACTION_PATH,
                    request,
                    "TriggerGameActionResponse",
                    self.trigger_timeout,
                )
                .await;
            match response {
                Ok(response) => TriggerResult::new(
                    to_trigger_status(response.get("status")),
                    string_field(&response, "message"),
                ),
                Err(status) => TriggerResult::new(
                    if is_unreachable(status.code()) {
                        TriggerStatus::Unreachable
                    } else {
                        TriggerStatus::Failed
                    },
                    error_message(&status),
                ),
            }
        })
    }

    /// Later calls fail as unreachable; streams already open run until cancelled, as in grpc-js.
    fn close(&self) {
        lock(&self.connection).take();
    }
}

type CallParts = (Grpc<Channel>, Option<MetadataValue<Ascii>>);

enum StreamState {
    Connecting(Result<CallParts, Status>),
    Open(Streaming<DynamicMessage>),
    Done,
}

fn channel(address: &str, connect_timeout: Duration) -> Result<Grpc<Channel>, InvalidAddress> {
    let endpoint =
        Endpoint::from_shared(format!("http://{address}")).map_err(|error| InvalidAddress {
            address: address.to_owned(),
            reason: error.to_string(),
        })?;
    Ok(Grpc::new(
        endpoint.connect_timeout(connect_timeout).connect_lazy(),
    ))
}

/// The one place the passphrase leaves the client: the game's own call.
fn authorize<T>(request: &mut tonic::Request<T>, header: Option<MetadataValue<Ascii>>) {
    if let Some(header) = header {
        request.metadata_mut().insert("authorization", header);
    }
}

/// Marks a failure to reach the game at all, as opposed to the game's own answer.
const NOT_LISTENING: &str = "the game did not take the connection";

fn not_listening(error: impl std::fmt::Display) -> Status {
    Status::unavailable(format!("{NOT_LISTENING} ({error})"))
}

/// What a failed call says about the connection. A transport failure (no answer at the address)
/// comes with a source error or our own marker; the game's own UNAVAILABLE has neither.
fn classify(status: &Status) -> Option<ConnectionProblem> {
    let transport =
        std::error::Error::source(status).is_some() || status.message().starts_with(NOT_LISTENING);
    match status.code() {
        Code::Unauthenticated => Some(ConnectionProblem::WrongPassphrase),
        Code::ResourceExhausted => Some(ConnectionProblem::LockedOut),
        Code::Unavailable if transport => Some(ConnectionProblem::NotListening),
        Code::Unavailable => Some(ConnectionProblem::NoPassphraseYet),
        Code::DeadlineExceeded | Code::Cancelled => Some(ConnectionProblem::NotListening),
        _ => None,
    }
}

async fn open_telemetry(
    parts: Result<CallParts, Status>,
) -> Result<Streaming<DynamicMessage>, Status> {
    let (mut grpc, header) = parts?;
    grpc.ready().await.map_err(not_listening)?;
    let mut request = tonic::Request::new(DynamicMessage::new(schema::message(
        "TelemetryStreamRequest",
    )));
    authorize(&mut request, header);
    let codec = DynamicCodec::new(schema::message("TelemetryStreamResponse"));
    let response = grpc
        .server_streaming(
            request,
            PathAndQuery::from_static(schema::TELEMETRY_STREAM_PATH),
            codec,
        )
        .await?;
    Ok(response.into_inner())
}

/// The call never reached the game, as opposed to the game rejecting it.
fn is_unreachable(code: Code) -> bool {
    matches!(
        code,
        Code::Unavailable | Code::DeadlineExceeded | Code::Cancelled
    )
}

fn error_message(status: &Status) -> String {
    if status.message().is_empty() {
        format!("{:?}", status.code())
    } else {
        status.message().to_owned()
    }
}

/// Absent means 0 (UNSPECIFIED); a number is a value newer than this schema.
fn to_trigger_status(raw: Option<&Json>) -> TriggerStatus {
    let Some(raw) = raw.and_then(Json::as_str) else {
        return TriggerStatus::Unspecified;
    };
    match raw.strip_prefix(STATUS_PREFIX).unwrap_or(raw) {
        "OK" => TriggerStatus::Ok,
        "UNKNOWN_ACTION" => TriggerStatus::UnknownAction,
        "MAP_INACTIVE" => TriggerStatus::MapInactive,
        "RATE_LIMITED" => TriggerStatus::RateLimited,
        "FAILED" => TriggerStatus::Failed,
        "HOLD_NOT_ALLOWED" => TriggerStatus::HoldNotAllowed,
        "FILTERED" => TriggerStatus::Filtered,
        _ => TriggerStatus::Unspecified,
    }
}

fn string_field(object: &Json, key: &str) -> String {
    object
        .get(key)
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned()
}
