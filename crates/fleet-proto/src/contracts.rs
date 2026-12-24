//! The contract board (fleet-proto 0.6.0, the `contracts` and `ask` capabilities): an owner
//! shares one cargo contract at a time to everyone in a CIC event, and others may ask an owner
//! to share a contract in game.
//!
//! - **Not a card field.** A share goes to every member of the event, not to a seat-based
//!   audience, so it is its own message and [`crate::CARD_SCHEMA`] does not change.
//! - **Only to a side that offered the capability.** An older side drops the connection on a
//!   message type it does not know, so every message here goes only over a connection whose
//!   welcome lists `contracts` (board messages) or `ask` (ask messages).
//! - **Names only.** A step names its places; [`Location`] carries the game's place and quantum
//!   destination names and an arrival time, never coordinates or a distance.
//! - **The relay stamps the owner** (`owner`, `handle`, `unit`) from the sender's connection and
//!   never takes them from the sender, and `awaySinceMs` while the owner's link is down
//!   (0.6.1).

use serde::{Deserialize, Serialize};

use crate::structure::MemberId;

/// Shared contracts per owner at once.
pub const MAX_SHARES: usize = 8;
/// Steps per shared contract.
pub const MAX_STEPS: usize = 24;
/// Characters in a title.
pub const MAX_TITLE: usize = 60;
/// Characters in a place name, a commodity, a giver, a ship's class, module or name.
pub const MAX_NAME: usize = 40;
/// Characters in a location's place: up to two of the game's place names.
pub const MAX_PLACE: usize = 2 * MAX_NAME + 3;
/// A `contractShare` or `contractProgress` line longer than this is refused.
pub const MAX_SHARE_BYTES: usize = 8 * 1024;
/// Share and progress messages per connection: a burst, then a steady rate, as cards.
pub const SHARE_BURST: u32 = 20;
pub const SHARES_PER_SEC: u32 = 10;
/// An open ask ends with "no answer" after this.
pub const ASK_MS: i64 = 10 * 60 * 1000;
/// After "not now" the same asker may ask for the same contract again after this.
pub const NOT_NOW_MS: i64 = 10 * 60 * 1000;
/// Asks an owner is shown at once; more wait in a queue of [`ASKS_QUEUED`], then "busy".
pub const ASKS_SHOWN: usize = 3;
pub const ASKS_QUEUED: usize = 10;
/// An owner whose link went down keeps their rows this long, marked `awaySinceMs`; back in time
/// (by member id) they are theirs as before, else they go (0.6.1).
pub const AWAY_MS: i64 = 2 * 60 * 1000;
/// Asks per asker per minute, across owners.
pub const ASKS_PER_MINUTE: u32 = 10;

/// A step's state: the owner's own "loaded" tap, or delivered by the game's log or by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StepState {
    Todo,
    Loaded,
    Delivered,
    /// A newer side's state; refused by [`ContractShare::check`].
    #[serde(other)]
    Other,
}

/// What the closed row shows: the first that holds, from the top (design section 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContractStatus {
    Done,
    /// In quantum travel, while the owner's telemetry is fresh.
    Traveling,
    Delivering,
    Loading,
    Todo,
    #[serde(other)]
    Other,
}

/// The contract's type, worked out from its steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContractKind {
    /// One pickup, one drop.
    Direct,
    /// One pickup, several drops.
    MultiDrop,
    /// Several pickups, one drop.
    MultiPickup,
    Mixed,
    #[serde(other)]
    Other,
}

impl ContractKind {
    /// The type from the distinct pickup and drop places of the steps; unknown places count as
    /// one place each way.
    pub fn of<'a>(steps: impl IntoIterator<Item = (Option<&'a str>, Option<&'a str>)>) -> Self {
        let mut pickups = Vec::new();
        let mut drops = Vec::new();
        for (p, d) in steps {
            if !pickups.contains(&p) {
                pickups.push(p);
            }
            if !drops.contains(&d) {
                drops.push(d);
            }
        }
        match (pickups.len() <= 1, drops.len() <= 1) {
            (true, true) => Self::Direct,
            (true, false) => Self::MultiDrop,
            (false, true) => Self::MultiPickup,
            (false, false) => Self::Mixed,
        }
    }
}

/// The ship and module the contract is planned on in the Cargo tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShipRef {
    /// The ship's name as the Cargo tab lists it.
    pub class: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// The ship's own name, when the player gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// The step's id in the owner's ledger, stable across edits.
    pub id: u32,
    /// Its number as the owner's Cargo tab shows it, from 1.
    pub n: u32,
    pub commodity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scu: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pickup: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop: Option<String>,
    pub state: StepState,
}

/// A step's state in a [`ContractProgress`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepMark {
    pub id: u32,
    pub state: StepState,
}

/// The owner's location and heading, present only while the owner's tick "Include my location
/// and heading on my shared contracts" is on. With the tick on and the owner's telemetry stale,
/// it is present with nothing in it: the board says "not known" rather than "not shared".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// The game's place names, as `location.place` uses them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// The quantum destination's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// When the owner arrives there, worked out once per destination on the owner's PC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrives_at_ms: Option<i64>,
}

/// The whole contract: owner to relay on Share to CIC and on Update CIC; relay to each member
/// that offered `contracts`, stamped with the owner, one message per share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractShare {
    /// Random per share, never the game's contract id.
    pub share: String,
    /// Stamped by the relay: the owner's member id, CIC handle and unit name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<MemberId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub letter: String,
    pub title: String,
    /// The contract's type; on the wire `kind`, since `type` is the message tag.
    pub kind: ContractKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub giver: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ship: Option<ShipRef>,
    pub status: ContractStatus,
    pub steps: Vec<Step>,
    pub done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    /// Stamped by the relay while the owner's link is down: when it went, ms since the epoch on
    /// the relay's clock. The row goes [`AWAY_MS`] after it unless the owner is back. A side
    /// before 0.6.1 ignores it.
    #[serde(
        default,
        rename = "awaySinceMs",
        skip_serializing_if = "Option::is_none"
    )]
    pub away_since_ms: Option<u64>,
}

/// Marks only, owner to relay, for step ids the row already has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractProgress {
    pub share: String,
    pub steps: Vec<StepMark>,
    pub status: ContractStatus,
    pub done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
}

/// The owner's answer to an ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OwnerAnswer {
    Share,
    NotNow,
    Mute,
    #[serde(other)]
    Other,
}

/// What the asker is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AskerAnswer {
    /// "Sharing now: accept it in game".
    Share,
    /// "Not now": ask again in 10 minutes.
    NotNow,
    /// Ten minutes passed, or the share went.
    NoAnswer,
    /// The owner muted asks for the event.
    NotTaking,
    /// "Busy, try later": the owner's queue is full, or the asker asks too fast.
    Busy,
    #[serde(other)]
    Other,
}

/// Why the relay did not put a share on the board (`contractRefused`, 0.6.1). For a new share
/// id, or a resend after a reconnect when the owner already has [`MAX_SHARES`] confirmed rows;
/// any other update to a row on the board is never refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShareRefusal {
    /// The event's board holds the relay's most rows: "CIC board is full".
    BoardFull,
    /// The owner shares [`MAX_SHARES`] already: "share limit reached".
    ShareLimit,
    /// A newer relay's reason.
    #[serde(other)]
    Other,
}

/// A share id: 8 to 64 of `A-Z a-z 0-9 _ -`.
pub fn is_share_id(s: &str) -> bool {
    (8..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A new random share id.
pub fn new_share_id() -> Result<String, getrandom::Error> {
    use base64::Engine;
    let mut b = [0u8; 16];
    getrandom::fill(&mut b)?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b))
}

fn text_ok(s: &str, max: usize) -> bool {
    (1..=max).contains(&s.chars().count())
        && !s.chars().any(|c| c.is_control() || c == '<' || c == '>')
}

fn opt_ok(s: Option<&str>, max: usize) -> bool {
    s.is_none_or(|s| text_ok(s, max))
}

/// `s` as a sender puts it in a share: control characters and `<` `>` dropped, spaces trimmed,
/// cut to `max` characters with a trailing ellipsis.
pub fn clean(s: &str, max: usize) -> String {
    let s: String = s
        .chars()
        .filter(|c| !c.is_control() && *c != '<' && *c != '>')
        .collect();
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out = out.trim_end().to_owned();
    out.push('…');
    out
}

impl Location {
    pub fn check(&self) -> Result<(), &'static str> {
        if !opt_ok(self.place.as_deref(), MAX_PLACE) || !opt_ok(self.heading.as_deref(), MAX_NAME) {
            return Err("a location is names only, within their length");
        }
        Ok(())
    }
}

fn status_ok(s: ContractStatus) -> bool {
    s != ContractStatus::Other
}

impl ContractShare {
    /// The shape rules the relay applies before it takes or forwards a share.
    pub fn check(&self) -> Result<(), &'static str> {
        if !is_share_id(&self.share) {
            return Err("a share id is 8 to 64 of A-Z a-z 0-9 _ -");
        }
        if !(1..=4).contains(&self.letter.len())
            || !self.letter.bytes().all(|b| b.is_ascii_uppercase())
        {
            return Err("a letter is A to ZZZZ");
        }
        if !text_ok(&self.title, MAX_TITLE) {
            return Err("a title is 1 to 60 characters of plain text");
        }
        if self.kind == ContractKind::Other || !status_ok(self.status) {
            return Err("an unknown type or status");
        }
        if !opt_ok(self.giver.as_deref(), MAX_NAME) {
            return Err("a giver is at most 40 characters of plain text");
        }
        if let Some(ship) = &self.ship
            && (!text_ok(&ship.class, MAX_NAME)
                || !opt_ok(ship.module.as_deref(), MAX_NAME)
                || !opt_ok(ship.name.as_deref(), MAX_NAME))
        {
            return Err("a ship is names of at most 40 characters");
        }
        if self.steps.len() > MAX_STEPS {
            return Err("a contract has at most 24 steps");
        }
        for (i, step) in self.steps.iter().enumerate() {
            if self.steps[..i].iter().any(|s| s.id == step.id) {
                return Err("step ids are unique");
            }
            if !(1..=MAX_STEPS as u32).contains(&step.n)
                || !text_ok(&step.commodity, MAX_NAME)
                || !opt_ok(step.pickup.as_deref(), MAX_NAME)
                || !opt_ok(step.drop.as_deref(), MAX_NAME)
                || step.state == StepState::Other
            {
                return Err("a step is a number, names of at most 40 characters and a state");
            }
        }
        if let Some(l) = &self.location {
            l.check()?;
        }
        Ok(())
    }

    /// Applies marks from `p`, which must name only steps this share has.
    pub fn apply(&mut self, p: &ContractProgress) -> Result<(), &'static str> {
        p.check()?;
        if p.share != self.share {
            return Err("another share");
        }
        if !p
            .steps
            .iter()
            .all(|m| self.steps.iter().any(|s| s.id == m.id))
        {
            return Err("a step this share does not have");
        }
        for m in &p.steps {
            if let Some(s) = self.steps.iter_mut().find(|s| s.id == m.id) {
                s.state = m.state;
            }
        }
        self.status = p.status;
        self.done = p.done;
        self.location.clone_from(&p.location);
        Ok(())
    }

    /// The share as it would be stamped for viewers: the sender's own owner fields dropped.
    pub fn unstamped(mut self) -> Self {
        self.owner = None;
        self.handle = None;
        self.unit = None;
        self.away_since_ms = None;
        self
    }

    /// Steps delivered, for "2 of 4".
    pub fn delivered(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| s.state == StepState::Delivered)
            .count()
    }
}

impl ContractProgress {
    pub fn check(&self) -> Result<(), &'static str> {
        if !is_share_id(&self.share) {
            return Err("a share id is 8 to 64 of A-Z a-z 0-9 _ -");
        }
        if self.steps.len() > MAX_STEPS
            || self.steps.iter().any(|s| s.state == StepState::Other)
            || !status_ok(self.status)
        {
            return Err("marks are at most 24 steps in a known state");
        }
        if let Some(l) = &self.location {
            l.check()?;
        }
        Ok(())
    }
}

/// The status the ledger states give, before live telemetry: done, then delivering when every
/// pickup is loaded (or picked up), then loading when some are, then to do.
/// `steps` is (loaded or picked up, delivered) per step.
pub fn ledger_status(done: bool, steps: impl IntoIterator<Item = (bool, bool)>) -> ContractStatus {
    if done {
        return ContractStatus::Done;
    }
    let (mut any, mut all, mut n) = (false, true, 0);
    for (loaded, delivered) in steps {
        n += 1;
        let aboard = loaded || delivered;
        any |= aboard;
        all &= aboard;
    }
    // Every step delivered but the contract not yet done still reads as delivering.
    if n > 0 && all {
        ContractStatus::Delivering
    } else if any {
        ContractStatus::Loading
    } else {
        ContractStatus::Todo
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Message;

    fn step(id: u32, pickup: &str, drop: &str, state: StepState) -> Step {
        Step {
            id,
            n: id + 1,
            commodity: "Agricium".to_owned(),
            scu: Some(12),
            pickup: Some(pickup.to_owned()),
            drop: Some(drop.to_owned()),
            state,
        }
    }

    pub(crate) fn share() -> ContractShare {
        ContractShare {
            share: "AbCdEfGh12345678".to_owned(),
            owner: None,
            handle: None,
            unit: None,
            letter: "B".to_owned(),
            title: "Agricium haul, Stanton".to_owned(),
            kind: ContractKind::MultiDrop,
            giver: Some("Covalex".to_owned()),
            ship: Some(ShipRef {
                class: "RSI Galaxy".to_owned(),
                module: Some("Cargo module".to_owned()),
                name: None,
            }),
            status: ContractStatus::Loading,
            steps: vec![
                step(0, "Shubin SMO-10", "Lorville", StepState::Delivered),
                step(1, "Shubin SMO-10", "Area18", StepState::Loaded),
            ],
            done: false,
            location: Some(Location {
                place: Some("Crusader › Seraphim Station".to_owned()),
                heading: Some("Lorville".to_owned()),
                arrives_at_ms: Some(1_766_000_000_000),
            }),
            away_since_ms: None,
        }
    }

    fn exact(line: &str) -> Message {
        let m = Message::decode(line.as_bytes()).unwrap();
        assert_eq!(String::from_utf8(m.encode()).unwrap().trim_end(), line);
        m
    }

    #[test]
    fn shapes_are_exact() {
        exact(
            r#"{"type":"contractShare","share":"AbCdEfGh12345678","owner":"u-1","handle":"Kestrel","unit":"Red 1","letter":"B","title":"Agricium haul","kind":"multiDrop","giver":"Covalex","ship":{"class":"RSI Galaxy","module":"Cargo module"},"status":"traveling","steps":[{"id":3,"n":1,"commodity":"Agricium","scu":12,"pickup":"Shubin SMO-10","drop":"Lorville","state":"loaded"}],"done":false,"location":{"place":"Crusader","heading":"Lorville","arrivesAtMs":5}}"#,
        );
        exact(
            r#"{"type":"contractProgress","share":"AbCdEfGh12345678","steps":[{"id":3,"state":"delivered"}],"status":"todo","done":true}"#,
        );
        exact(r#"{"type":"contractUnshare","share":"AbCdEfGh12345678"}"#);
        exact(r#"{"type":"contractRemoved","share":"AbCdEfGh12345678"}"#);
        exact(r#"{"type":"contractRefused","share":"AbCdEfGh12345678","reason":"boardFull"}"#);
        exact(r#"{"type":"contractRefused","share":"AbCdEfGh12345678","reason":"shareLimit"}"#);
        exact(r#"{"type":"ask","share":"AbCdEfGh12345678"}"#);
        exact(
            r#"{"type":"ask","share":"AbCdEfGh12345678","id":"a1","from":"Kestrel","forMs":600000}"#,
        );
        exact(r#"{"type":"askReply","id":"a1","answer":"notNow"}"#);
        exact(r#"{"type":"askAnswer","share":"AbCdEfGh12345678","answer":"notTaking"}"#);
    }

    #[test]
    fn the_share_round_trips_with_the_tag_first() {
        let line = Message::ContractShare(share()).encode();
        let text = String::from_utf8(line.clone()).unwrap();
        assert!(text.starts_with(r#"{"type":"contractShare""#), "{text}");
        assert_eq!(
            Message::decode(&line).unwrap(),
            Message::ContractShare(share())
        );
    }

    #[test]
    fn away_is_stamped_by_the_relay_only_and_left_out_when_absent() {
        let mut row = share();
        assert!(
            !String::from_utf8(Message::ContractShare(row.clone()).encode())
                .unwrap()
                .contains("away")
        );
        row.away_since_ms = Some(1_766_000_000_000);
        let line = Message::ContractShare(row.clone()).encode();
        assert!(String::from_utf8_lossy(&line).contains(r#""awaySinceMs":1766000000000"#));
        assert_eq!(
            Message::decode(&line).unwrap(),
            Message::ContractShare(row.clone())
        );
        assert_eq!(row.unstamped().away_since_ms, None, "never from the sender");
    }

    #[test]
    fn a_full_share_fits_its_cap() {
        let mut s = share();
        s.title = "T".repeat(MAX_TITLE);
        s.giver = Some("G".repeat(MAX_NAME));
        s.owner = Some("u".repeat(64));
        s.handle = Some("H".repeat(40));
        s.unit = Some("U".repeat(40));
        s.steps = (0..MAX_STEPS as u32)
            .map(|i| Step {
                id: 1_000_000 + i,
                n: i + 1,
                commodity: "C".repeat(MAX_NAME),
                scu: Some(99_999),
                pickup: Some("P".repeat(MAX_NAME)),
                drop: Some("D".repeat(MAX_NAME)),
                state: StepState::Delivered,
            })
            .collect();
        s.location = Some(Location {
            place: Some("L".repeat(MAX_PLACE)),
            heading: Some("H".repeat(MAX_NAME)),
            arrives_at_ms: Some(i64::MAX),
        });
        assert!(s.check().is_ok());
        let len = Message::ContractShare(s).encode().len();
        assert!(len < MAX_SHARE_BYTES, "{len}");
    }

    #[test]
    fn checks_refuse_what_the_relay_must_not_forward() {
        assert!(share().check().is_ok());
        let bad = |f: fn(&mut ContractShare)| {
            let mut s = share();
            f(&mut s);
            s.check().is_err()
        };
        assert!(bad(|s| s.share = "short".to_owned()));
        assert!(bad(|s| s.title = "x".repeat(MAX_TITLE + 1)));
        assert!(bad(|s| s.title = "<b>".to_owned()));
        assert!(bad(|s| s.steps[1].id = 0));
        assert!(bad(|s| s.steps[0].state = StepState::Other));
        assert!(bad(|s| s.status = ContractStatus::Other));
        assert!(bad(|s| s.letter = "b".to_owned()));
        assert!(bad(|s| {
            s.steps = (0..=MAX_STEPS as u32)
                .map(|i| step(i, "a", "b", StepState::Todo))
                .collect();
        }));
        // A newer side's word decodes, so the line does not drop the connection, then is refused.
        let Message::ContractProgress(p) = Message::decode(
            br#"{"type":"contractProgress","share":"AbCdEfGh12345678","steps":[{"id":0,"state":"unloaded"}],"status":"todo","done":false}"#,
        )
        .unwrap() else {
            panic!()
        };
        assert!(p.check().is_err());
    }

    #[test]
    fn progress_applies_only_to_steps_the_share_has() {
        let mut s = share();
        let mut p = ContractProgress {
            share: s.share.clone(),
            steps: vec![StepMark {
                id: 1,
                state: StepState::Delivered,
            }],
            status: ContractStatus::Done,
            done: true,
            location: None,
        };
        s.apply(&p).unwrap();
        assert_eq!(s.delivered(), 2);
        assert!(
            s.done && s.location.is_none(),
            "a missing location clears it"
        );
        p.steps[0].id = 7;
        assert!(s.apply(&p).is_err());
    }

    #[test]
    fn type_and_status_from_the_steps() {
        let k = |v: &[(&str, &str)]| ContractKind::of(v.iter().map(|(a, b)| (Some(*a), Some(*b))));
        assert_eq!(k(&[("a", "b")]), ContractKind::Direct);
        assert_eq!(k(&[("a", "b"), ("a", "c")]), ContractKind::MultiDrop);
        assert_eq!(k(&[("a", "c"), ("b", "c")]), ContractKind::MultiPickup);
        assert_eq!(k(&[("a", "c"), ("b", "d")]), ContractKind::Mixed);
        assert_eq!(ledger_status(false, []), ContractStatus::Todo);
        assert_eq!(
            ledger_status(false, [(false, false), (false, false)]),
            ContractStatus::Todo
        );
        assert_eq!(
            ledger_status(false, [(true, false), (false, false)]),
            ContractStatus::Loading
        );
        assert_eq!(
            ledger_status(false, [(true, false), (false, true)]),
            ContractStatus::Delivering
        );
        assert_eq!(
            ledger_status(false, [(true, true), (true, true)]),
            ContractStatus::Delivering,
            "all delivered but not done yet"
        );
        assert_eq!(ledger_status(true, []), ContractStatus::Done);
    }

    #[test]
    fn clean_cuts_and_strips() {
        assert_eq!(clean(" a<b>\u{7}c ", 10), "abc");
        assert_eq!(clean("abcdefghij", 5), "abcd…");
        assert!(is_share_id(&new_share_id().unwrap()));
    }
}

#[cfg(test)]
mod refusal_tests {
    use super::*;
    use crate::message::Message;

    #[test]
    fn a_newer_refusal_reason_reads_as_other() {
        let m = Message::decode(
            br#"{"type":"contractRefused","share":"AbCdEfGh12345678","reason":"later"}"#,
        )
        .unwrap();
        assert_eq!(
            m,
            Message::ContractRefused {
                share: "AbCdEfGh12345678".to_owned(),
                reason: ShareRefusal::Other,
            }
        );
    }
}
