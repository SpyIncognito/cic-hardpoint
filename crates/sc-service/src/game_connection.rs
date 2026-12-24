//! Settings > Game connection: where the game is (`"gameAddress"`, default `127.0.0.1:2942`), the
//! passphrase (`SC_TELEMETRY_PASSPHRASE` first, else `"gamePassphrase"`), and the game's install
//! folder for "Find it for me" (`"gameInstallFolder"`), kept in `app-settings.json`.
//!
//! The passphrase is never logged, never pushed to a page (the page learns only whether one is
//! set and where it comes from) and never sent anywhere but to the game, by the game client.

use std::fs;
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};
use tokio::sync::watch;

use sc_game::passphrase::{
    self, DEFAULT_INSTALL_FOLDER, Miss, Passphrase, PassphraseProblem, PassphraseSource,
};
use sc_game::{ConnectionProblem, DEFAULT_ADDRESS, GameClient, GameClientOptions};

use crate::app_settings::write_field;

pub const ADDRESS_FIELD: &str = "gameAddress";
pub const PASSPHRASE_FIELD: &str = "gamePassphrase";
pub const INSTALL_FIELD: &str = "gameInstallFolder";
/// The install folder last found from the running game, for when it is not running.
pub const FOUND_FIELD: &str = "gameInstallFolderFound";
const RUNNING_FOUND_FOR: std::time::Duration = std::time::Duration::from_secs(60);
const RUNNING_MISSED_FOR: std::time::Duration = std::time::Duration::from_secs(10);
const MAX_FOLDER: usize = 260;

/// CIG's warning for Local Services Access set to External (Star Citizen SDK,
/// `docs/telemetry-service.md`), in our words.
pub const UNENCRYPTED_WARNING: &str = "The game's connection is not encrypted. With Local Services Access set to External, anyone on the network path can read the passphrase and your telemetry, and with Game Telemetry Actions on they can send game actions. Use External only on a network you trust. Companion mode (Relay) is encrypted.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub address: String,
    pub passphrase: Option<String>,
    pub install_folder: String,
    /// The player typed the install folder: it wins over any folder found.
    pub typed_folder: bool,
    pub found_folder: Option<String>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            address: DEFAULT_ADDRESS.to_owned(),
            passphrase: None,
            install_folder: DEFAULT_INSTALL_FOLDER.to_owned(),
            typed_folder: false,
            found_folder: None,
        }
    }
}

/// Where the install folder in use came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallSource {
    Typed,
    Game,
    Remembered,
    Default,
}

impl InstallSource {
    pub fn text(self) -> &'static str {
        match self {
            Self::Typed => "set by you",
            Self::Game => "found from the running game",
            Self::Remembered => "found from the game when it last ran",
            Self::Default => "the default folder",
        }
    }
}

/// The install root of a running game's executable: `<install>\<channel>\Bin64\StarCitizen.exe`
/// gives `<install>`.
pub fn install_from_exe(exe: &str) -> Option<String> {
    let parts: Vec<&str> = exe.split(['\\', '/']).collect();
    let n = parts.len();
    if n < 4 || !parts[n - 2].eq_ignore_ascii_case("Bin64") {
        return None;
    }
    let sep = if exe.contains('\\') { "\\" } else { "/" };
    Some(parts[..n - 3].join(sep))
}

/// The folder to read: a folder the player typed wins; then the running game's; then the one
/// found from the game when it last ran; then the default. (The RSI Launcher's library setting
/// is not read: no documented, stable place for it on disk was found.)
pub fn resolve_install(saved: &Saved, running_exe: Option<&str>) -> (String, InstallSource) {
    if saved.typed_folder {
        return (saved.install_folder.clone(), InstallSource::Typed);
    }
    if let Some(found) = running_exe.and_then(install_from_exe) {
        return (found, InstallSource::Game);
    }
    if let Some(found) = &saved.found_folder {
        return (found.clone(), InstallSource::Remembered);
    }
    (DEFAULT_INSTALL_FOLDER.to_owned(), InstallSource::Default)
}

/// `host:port` with a port of 1 to 65535 and a host of plain letters, digits, dots, dashes, or a
/// bracketed IPv6 address.
pub fn check_address(text: &str) -> Result<String, String> {
    let text = text.trim();
    let bad = || "The game address must be host:port, such as 127.0.0.1:2942".to_owned();
    let (host, port) = text.rsplit_once(':').ok_or_else(bad)?;
    let port_ok = port.parse::<u16>().is_ok_and(|p| p > 0);
    let host_ok = if let Some(v6) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        v6.parse::<std::net::Ipv6Addr>().is_ok()
    } else {
        !host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    };
    if port_ok && host_ok {
        Ok(text.to_owned())
    } else {
        Err(bad())
    }
}

/// True for an address on this PC.
pub fn is_local(address: &str) -> bool {
    let host = address.rsplit_once(':').map_or(address, |(h, _)| h);
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The three fields of the file, read leniently: a bad one falls back to its default. A v0.1.1
/// file has none of them, so it reads as the defaults.
pub fn from_file(text: &str) -> (Saved, Vec<String>) {
    let mut saved = Saved::default();
    let mut problems = vec![];
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(text) else {
        return (saved, problems);
    };
    match obj.get(ADDRESS_FIELD) {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) => match check_address(s) {
            Ok(a) => saved.address = a,
            Err(_) => problems.push(format!(
                "{ADDRESS_FIELD} is not host:port; the default is used"
            )),
        },
        Some(_) => problems.push(format!("{ADDRESS_FIELD} must be text")),
    }
    match obj.get(PASSPHRASE_FIELD) {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) if Passphrase::parse(s).is_ok() => {
            saved.passphrase = Some(s.trim().to_owned())
        }
        // The value itself is never written to the log.
        Some(_) => problems.push(format!(
            "{PASSPHRASE_FIELD} is not a passphrase the game accepts; it is left out"
        )),
    }
    match obj.get(INSTALL_FIELD) {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) if !s.trim().is_empty() && s.len() <= MAX_FOLDER => {
            saved.install_folder = s.trim().to_owned();
            saved.typed_folder = true;
        }
        Some(_) => problems.push(format!("{INSTALL_FIELD} must be a folder path")),
    }
    if let Some(Value::String(s)) = obj.get(FOUND_FIELD).filter(|v| {
        v.as_str()
            .is_some_and(|s| !s.trim().is_empty() && s.len() <= MAX_FOLDER)
    }) {
        saved.found_folder = Some(s.trim().to_owned());
    }
    (saved, problems)
}

/// What the page says about a problem, in plain words.
pub fn problem_text(problem: ConnectionProblem, address: &str, source: PassphraseSource) -> String {
    match problem {
        ConnectionProblem::NotListening if is_local(address) => format!(
            "The game is not answering at {address}. Is Star Citizen running, with Game Telemetry set to Yes in Options > Comms, FOIP, VR & Head Tracking?"
        ),
        ConnectionProblem::NotListening => format!(
            "The game at {address} did not take the connection. It may only be accepting connections from its own PC: add the line grpc.client.server.external = 1 to the game's user.cfg, then restart the game (changing Local Services Access in the game's menu while it runs does not take effect). Or use companion mode: run Hardpoint on the game PC in Relay mode and pair this one as its companion."
        ),
        ConnectionProblem::NoPassphraseYet => "The game has no passphrase yet: set Game Telemetry to No and then Yes in the game, and copy its Game Telemetry Passphrase.".to_owned(),
        ConnectionProblem::WrongPassphrase if source == PassphraseSource::Env => "The game refused the passphrase in SC_TELEMETRY_PASSPHRASE. Set the variable to the game's Game Telemetry Passphrase and restart Hardpoint.".to_owned(),
        ConnectionProblem::WrongPassphrase => "The game refused the passphrase, or none is set. Copy the Game Telemetry Passphrase from the game and paste it here, or press Find it for me.".to_owned(),
        ConnectionProblem::LockedOut => "The game is refusing calls for a moment after wrong passphrases. Hardpoint waits and tries again.".to_owned(),
    }
}

fn source_text(source: PassphraseSource) -> &'static str {
    match source {
        PassphraseSource::Env => "from SC_TELEMETRY_PASSPHRASE",
        PassphraseSource::Setting => "from this setting",
        PassphraseSource::None => "not set",
    }
}

/// The settings and the live game client they drive.
pub struct GameConnection {
    file: Option<PathBuf>,
    saved: Mutex<Saved>,
    /// `SC_TELEMETRY_PASSPHRASE` as it was when Hardpoint started.
    variable: Option<String>,
    /// The client these settings drive; `None` when this run follows a recording or test game.
    client: Option<Arc<GameClient>>,
    /// An address given on the command line for this run, used over the saved one.
    address_override: Option<String>,
    changes: watch::Sender<u64>,
    /// When the running game was last looked for, and what was found.
    running_exe: Mutex<(Option<std::time::Instant>, Option<String>)>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl GameConnection {
    pub fn load(file: Option<&Path>) -> Saved {
        let text = file.and_then(|f| fs::read_to_string(f).ok());
        let (saved, problems) = text.as_deref().map(from_file).unwrap_or_default();
        for p in problems {
            tracing::warn!("[settings] game connection: {p}");
        }
        saved
    }

    /// The settings, and a game client built from them unless `fixed` (a recording or test
    /// game) is followed instead. Must be called inside a tokio runtime.
    pub fn new(
        file: Option<PathBuf>,
        variable: Option<String>,
        address_override: Option<String>,
        fixed: bool,
    ) -> Self {
        let saved = Self::load(file.as_deref());
        let mut this = Self {
            file,
            saved: Mutex::new(saved),
            variable,
            client: None,
            address_override,
            changes: watch::channel(0).0,
            running_exe: Mutex::new((None, None)),
        };
        if !fixed {
            let options = GameClientOptions {
                address: this.address(),
                passphrase: this.passphrase().1.ok().flatten(),
                ..GameClientOptions::default()
            };
            let client = GameClient::new(options).unwrap_or_else(|e| {
                tracing::warn!("[game] {e}; using {DEFAULT_ADDRESS}");
                GameClient::local()
            });
            this.client = Some(Arc::new(client));
        }
        this
    }

    pub fn client(&self) -> Option<&Arc<GameClient>> {
        self.client.as_ref()
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    /// The game's install folder (the one that holds LIVE) and where it came from. A folder found
    /// from the running game is remembered for when it is not running.
    pub fn install(&self) -> (PathBuf, InstallSource) {
        let running = self.running_game_exe();
        let (folder, source) = resolve_install(&lock(&self.saved), running.as_deref());
        if source == InstallSource::Game
            && lock(&self.saved).found_folder.as_deref() != Some(folder.as_str())
        {
            lock(&self.saved).found_folder = Some(folder.clone());
            if let Some(file) = &self.file
                && let Err(e) = write_field(file, FOUND_FIELD, json!(folder))
            {
                tracing::warn!("[game] the found install folder could not be saved: {e}");
            }
            self.changed();
        }
        (PathBuf::from(folder), source)
    }

    pub fn install_folder(&self) -> PathBuf {
        self.install().0
    }

    /// The running game's executable, looked up again only after a while: every minute once
    /// found, every 10 s while the game is not found.
    fn running_game_exe(&self) -> Option<String> {
        let mut cache = lock(&self.running_exe);
        let fresh = cache.0.is_some_and(|at| {
            at.elapsed()
                < if cache.1.is_some() {
                    RUNNING_FOUND_FOR
                } else {
                    RUNNING_MISSED_FOR
                }
        });
        if !fresh {
            *cache = (
                Some(std::time::Instant::now()),
                sc_capture::running_game_exe(),
            );
        }
        cache.1.clone()
    }

    pub fn address(&self) -> String {
        self.address_override
            .clone()
            .unwrap_or_else(|| lock(&self.saved).address.clone())
    }

    fn passphrase(
        &self,
    ) -> (
        PassphraseSource,
        Result<Option<Passphrase>, PassphraseProblem>,
    ) {
        let saved = lock(&self.saved).passphrase.clone();
        passphrase::resolve(self.variable.as_deref(), saved.as_deref())
    }

    fn reconnect(&self) {
        let Some(client) = &self.client else {
            return;
        };
        let passphrase = self.passphrase().1.ok().flatten();
        if let Err(e) = client.reconnect(&self.address(), passphrase) {
            tracing::warn!("[game] {e}");
        }
    }

    fn changed(&self) {
        self.changes.send_modify(|n| *n += 1);
    }

    /// The page's view: everything but the passphrase itself.
    pub fn view(&self) -> Value {
        let (folder, folder_source) = self.install();
        let saved = lock(&self.saved).clone();
        let address = self.address();
        let (source, passphrase) = self.passphrase();
        let problem = self.client.as_ref().and_then(|c| c.problem());
        json!({
            "address": address,
            "defaultAddress": DEFAULT_ADDRESS,
            "addressFixed": self.address_override.is_some(),
            "local": is_local(&address),
            "warning": UNENCRYPTED_WARNING,
            "source": source,
            "sourceText": source_text(source),
            "passphraseSet": matches!(passphrase, Ok(Some(_))),
            "passphraseProblem": passphrase.err().map(|p| p.to_string()),
            "installFolder": if saved.typed_folder { saved.install_folder.clone() } else { String::new() },
            "installInUse": folder,
            "installSource": folder_source,
            "installSourceText": folder_source.text(),
            "defaultInstallFolder": DEFAULT_INSTALL_FOLDER,
            "following": if self.client.is_some() { "game" } else { "recording" },
            "problem": problem,
            "problemText": problem.map(|p| problem_text(p, &address, source)),
        })
    }

    /// `{ address?, passphrase?, installFolder? }`: each given field is checked and saved; an
    /// empty passphrase clears the saved one.
    pub fn set(&self, msg: &Value) -> io::Result<Vec<String>> {
        let mut problems = vec![];
        let mut next = lock(&self.saved).clone();
        if let Some(v) = msg.get("address") {
            match v.as_str().map(check_address) {
                Some(Ok(a)) => next.address = a,
                Some(Err(e)) => problems.push(e),
                None => problems.push("The game address must be text".to_owned()),
            }
        }
        if let Some(v) = msg.get("passphrase") {
            match v.as_str().map(str::trim) {
                Some("") => next.passphrase = None,
                Some(text) => match Passphrase::parse(text) {
                    Ok(_) => next.passphrase = Some(text.to_owned()),
                    Err(e) => problems.push(format!("Not saved: {e}")),
                },
                None => problems.push("The passphrase must be text".to_owned()),
            }
        }
        if let Some(v) = msg.get("installFolder") {
            match v.as_str().map(str::trim) {
                Some("") => {
                    next.install_folder = DEFAULT_INSTALL_FOLDER.to_owned();
                    next.typed_folder = false;
                }
                Some(f) if f.len() <= MAX_FOLDER => {
                    next.install_folder = f.to_owned();
                    next.typed_folder = true;
                }
                _ => problems.push("The install folder must be a folder path".to_owned()),
            }
        }
        if problems.is_empty() {
            self.save(next)?;
        }
        Ok(problems)
    }

    fn save(&self, next: Saved) -> io::Result<()> {
        if let Some(file) = &self.file {
            let mut saved = lock(&self.saved);
            if saved.address != next.address {
                write_field(file, ADDRESS_FIELD, json!(next.address))?;
            }
            if saved.passphrase != next.passphrase {
                write_field(file, PASSPHRASE_FIELD, json!(next.passphrase))?;
            }
            if saved.install_folder != next.install_folder
                || saved.typed_folder != next.typed_folder
            {
                write_field(
                    file,
                    INSTALL_FIELD,
                    if next.typed_folder {
                        json!(next.install_folder)
                    } else {
                        Value::Null
                    },
                )?;
            }
            *saved = next;
        } else {
            *lock(&self.saved) = next;
        }
        self.reconnect();
        self.changed();
        Ok(())
    }

    /// "Find it for me": only on the player's press, reads the passphrase from the game's
    /// profile under the install folder and saves it as the setting. The answer says where it
    /// was found (the channel), never what it is.
    pub fn find(&self) -> io::Result<Value> {
        let folder = self.install_folder();
        match passphrase::find_in_profile(&folder) {
            Ok(found) => {
                let mut next = lock(&self.saved).clone();
                next.passphrase = Some(found.passphrase.expose_for_saving().to_owned());
                self.save(next)?;
                let env = self.passphrase().0 == PassphraseSource::Env;
                Ok(json!({
                    "found": true,
                    "channel": found.channel,
                    "text": if env {
                        format!("Found in the {} game profile and saved. SC_TELEMETRY_PASSPHRASE is set, so it is used instead until you clear it.", found.channel)
                    } else {
                        format!("Found in the {} game profile and saved.", found.channel)
                    },
                }))
            }
            Err(miss) => Ok(json!({
                "found": false,
                "miss": miss,
                "text": format!("Not found ({miss}). Paste it instead: in the game, Options > Comms, FOIP, VR & Head Tracking, click Game Telemetry Passphrase to copy it.{}",
                    if miss == Miss::NoInstall { " Or set the install folder to where Star Citizen is installed (the folder that holds LIVE)." } else { "" }),
            })),
        }
    }

    /// Tells the pages when the client's problem changes.
    pub async fn watch_problems(self: Arc<Self>, mut closing: watch::Receiver<bool>) {
        let Some(mut problems) = self.client.as_ref().map(|c| c.on_problem()) else {
            return;
        };
        loop {
            tokio::select! {
                changed = problems.changed() => if changed.is_err() { return },
                _ = closing.changed() => return,
            }
            self.changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app-settings.json as Hardpoint v0.1.1 wrote it (no game connection fields).
    pub(crate) const V0_1_1: &str = include_str!("../tests/fixtures/app-settings-v0.1.1.json");

    #[test]
    fn the_install_folder_comes_from_the_typed_one_the_game_the_last_found_then_the_default() {
        let exe = r"D:\Games\StarCitizen\LIVE\Bin64\StarCitizen.exe";
        assert_eq!(
            install_from_exe(exe).as_deref(),
            Some(r"D:\Games\StarCitizen")
        );
        assert_eq!(
            install_from_exe(r"C:\Games\StarCitizen.exe"),
            None,
            "not under Bin64"
        );
        let mut saved = Saved::default();
        assert_eq!(
            resolve_install(&saved, None),
            (DEFAULT_INSTALL_FOLDER.to_owned(), InstallSource::Default)
        );
        assert_eq!(resolve_install(&saved, Some(exe)).1, InstallSource::Game);
        saved.found_folder = Some(r"D:\Games\StarCitizen".into());
        assert_eq!(resolve_install(&saved, None).1, InstallSource::Remembered);
        // A folder the player typed wins over all of them, the running game's included.
        let (s2, _) = from_file(r#"{ "gameInstallFolder": "E:\\SC" }"#);
        saved.install_folder = s2.install_folder;
        saved.typed_folder = s2.typed_folder;
        assert_eq!(
            resolve_install(&saved, Some(exe)),
            (r"E:\SC".to_owned(), InstallSource::Typed)
        );
        let (s3, _) = from_file(r#"{ "gameInstallFolderFound": "F:\\SC" }"#);
        assert_eq!(
            (s3.typed_folder, s3.found_folder.as_deref()),
            (false, Some(r"F:\SC"))
        );
    }

    /// A made-up passphrase of the game's shape, built at run time so the source holds no literal
    /// credential.
    fn made_up_passphrase(seed: u8) -> String {
        (0..3u8)
            .map(|i| char::from(b'a' + (seed + i * 7) % 26).to_string().repeat(5))
            .collect::<Vec<_>>()
            .join("-")
    }

    #[test]
    fn a_v0_1_1_settings_file_reads_as_the_defaults() {
        assert_eq!(from_file(V0_1_1), (Saved::default(), vec![]));
    }

    #[test]
    fn bad_fields_fall_back_without_logging_the_value() {
        // Not printable ASCII, so refused; its ASCII part must not reach the problems.
        let tail = made_up_passphrase(11);
        let file = json!({ "gameAddress": "nope", "gamePassphrase": format!("caf\u{e9}-{tail}"), "gameInstallFolder": 3 });
        let (saved, problems) = from_file(&file.to_string());
        assert_eq!(saved, Saved::default());
        assert_eq!(problems.len(), 3);
        assert!(problems.iter().all(|p| !p.contains(&tail)));
    }

    #[test]
    fn addresses() {
        assert_eq!(
            check_address(" 198.51.100.20:2942 "),
            Ok("198.51.100.20:2942".to_owned())
        );
        assert!(check_address("[::1]:2942").is_ok());
        assert!(check_address("game-pc.lan:2942").is_ok());
        for bad in [
            "",
            "127.0.0.1",
            "127.0.0.1:0",
            "127.0.0.1:99999",
            "a b:1",
            "http://x:1",
        ] {
            assert!(check_address(bad).is_err(), "{bad}");
        }
        assert!(is_local("127.0.0.1:2942") && is_local("localhost:1") && is_local("[::1]:2942"));
        assert!(!is_local("198.51.100.20:2942"));
    }

    #[test]
    fn the_remote_not_listening_text_offers_external_and_companion_mode() {
        let text = problem_text(
            ConnectionProblem::NotListening,
            "198.51.100.20:2942",
            PassphraseSource::Setting,
        );
        assert!(
            text.contains("own PC")
                && text.contains("restart the game")
                && text.contains("does not take effect")
        );
        assert!(text.contains("grpc.client.server.external = 1") && text.contains("companion"));
        let local = problem_text(
            ConnectionProblem::NotListening,
            "127.0.0.1:2942",
            PassphraseSource::Setting,
        );
        assert!(!local.contains("External"));
    }

    #[tokio::test]
    async fn the_view_never_carries_the_passphrase_and_greys_for_the_variable() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("app-settings.json");
        fs::write(&file, V0_1_1).unwrap();
        let c = GameConnection::new(Some(file.clone()), None, None, false);
        let pass = made_up_passphrase(1);
        assert!(
            c.set(&json!({ "passphrase": pass, "address": "198.51.100.20:2942" }))
                .unwrap()
                .is_empty()
        );
        let view = c.view().to_string();
        assert!(!view.contains(&pass), "{view}");
        assert_eq!(c.view()["source"], "setting");
        assert_eq!(c.view()["passphraseSet"], true);
        assert_eq!(c.view()["local"], false);
        // The other fields of the file are kept.
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("Old Betsy") && text.contains("198.51.100.20:2942"));
        assert_eq!(
            GameConnection::load(Some(&file)).passphrase.as_deref(),
            Some(pass.as_str())
        );

        let env = GameConnection::new(Some(file), Some("from-env".to_owned()), None, true);
        assert_eq!(env.view()["source"], "env");
        assert_eq!(env.view()["sourceText"], "from SC_TELEMETRY_PASSPHRASE");
        assert!(!env.view().to_string().contains("from-env"));
    }

    #[tokio::test]
    async fn find_saves_what_the_profile_has_or_says_to_paste() {
        let dir = tempfile::tempdir().unwrap();
        let c = GameConnection::new(None, None, None, true);
        let folder = dir.path().join("StarCitizen");
        c.set(&json!({ "installFolder": folder.to_string_lossy() }))
            .unwrap();
        let miss = c.find().unwrap();
        assert_eq!(miss["found"], false);
        assert!(miss["text"].as_str().unwrap().contains("Paste it"));
        let profile = folder.join("LIVE/USER/Client/0/Profiles/default");
        fs::create_dir_all(&profile).unwrap();
        fs::write(
            profile.join("attributes.xml"),
            r#"<Attributes Version="35"><Attr name="GameTelemetryPassphrase" value="from-profile"/></Attributes>"#,
        )
        .unwrap();
        let found = c.find().unwrap();
        assert_eq!(
            (found["found"].clone(), found["channel"].clone()),
            (json!(true), json!("LIVE"))
        );
        assert!(!found.to_string().contains("from-profile"));
        assert_eq!(c.view()["passphraseSet"], true);
    }
}
