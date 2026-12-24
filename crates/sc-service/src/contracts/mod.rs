//! The host's contract inputs: the tracked contract from telemetry, the game log reader, in-app
//! capture of the contract page, and pasted text or a dropped picture. All of them feed the
//! sc-cargo ledger, which lives here on the host; the Cargo and Map tabs read and change it.
//!
//! Two host settings in `app-settings.json`, both on by default, each with its own switch:
//! - `"contractLogReader"`, "Read contract lines from the game log": the allowlist in
//!   [`gamelog`], from `<install>/<channel>/Game.log` (every channel). No raw line is kept or sent.
//! - `"contractCapture"`, "Screenshot capture": one picture of the game window on a press, never
//!   on a timer, read in memory and dropped ([`sc_capture`]). `"gameWindowTitle"` names the window.
//!
//! Everything still works with both off: telemetry plus pasted text or typing.
//!
//! **The companion policy:** a companion's "Capture contract page" is a click relayed to the
//! host like any other page message; the host captures and reads, and only the parsed fields go
//! back over the relay. A companion may not change these settings, nor send a picture (the picture
//! path is the game PC's only).
//!
//! **The rule:** nothing here sends a game action. These inputs only read.

pub mod gamelog;
pub mod tail;

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use base64::Engine as _;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::watch;

use sc_capture::CaptureError;
use sc_cargo::ledger::Tracked;
use sc_cargo::{
    EntryId, Ledger, ParsedPage, PlaceIndex, TrackedContract, parse_objective, parse_page,
};
use sc_core::state::ContractEvent;
use sc_core::{ControlCore, ListenerGuard};

use crate::app_settings::write_field;
use gamelog::LogEvent;
use tail::Tail;

pub const LOG_FIELD: &str = "contractLogReader";
pub const CAPTURE_FIELD: &str = "contractCapture";
pub const TITLE_FIELD: &str = "gameWindowTitle";
pub const LOG_LABEL: &str = "Read contract lines from the game log";
pub const CAPTURE_LABEL: &str = "Screenshot capture";
/// What a capture reads, for the settings page and the first-run screen.
pub const CAPTURE_READS: &str = "Only on your press: one picture of the game window, read on this PC. Only the contract panel under PRIMARY OBJECTIVES and DETAILS is kept as text; the picture is never saved or sent.";

/// Entries this host makes are `host-<n>`; the crew stream gives members their own prefix.
pub const ID_PREFIX: &str = "host";
pub const OWNER: &str = "you";

const POLL_EVERY: Duration = Duration::from_secs(1);
const MAX_TITLE: usize = 120;
/// Pasted text over this is not a contract page.
pub const MAX_TEXT: usize = 64 * 1024;
/// Accepted contracts waiting for a cargo objective; older ones are dropped.
const MAX_PENDING: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub read_game_log: bool,
    pub screenshot_capture: bool,
    pub window_title: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            read_game_log: true,
            screenshot_capture: true,
            window_title: sc_capture::DEFAULT_WINDOW_TITLE.to_owned(),
        }
    }
}

/// The three fields of the file, read leniently: a bad one falls back to its default.
pub fn from_file(text: &str) -> (Settings, Vec<String>) {
    let mut s = Settings::default();
    let mut problems = vec![];
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(text) else {
        return (s, problems);
    };
    for (field, slot) in [
        (LOG_FIELD, &mut s.read_game_log),
        (CAPTURE_FIELD, &mut s.screenshot_capture),
    ] {
        match obj.get(field) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(b)) => *slot = *b,
            Some(_) => problems.push(format!("{field} must be true or false; it is left on")),
        }
    }
    match obj.get(TITLE_FIELD) {
        None | Some(Value::Null) => {}
        Some(Value::String(t)) if check_title(t).is_ok() => s.window_title = t.trim().to_owned(),
        Some(_) => problems.push(format!("{TITLE_FIELD} must be a window title")),
    }
    (s, problems)
}

fn check_title(t: &str) -> Result<(), String> {
    let t = t.trim();
    if t.is_empty() || t.len() > MAX_TITLE || t.chars().any(char::is_control) {
        Err(format!(
            "The game window title must be 1 to {MAX_TITLE} characters"
        ))
    } else {
        Ok(())
    }
}

/// A contract page as read, for the confirm step. Only parsed fields: never the image, and
/// never the text outside the contract lines.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractRead {
    pub page: ParsedPage,
    /// Items found on the page.
    pub found: usize,
    /// `objectives_total` of the tracked contract, when telemetry has one.
    pub total: Option<u32>,
    /// "4 of 4 objectives found", or a nudge to scroll and read again.
    pub found_text: String,
}

impl ContractRead {
    pub fn new(page: ParsedPage, total: Option<u32>) -> Self {
        let found = page.items.len();
        let found_text = match (found, total) {
            (0, _) => {
                "No contract lines found. Open the contract page with PRIMARY OBJECTIVES showing."
                    .to_owned()
            }
            (n, Some(t)) if n < t as usize => format!(
                "{n} of {t} objectives found. Scroll the objectives and read again for the rest."
            ),
            (n, Some(t)) => format!("{n} of {t} objectives found"),
            (1, None) => "1 objective found".to_owned(),
            (n, None) => format!("{n} objectives found"),
        };
        Self {
            page,
            found,
            total,
            found_text,
        }
    }
}

/// Why a capture gave nothing, in the player's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureProblem {
    Off,
    Busy,
    Capture(CaptureError),
}

impl CaptureProblem {
    pub fn to_json(&self) -> Value {
        let (code, text) = match self {
            Self::Off => (
                "off",
                format!("{CAPTURE_LABEL} is off in Settings. Paste the contract text instead."),
            ),
            Self::Busy => ("busy", "A capture is already being read.".to_owned()),
            Self::Capture(e) => (e.code(), e.to_string()),
        };
        json!({ "problem": code, "text": text, "offerPaste": true })
    }
}

/// A tracked contract that may be one the ship already has; the player picks.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedAsk {
    pub title: String,
    pub candidates: Vec<EntryId>,
    #[serde(skip)]
    frame: TrackedContract,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct ContractInputs {
    file: Option<PathBuf>,
    settings: Mutex<Settings>,
    places: Arc<PlaceIndex>,
    ledger: Mutex<Ledger>,
    /// "Contract Accepted" lines held until a cargo objective shows the contract is cargo.
    pending: Mutex<VecDeque<(String, String)>>,
    ask: Mutex<Option<TrackedAsk>>,
    following: Mutex<Vec<String>>,
    capturing: AtomicBool,
    changes: watch::Sender<u64>,
}

/// The shipped place list.
pub fn shipped_places() -> PlaceIndex {
    PlaceIndex::load(
        include_str!("../../../../data/places/systems.json"),
        include_str!("../../../../data/places/surface-places.json"),
        include_str!("../../../../data/places/surface-places.api.json"),
    )
    .expect("the shipped place list loads")
}

impl ContractInputs {
    pub fn new(file: Option<PathBuf>, places: Arc<PlaceIndex>) -> Self {
        let text = file.as_deref().and_then(|f| fs::read_to_string(f).ok());
        let (settings, problems) = text.as_deref().map(from_file).unwrap_or_default();
        for p in problems {
            tracing::warn!("[settings] contracts: {p}");
        }
        Self {
            file,
            settings: Mutex::new(settings),
            places,
            ledger: Mutex::new(Ledger::default()),
            pending: Mutex::new(VecDeque::new()),
            ask: Mutex::new(None),
            following: Mutex::new(Vec::new()),
            capturing: AtomicBool::new(false),
            changes: watch::channel(0).0,
        }
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn places(&self) -> &Arc<PlaceIndex> {
        &self.places
    }

    /// The ledger, for the Cargo and Map tabs. Hold the guard briefly.
    pub fn ledger(&self) -> MutexGuard<'_, Ledger> {
        lock(&self.ledger)
    }

    /// Ticks when the ledger, the settings or the pending question change.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    fn changed(&self) {
        self.changes.send_modify(|n| *n += 1);
    }

    /// The settings page's view. Channel names only: the log folder is never shown or shared.
    pub fn view(&self) -> Value {
        let s = self.settings();
        json!({
            "readGameLog": { "on": s.read_game_log, "label": LOG_LABEL, "reads": gamelog::READS, "channels": *lock(&self.following) },
            "screenshotCapture": { "on": s.screenshot_capture, "label": CAPTURE_LABEL, "reads": CAPTURE_READS, "available": sc_capture::available() },
            "gameWindowTitle": s.window_title,
            "defaultGameWindowTitle": sc_capture::DEFAULT_WINDOW_TITLE,
            "trackedAsk": *lock(&self.ask),
        })
    }

    /// `{ readGameLog?, screenshotCapture?, gameWindowTitle? }`: each given field is checked and
    /// saved; an empty title restores the default.
    pub fn set(&self, msg: &Value) -> io::Result<Vec<String>> {
        let mut problems = vec![];
        let mut next = self.settings();
        for (key, slot) in [
            ("readGameLog", &mut next.read_game_log),
            ("screenshotCapture", &mut next.screenshot_capture),
        ] {
            match msg.get(key) {
                None => {}
                Some(Value::Bool(b)) => *slot = *b,
                Some(_) => problems.push(format!("{key} must be true or false")),
            }
        }
        if let Some(v) = msg.get("gameWindowTitle") {
            match v.as_str().map(str::trim) {
                Some("") => next.window_title = sc_capture::DEFAULT_WINDOW_TITLE.to_owned(),
                Some(t) => match check_title(t) {
                    Ok(()) => next.window_title = t.to_owned(),
                    Err(e) => problems.push(e),
                },
                None => problems.push("The game window title must be text".to_owned()),
            }
        }
        if !problems.is_empty() {
            return Ok(problems);
        }
        let mut saved = lock(&self.settings);
        if let Some(file) = &self.file {
            if saved.read_game_log != next.read_game_log {
                write_field(file, LOG_FIELD, json!(next.read_game_log))?;
            }
            if saved.screenshot_capture != next.screenshot_capture {
                write_field(file, CAPTURE_FIELD, json!(next.screenshot_capture))?;
            }
            if saved.window_title != next.window_title {
                write_field(file, TITLE_FIELD, json!(next.window_title))?;
            }
        }
        *saved = next;
        drop(saved);
        self.changed();
        Ok(problems)
    }

    // ---------- Pasted text, a dropped picture, in-app capture ----------

    /// Pasted text (or text from the Snipping Tool) through the contract parser.
    pub fn parse_text(&self, text: &str, total: Option<u32>) -> ContractRead {
        ContractRead::new(parse_page(text), total)
    }

    /// One picture of the game window, on the player's press, read on this PC.
    pub async fn capture(&self, total: Option<u32>) -> Result<ContractRead, CaptureProblem> {
        let settings = self.settings();
        if !settings.screenshot_capture {
            return Err(CaptureProblem::Off);
        }
        let title = settings.window_title;
        self.read_off_thread(total, move || sc_capture::capture_contract(&title))
            .await
    }

    /// A picture file the player dropped (PNG, JPEG or BMP), read on this PC (Windows only).
    pub async fn read_picture(
        &self,
        bytes: Vec<u8>,
        total: Option<u32>,
    ) -> Result<ContractRead, CaptureProblem> {
        self.read_off_thread(total, move || sc_capture::read_picture(&bytes))
            .await
    }

    async fn read_off_thread(
        &self,
        total: Option<u32>,
        read: impl FnOnce() -> Result<String, CaptureError> + Send + 'static,
    ) -> Result<ContractRead, CaptureProblem> {
        if self.capturing.swap(true, Ordering::SeqCst) {
            return Err(CaptureProblem::Busy);
        }
        let result = tokio::task::spawn_blocking(read).await;
        self.capturing.store(false, Ordering::SeqCst);
        let text = result
            .map_err(|_| {
                CaptureProblem::Capture(CaptureError::Failed("the reader stopped".to_owned()))
            })?
            .map_err(CaptureProblem::Capture)?;
        Ok(self.parse_text(&text, total))
    }

    // ---------- Telemetry: the tracked contract ----------

    /// Feeds every change of the tracked contract to the ledger. Keep the guard while it should
    /// listen.
    pub fn follow_tracked(self: &Arc<Self>, core: &ControlCore) -> ListenerGuard {
        let me: Weak<Self> = Arc::downgrade(self);
        core.on_contract(move |event| {
            if let Some(me) = me.upgrade() {
                me.on_contract(event, crate::portal::session::now_ms());
            }
        })
    }

    pub fn on_contract(&self, event: &ContractEvent, now_ms: i64) {
        let frame = match event {
            ContractEvent::Tracked {
                details: Some(d), ..
            }
            | ContractEvent::Changed { details: d, .. } => tracked_from(d),
            ContractEvent::Tracked { details: None, .. } => return,
            ContractEvent::Ended { .. } => None,
        };
        let result = lock(&self.ledger).observe_tracked(
            frame.as_ref(),
            ID_PREFIX,
            OWNER,
            &self.places,
            now_ms,
        );
        if let (Tracked::Ask { candidates }, Some(frame)) = (result, frame) {
            *lock(&self.ask) = Some(TrackedAsk {
                title: frame.title.clone(),
                candidates,
                frame,
            });
        }
        self.changed();
    }

    /// The question about the tracked contract, if one waits.
    pub fn tracked_ask(&self) -> Option<TrackedAsk> {
        lock(&self.ask).clone()
    }

    /// The player's answer: the entry the tracked contract is, or None for a new one.
    pub fn answer_tracked(&self, entry: Option<&EntryId>, now_ms: i64) -> Option<EntryId> {
        let ask = lock(&self.ask).take()?;
        let id = lock(&self.ledger).link_tracked(
            &ask.frame,
            entry,
            ID_PREFIX,
            OWNER,
            &self.places,
            now_ms,
        );
        self.changed();
        Some(id)
    }

    // ---------- The game log ----------

    /// Applies one allowlisted line's fields to the ledger. An accepted contract enters the
    /// ledger only once a cargo objective ("Deliver ... SCU ...") shows it is a hauling one.
    pub fn apply(&self, event: LogEvent, now_ms: i64) {
        let mut ledger = lock(&self.ledger);
        let known = |ledger: &Ledger, id: &str| {
            ledger
                .entries
                .iter()
                .any(|e| e.mission_id.as_deref() == Some(id))
        };
        match event {
            LogEvent::Accepted { mission_id, title } => {
                if !known(&ledger, &mission_id) {
                    let mut pending = lock(&self.pending);
                    pending.retain(|(id, _)| *id != mission_id);
                    if pending.len() >= MAX_PENDING {
                        pending.pop_front();
                    }
                    pending.push_back((mission_id, title));
                }
                return;
            }
            LogEvent::Objective {
                mission_id,
                objective_id,
                text,
            } => {
                if !known(&ledger, &mission_id) {
                    if parse_objective(&text).is_none() {
                        return;
                    }
                    let mut pending = lock(&self.pending);
                    let Some(at) = pending.iter().position(|(id, _)| *id == mission_id) else {
                        return;
                    };
                    let (_, title) = pending.remove(at).expect("found");
                    ledger.log_accepted(&mission_id, &title, ID_PREFIX, OWNER, now_ms);
                }
                ledger.log_objective(&mission_id, &objective_id, &text, &self.places);
            }
            LogEvent::ObjectiveState {
                mission_id,
                objective_id,
                completed,
            } => {
                ledger.log_objective_state(&mission_id, &objective_id, completed);
            }
            LogEvent::Ended {
                mission_id,
                completed,
            } => {
                lock(&self.pending).retain(|(id, _)| *id != mission_id);
                if ledger.log_ended(&mission_id, completed).is_none() {
                    return;
                }
            }
        }
        drop(ledger);
        self.changed();
    }

    /// The game log reader: every second while the setting is on, the new lines of every
    /// channel's log, read through the allowlist. Turning the setting off stops reading at once;
    /// turning it on again starts from the logs' ends.
    pub async fn run_log_reader(
        self: Arc<Self>,
        install: impl Fn() -> PathBuf + Send + 'static,
        mut closing: watch::Receiver<bool>,
    ) {
        let mut tail = Some(Tail::default());
        loop {
            tokio::select! {
                _ = tokio::time::sleep(POLL_EVERY) => {}
                _ = closing.changed() => return,
            }
            if *closing.borrow() {
                return;
            }
            if !self.settings().read_game_log {
                if let Some(t) = tail.as_mut().filter(|t| !t.following().is_empty()) {
                    t.reset();
                    lock(&self.following).clear();
                    self.changed();
                }
                continue;
            }
            let folder = install();
            let mut t = tail.take().unwrap_or_default();
            let Ok((t, events)) = tokio::task::spawn_blocking(move || {
                let events = read_new_lines(&mut t, &folder);
                (t, events)
            })
            .await
            else {
                continue;
            };
            let following = t.following();
            tail = Some(t);
            let now = crate::portal::session::now_ms();
            for e in events {
                self.apply(e, now);
            }
            if *lock(&self.following) != following {
                *lock(&self.following) = following;
                self.changed();
            }
        }
    }

    // ---------- Page messages ----------

    /// The `contract.*` page messages. `total` is the tracked contract's `objectives_total`.
    pub async fn page_message(
        &self,
        kind: &str,
        msg: &Value,
        total: Option<u32>,
    ) -> Result<Value, String> {
        let read = |r: Result<ContractRead, CaptureProblem>| match r {
            Ok(read) => json!({ "read": read }),
            Err(p) => p.to_json(),
        };
        Ok(match kind {
            "contract.inputs.get" => self.view(),
            "contract.inputs.set" => {
                let problems = self.set(msg).map_err(|e| e.to_string())?;
                json!({ "problems": problems, "inputs": self.view() })
            }
            "contract.parseText" => {
                let text = msg
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or("text must be text")?;
                if text.len() > MAX_TEXT {
                    return Err("That text is too long to be a contract page".to_owned());
                }
                json!({ "read": self.parse_text(text, total) })
            }
            "contract.capture" => read(self.capture(total).await),
            "contract.readPicture" => {
                let data = msg
                    .get("picture")
                    .and_then(Value::as_str)
                    .ok_or("picture must be base64 text")?;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data.trim())
                    .map_err(|_| "picture must be base64 text".to_owned())?;
                read(self.read_picture(bytes, total).await)
            }
            "contract.answerTracked" => {
                let entry = msg
                    .get("entry")
                    .and_then(Value::as_str)
                    .map(|s| EntryId(s.to_owned()));
                json!({ "entry": self.answer_tracked(entry.as_ref(), crate::portal::session::now_ms()) })
            }
            _ => return Err(format!("unknown message {kind}")),
        })
    }
}

fn read_new_lines(tail: &mut Tail, folder: &Path) -> Vec<LogEvent> {
    let mut events = Vec::new();
    tail.poll(folder, |line| events.extend(gamelog::read_line(line)));
    events
}

/// The tracked contract's details (the game's `ContractDetails` as decoded) as the ledger
/// takes them.
pub fn tracked_from(details: &Value) -> Option<TrackedContract> {
    let text = |key: &str| match details.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    };
    let count = |key: &str| {
        details
            .get(key)
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            })
            .and_then(|n| u32::try_from(n).ok())
    };
    Some(TrackedContract {
        contract_id: text("contract_id").unwrap_or_default(),
        title: text("title")?,
        giver: text("giver_name"),
        current_objective: details
            .pointer("/current_objective/text")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        objectives_completed: count("objectives_completed"),
        objectives_total: count("objectives_total"),
        ends_at_ms: text("ends_at_unix_ms").and_then(|s| s.parse().ok()),
    })
}

/// `objectives_total` of the contract telemetry tracks now, for "n of N objectives found".
pub fn objectives_total(core: &ControlCore) -> Option<u32> {
    let state = lock(core.state());
    let n = state.tracked_contract()?.get("objectives_total")?;
    n.as_u64()
        .or_else(|| n.as_str().and_then(|s| s.parse().ok()))
        .and_then(|n| u32::try_from(n).ok())
}

#[cfg(test)]
mod tests;
