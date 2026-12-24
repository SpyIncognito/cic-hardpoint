//! Debug logging (spec section 4): every action a page triggers, what was sent to the game and
//! its reply, or Hardpoint's own refusal and why, and every data read with its value, as plain
//! text lines in hardpoint-debug.log in the settings folder. Off by default. It stays on this
//! machine: never sent to the fleet, the relay or a companion, and a companion cannot turn it on.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use serde_json::Value;

use crate::app_settings;

pub const LOG_FILE: &str = "hardpoint-debug.log";
/// The app-settings.json field that keeps the setting.
pub const SETTING: &str = "debugMode";
/// The log rolls over to `.1` past this size.
pub const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
/// Longer texts (a game reply, a value) are cut to this many characters.
const MAX_TEXT: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A page triggered an action: what it names.
    Press,
    /// What Hardpoint sent to the game.
    Sent,
    /// The game's answer to what was sent.
    Reply,
    /// Hardpoint refused it before the game saw it.
    Refused,
    /// A widget read a telemetry path.
    Read,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Self::Press => "press",
            Self::Sent => "sent",
            Self::Reply => "reply",
            Self::Refused => "refused",
            Self::Read => "read",
        }
    }
}

/// The widget, type, control, state and text box a page message names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Where(String);

impl Where {
    pub fn of(msg: &Value) -> Self {
        let s = |k: &str| msg.get(k).and_then(Value::as_str).map(cut);
        let parts: Vec<String> = [
            s("widget"),
            s("look")
                .or_else(|| s("widgetType"))
                .map(|t| format!("type {t}")),
            s("control").map(|c| format!("control {c}")),
            s("state")
                .or_else(|| s("press"))
                .map(|t| format!("state {t}")),
            s("box").map(|b| format!("box {b}")),
        ]
        .into_iter()
        .flatten()
        .collect();
        Self(parts.join(", "))
    }
}

tokio::task_local! {
    /// The widget a page press came from, for the actions it sends.
    pub static AT: Where;
}

/// The widget of the press being handled on this task, if a page named one.
pub fn current() -> Where {
    AT.try_with(Clone::clone).unwrap_or_default()
}

#[derive(Debug)]
pub struct DebugLog {
    on: AtomicBool,
    log: Option<PathBuf>,
    settings: Option<PathBuf>,
    file: Mutex<Option<File>>,
}

impl DebugLog {
    /// Reads the setting from app-settings.json in `settings_dir`; with no folder it starts off
    /// and logs to no file.
    pub fn new(settings_dir: Option<&Path>) -> Self {
        let settings = settings_dir.map(|d| d.join(app_settings::FILE));
        let on = settings
            .as_deref()
            .and_then(|f| fs::read_to_string(f).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get(SETTING).and_then(Value::as_bool))
            .unwrap_or(false);
        Self {
            on: AtomicBool::new(on),
            log: settings_dir.map(|d| d.join(LOG_FILE)),
            settings,
            file: Mutex::new(None),
        }
    }

    pub fn on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Turns debug logging on or off and keeps the setting.
    pub fn set(&self, on: bool) -> io::Result<()> {
        self.on.store(on, Ordering::Relaxed);
        if !on {
            *lock(&self.file) = None;
        }
        match &self.settings {
            Some(f) => app_settings::write_field(f, SETTING, Value::Bool(on)),
            None => Ok(()),
        }
    }

    /// Writes one line while debug logging is on: time, kind, the widget, then what happened.
    pub fn record(&self, kind: Kind, at: &Where, detail: &str) {
        if !self.on() {
            return;
        }
        let Some(path) = &self.log else { return };
        let time = utc(crate::fleet::card::now_ms());
        let at = if at.0.is_empty() { "-" } else { &at.0 };
        let line = format!("{time} {} [{at}] {}", kind.word(), cut(detail)).replace('\n', " ");
        let mut file = lock(&self.file);
        if fs::metadata(path).is_ok_and(|m| m.len() + line.len() as u64 > MAX_LOG_BYTES) {
            *file = None;
            // A log that cannot be moved aside (locked, say) starts over, so the cap holds; one
            // that cannot be emptied either is not written.
            if fs::rename(path, path.with_extension("log.1")).is_err()
                && fs::File::create(path).is_err()
            {
                return;
            }
        }
        if file.is_none() {
            *file = OpenOptions::new().create(true).append(true).open(path).ok();
        }
        if let Some(f) = file.as_mut()
            && writeln!(f, "{line}").is_err()
        {
            *file = None;
        }
    }
}

/// Unix milliseconds as `2026-12-24 18:05:09.123Z`.
fn utc(ms: i64) -> String {
    let (days, ms) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    // Howard Hinnant's days_from_civil, inverted.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, sec) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60);
    format!(
        "{year:04}-{month:02}-{day:02} {h:02}:{m:02}:{sec:02}.{:03}Z",
        ms % 1000
    )
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => format!("{}...", &text[..at]),
        None => text.to_owned(),
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(dir: &Path) -> Vec<String> {
        fs::read_to_string(dir.join(LOG_FILE))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn it_writes_only_while_on_and_keeps_the_setting() {
        let dir = tempfile::tempdir().unwrap();
        let log = DebugLog::new(Some(dir.path()));
        assert!(!log.on(), "off by default");
        let at = Where::of(&json!({ "widget": "gear", "look": "rocker", "state": "on" }));
        log.record(Kind::Sent, &at, "v_toggle_landing_system");
        assert!(lines(dir.path()).is_empty(), "nothing is written while off");
        log.set(true).unwrap();
        log.record(Kind::Sent, &at, "v_toggle_landing_system");
        log.record(Kind::Reply, &at, "ok");
        let got = lines(dir.path());
        assert_eq!(got.len(), 2);
        assert!(
            got[0].ends_with("sent [gear, type rocker, state on] v_toggle_landing_system"),
            "{got:?}"
        );
        assert!(
            DebugLog::new(Some(dir.path())).on(),
            "kept in app-settings.json"
        );
        log.set(false).unwrap();
        log.record(Kind::Reply, &at, "ok");
        assert_eq!(lines(dir.path()).len(), 2);
        assert!(!DebugLog::new(Some(dir.path())).on());
    }

    #[test]
    fn times_are_utc() {
        assert_eq!(utc(0), "1970-01-01 00:00:00.000Z");
        assert_eq!(utc(1_798_135_509_123), "2026-12-24 18:05:09.123Z");
    }

    #[test]
    fn the_log_rolls_over_at_its_cap() {
        let dir = tempfile::tempdir().unwrap();
        let log = DebugLog::new(Some(dir.path()));
        log.set(true).unwrap();
        let long = "x".repeat(2000);
        for _ in 0..6000 {
            log.record(Kind::Read, &Where::default(), &long);
        }
        assert!(lines(dir.path())[0].len() < 500, "long texts are cut");
        let size = fs::metadata(dir.path().join(LOG_FILE)).unwrap().len();
        assert!(size <= MAX_LOG_BYTES, "{size}");
        assert!(dir.path().join("hardpoint-debug.log.1").exists());
    }

    #[test]
    fn the_cap_holds_when_the_log_cannot_be_moved_aside() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the old log would go makes the rename fail.
        fs::create_dir(dir.path().join("hardpoint-debug.log.1")).unwrap();
        let log = DebugLog::new(Some(dir.path()));
        log.set(true).unwrap();
        let long = "x".repeat(2000);
        for _ in 0..6000 {
            log.record(Kind::Read, &Where::default(), &long);
        }
        let size = fs::metadata(dir.path().join(LOG_FILE)).unwrap().len();
        assert!(size <= MAX_LOG_BYTES, "{size}");
        assert!(size > 0, "it starts over and goes on writing");
    }
}
