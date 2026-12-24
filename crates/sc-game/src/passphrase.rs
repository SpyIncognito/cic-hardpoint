//! The game telemetry passphrase: where it comes from, and the one place that reads it out of the
//! game's player profile. The value is sent only as `authorization: Bearer <passphrase>` to the
//! game (see `client.rs`); it has no `Display`, its `Debug` shows only its length, and it is never
//! serialized.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Serialize;

/// Read first: a passphrase in this variable wins over the saved setting.
pub const PASSPHRASE_VARIABLE: &str = "SC_TELEMETRY_PASSPHRASE";

/// The game's limit (Star Citizen SDK, `docs/telemetry-service.md`): up to 128 printable ASCII
/// characters, with no space at either end.
pub const MAX_PASSPHRASE: usize = 128;

#[derive(Clone, PartialEq, Eq)]
pub struct Passphrase(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PassphraseProblem {
    #[error("the passphrase is empty")]
    Empty,
    #[error("the passphrase is longer than {MAX_PASSPHRASE} characters")]
    TooLong,
    #[error("the passphrase must be printable ASCII characters only")]
    NotAscii,
}

impl Passphrase {
    /// Spaces at either end are dropped, as a paste often carries them.
    pub fn parse(text: &str) -> Result<Self, PassphraseProblem> {
        let text = text.trim();
        if text.is_empty() {
            return Err(PassphraseProblem::Empty);
        }
        if !text.bytes().all(|b| (0x20..0x7f).contains(&b)) {
            return Err(PassphraseProblem::NotAscii);
        }
        if text.len() > MAX_PASSPHRASE {
            return Err(PassphraseProblem::TooLong);
        }
        Ok(Self(text.to_owned()))
    }

    /// The `authorization` header value. Only the game client calls this.
    pub(crate) fn bearer(&self) -> String {
        format!("Bearer {}", self.0)
    }

    /// For the settings file on this PC only.
    pub fn expose_for_saving(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<passphrase, {} characters>", self.0.len())
    }
}

/// Where the passphrase in use came from, as Settings shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PassphraseSource {
    /// The `SC_TELEMETRY_PASSPHRASE` variable.
    Env,
    /// The saved setting (typed, pasted or found in the game profile).
    Setting,
    /// None yet.
    None,
}

/// The variable first, else the saved setting. A variable that is set but not a valid
/// passphrase still wins, so the setting does not look ignored for a stale variable: it is
/// reported as the problem.
pub fn resolve(
    variable: Option<&str>,
    saved: Option<&str>,
) -> (
    PassphraseSource,
    Result<Option<Passphrase>, PassphraseProblem>,
) {
    if let Some(v) = variable.filter(|v| !v.trim().is_empty()) {
        return (PassphraseSource::Env, Passphrase::parse(v).map(Some));
    }
    match saved.filter(|s| !s.trim().is_empty()) {
        Some(s) => (PassphraseSource::Setting, Passphrase::parse(s).map(Some)),
        None => (PassphraseSource::None, Ok(None)),
    }
}

/// The variable's value in this process, if set.
pub fn variable() -> Option<String> {
    std::env::var(PASSPHRASE_VARIABLE).ok()
}

/// Where the RSI Launcher installs the game by default; each folder in it is a channel (LIVE,
/// PTU, EPTU, ...).
pub const DEFAULT_INSTALL_FOLDER: &str = r"C:\Program Files\Roberts Space Industries\StarCitizen";

/// The attribute the game keeps the passphrase in. From CIG's own StarDeck plugin
/// (`cig-oss/sc-stardeck-plugin`, which reads the same file); the SDK docs say only that the
/// game "saves it in your profile". Not yet checked on a player's PC.
const ATTRIBUTE: &str = "GameTelemetryPassphrase";

/// A passphrase found in a profile, and which channel's profile held it. The file path is not
/// kept, so nothing about the player's folders is shown either.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub passphrase: Passphrase,
    /// The channel folder's name, such as LIVE.
    pub channel: String,
}

/// Why nothing was found; each says to paste it instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum Miss {
    #[error("no Star Citizen install in that folder")]
    NoInstall,
    #[error("no game profile in the install")]
    NoProfile,
    #[error("the game profile has no passphrase (turn Game Telemetry on in the game first)")]
    NoPassphrase,
    #[error("the passphrase in the game profile is not one the game would accept")]
    Invalid,
}

/// What one profile file says.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Lookup {
    Found(Passphrase),
    Missing,
    Invalid,
}

fn child_named(dir: &Path, name: &str) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|e| e.path())
}

/// Every channel's `USER/Client/<n>/Profiles/default/attributes.xml` under the install folder,
/// newest modified first, with the channel's name. Folder names match in any case.
fn profile_files(install: &Path) -> Vec<(String, PathBuf)> {
    let Ok(channels) = fs::read_dir(install) else {
        return Vec::new();
    };
    let mut files: Vec<(Option<SystemTime>, String, PathBuf)> = Vec::new();
    for channel in channels.flatten().filter(|c| c.path().is_dir()) {
        let name = channel.file_name().to_string_lossy().into_owned();
        let Some(clients) =
            child_named(&channel.path(), "USER").and_then(|user| child_named(&user, "Client"))
        else {
            continue;
        };
        let Ok(clients) = fs::read_dir(clients) else {
            continue;
        };
        for client in clients.flatten() {
            let file = child_named(&client.path(), "Profiles")
                .and_then(|p| child_named(&p, "default"))
                .and_then(|d| child_named(&d, "attributes.xml"))
                .filter(|f| f.is_file());
            if let Some(file) = file {
                let modified = fs::metadata(&file).and_then(|m| m.modified()).ok();
                files.push((modified, name.clone(), file));
            }
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
    files.into_iter().map(|(_, c, f)| (c, f)).collect()
}

/// Reads the passphrase out of the game's profile: only on the player's press, only that one
/// attribute. The newest profile with a valid one wins.
pub fn find_in_profile(install: &Path) -> Result<Found, Miss> {
    if !install.is_dir() {
        return Err(Miss::NoInstall);
    }
    let mut saw_profile = false;
    let mut saw_invalid = false;
    for (channel, file) in profile_files(install) {
        let Ok(xml) = fs::read_to_string(&file) else {
            continue;
        };
        saw_profile = true;
        match lookup(&xml) {
            Lookup::Found(passphrase) => {
                return Ok(Found {
                    passphrase,
                    channel,
                });
            }
            Lookup::Invalid => saw_invalid = true,
            Lookup::Missing => {}
        }
    }
    Err(match (saw_profile, saw_invalid) {
        (false, _) => Miss::NoProfile,
        (true, true) => Miss::Invalid,
        (true, false) => Miss::NoPassphrase,
    })
}

/// The `value` of the element whose `name` is the passphrase attribute; malformed XML reads as
/// missing.
fn lookup(xml: &str) -> Lookup {
    for tag in xml.split('<').skip(1) {
        let Some(tag) = tag.split('>').next() else {
            continue;
        };
        let attrs = attributes(tag);
        if attrs.iter().any(|(k, v)| *k == "name" && v == ATTRIBUTE) {
            let Some((_, value)) = attrs.iter().find(|(k, _)| *k == "value") else {
                return Lookup::Missing;
            };
            return match Passphrase::parse(value) {
                Ok(p) => Lookup::Found(p),
                Err(PassphraseProblem::Empty) => Lookup::Missing,
                Err(_) => Lookup::Invalid,
            };
        }
    }
    Lookup::Missing
}

/// `key="value"` pairs of one tag (either quote), with the values unescaped.
fn attributes(tag: &str) -> Vec<(&str, String)> {
    let mut out = Vec::new();
    let mut rest = tag;
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].split_whitespace().last().unwrap_or_default();
        let after = rest[eq + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            break;
        };
        let Some(end) = after[1..].find(quote) else {
            break;
        };
        out.push((key, unescape(&after[1..=end])));
        rest = &after[end + 2..];
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        let Some(semi) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..semi];
        let ch = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=semi]),
        }
        rest = &tail[semi + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs(rows: &str) -> String {
        format!("<Attributes Version=\"35\">\n {rows}\n</Attributes>\n")
    }

    /// A made-up passphrase of the game's shape, built at run time so the source holds no literal
    /// credential.
    fn made_up_passphrase(seed: u8) -> String {
        (0..2u8)
            .map(|i| char::from(b'a' + (seed + i * 7) % 26).to_string().repeat(5))
            .collect::<Vec<_>>()
            .join("-")
    }

    #[test]
    fn debug_never_shows_the_value() {
        let phrase = made_up_passphrase(5);
        let p = Passphrase::parse(&format!("  {phrase}  ")).unwrap();
        assert_eq!(phrase.len(), 11);
        assert_eq!(format!("{p:?}"), "<passphrase, 11 characters>");
        assert_eq!(p.bearer(), format!("Bearer {phrase}"));
    }

    #[test]
    fn the_variable_wins_over_the_setting() {
        let (source, p) = resolve(Some("from-env"), Some("saved"));
        assert_eq!(source, PassphraseSource::Env);
        assert_eq!(p.unwrap().unwrap().expose_for_saving(), "from-env");
        let (source, p) = resolve(Some("  "), Some("saved"));
        assert_eq!(source, PassphraseSource::Setting);
        assert_eq!(p.unwrap().unwrap().expose_for_saving(), "saved");
        assert_eq!(resolve(None, None), (PassphraseSource::None, Ok(None)));
        assert_eq!(
            resolve(Some("bad é"), Some("saved")),
            (PassphraseSource::Env, Err(PassphraseProblem::NotAscii))
        );
        assert_eq!(
            Passphrase::parse(&"x".repeat(129)),
            Err(PassphraseProblem::TooLong)
        );
    }

    #[test]
    fn reads_the_attribute_and_its_entities() {
        let xml = attrs(
            "<Attr name=\"Other\" value=\"x\"/>\n <Attr name=\"GameTelemetryPassphrase\" value=\"a&amp;b&lt;c&#62;d&#x21;\"/>",
        );
        assert_eq!(
            lookup(&xml),
            Lookup::Found(Passphrase::parse("a&b<c>d!").unwrap())
        );
        let swapped = attrs("<Attr value='v-1' name='GameTelemetryPassphrase' />");
        assert_eq!(
            lookup(&swapped),
            Lookup::Found(Passphrase::parse("v-1").unwrap())
        );
    }

    #[test]
    fn blank_missing_non_ascii_and_malformed() {
        let blank = attrs("<Attr name=\"GameTelemetryPassphrase\" value=\"  \"/>");
        assert_eq!(lookup(&blank), Lookup::Missing);
        assert_eq!(
            lookup(&attrs("<Attr name=\"Other\" value=\"x\"/>")),
            Lookup::Missing
        );
        let accented = attrs("<Attr name=\"GameTelemetryPassphrase\" value=\"pilot-\u{e9}\"/>");
        assert_eq!(lookup(&accented), Lookup::Invalid);
        let escaped = attrs("<Attr name=\"GameTelemetryPassphrase\" value=\"pilot-&#233;\"/>");
        assert_eq!(lookup(&escaped), Lookup::Invalid);
        assert_eq!(lookup("<Attributes><Attr name=\"Game"), Lookup::Missing);
        assert_eq!(lookup("</Attr><<"), Lookup::Missing);
    }

    fn profile(root: &Path, parts: &[&str], xml: &str) {
        let dir = parts.iter().fold(root.to_owned(), |d, p| d.join(p));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("attributes.xml"), xml).unwrap();
    }

    #[test]
    fn searches_every_channel_newest_first_in_any_case() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(find_in_profile(&root.join("nope")), Err(Miss::NoInstall));
        assert_eq!(find_in_profile(root), Err(Miss::NoProfile));
        let row = |v: &str| {
            attrs(&format!(
                "<Attr name=\"GameTelemetryPassphrase\" value=\"{v}\"/>"
            ))
        };
        profile(
            root,
            &["LIVE", "USER", "Client", "0", "Profiles", "default"],
            &attrs(""),
        );
        assert_eq!(find_in_profile(root), Err(Miss::NoPassphrase));
        profile(
            root,
            &["PTU", "user", "client", "0", "profiles", "Default"],
            &row("from-ptu"),
        );
        let found = find_in_profile(root).unwrap();
        assert_eq!(
            (found.channel.as_str(), found.passphrase.expose_for_saving()),
            ("PTU", "from-ptu")
        );
        // A newer LIVE profile wins.
        std::thread::sleep(std::time::Duration::from_millis(20));
        profile(
            root,
            &["LIVE", "USER", "Client", "0", "Profiles", "default"],
            &row("from-live"),
        );
        assert_eq!(find_in_profile(root).unwrap().channel, "LIVE");
        // Another profile folder than default is not read.
        let other = tempfile::tempdir().unwrap();
        profile(
            other.path(),
            &["LIVE", "USER", "Client", "0", "Profiles", "other"],
            &row("x"),
        );
        assert_eq!(find_in_profile(other.path()), Err(Miss::NoProfile));
        let bad = tempfile::tempdir().unwrap();
        profile(
            bad.path(),
            &["LIVE", "USER", "Client", "0", "Profiles", "default"],
            &row("caf\u{e9}"),
        );
        assert_eq!(find_in_profile(bad.path()), Err(Miss::Invalid));
    }
}
