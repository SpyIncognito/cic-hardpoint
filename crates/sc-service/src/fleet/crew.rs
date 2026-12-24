//! Shared ships and their crews (cargo build plan 3.7): the pilot who opens a shared ship picks
//! its crew from the people in the fleet session, and only the crew gets the ship's plan and
//! ledger entries, end to end encrypted to each member (`fleet_proto::crew`, PROTOCOL 4.12).
//!
//! - Peer to peer, or through a CIC relay whose welcome lists `crew`. Over a relay that does not,
//!   nothing here is sent and every call answers [`NEEDS_P2P`]. A host or a member whose
//!   Hardpoint did not offer `crew` is never sent a crew line.
//! - Through a relay, the crew is picked from the hosted roster, which shows only the members
//!   this player's units allow.
//! - The ship's owner adds and removes crew; a member may leave. A member added gets the whole
//!   current state, and so does a member whose crew key changed (a reconnect).
//! - A member who leaves or is removed has their entries kept on the ship, marked with them as
//!   owner, until they or the ship's owner take them off. Their own ledger is theirs: nothing
//!   here deletes it.
//! - The plan and entries are opaque JSON (the cargo data model's). Everything is in memory only
//!   and goes with the session: nothing is written, and no history is kept.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::{mpsc, watch};

use fleet_proto::crew::{
    self, CrewBody, CrewPart, CrewPayload, CrewPublic, CrewSecret, MAX_CREW, OffReason,
    OwnedEntries, Reassembly,
};
use fleet_proto::structure::{MemberId, is_name};
use fleet_proto::{Identity, Message, RosterEntry};

/// What the crew picker says over a relay that cannot carry crew lines (fleet-proto 0.4.2).
pub const NEEDS_P2P: &str =
    "This CIC relay needs an update for ship sharing; a peer-to-peer session works now";
const NOT_CONNECTED: &str = "Join or host a fleet session to share a ship";
pub const OLD_HOST: &str = "The host's Hardpoint needs an update for ship sharing";
const OLD_MEMBER: &str = "Their Hardpoint needs an update for ship sharing";
const NOT_ONLINE: &str = "Not connected";
/// Received updates kept for the panel, newest last.
const MAX_UPDATES: usize = 64;
/// Shared ships at once, own and others'.
pub const MAX_SHIPS: usize = 8;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether ship sharing works on the connection now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Availability {
    #[default]
    NotConnected,
    /// A CIC relay that does not take crew lines: it needs an update, or use a peer-to-peer session.
    Hosted,
    /// A peer-to-peer host whose Hardpoint does not take crew lines.
    OldHost,
    Ready,
}

/// The live connection, while it takes crew lines.
struct Link {
    event: String,
    secret: CrewSecret,
    out: mpsc::UnboundedSender<Message>,
}

struct Ship {
    id: String,
    name: String,
    owner: MemberId,
    /// The owner not included.
    crew: Vec<MemberId>,
    plan: Option<Value>,
    entries: BTreeMap<MemberId, Value>,
    /// The owner's side: the crew key each member last got the whole state with.
    sent: HashMap<MemberId, CrewPublic>,
}

impl Ship {
    fn aboard(&self, member: &str) -> bool {
        self.owner == member || self.crew.iter().any(|c| c == member)
    }

    /// Everyone on the ship but `me`.
    fn others(&self, me: &str) -> Vec<MemberId> {
        std::iter::once(&self.owner)
            .chain(&self.crew)
            .filter(|m| *m != me)
            .cloned()
            .collect()
    }

    fn state(&self) -> CrewBody {
        CrewBody::Ship {
            ship: self.id.clone(),
            name: self.name.clone(),
            owner: self.owner.clone(),
            crew: self.crew.clone(),
            plan: self.plan.clone(),
            entries: self
                .entries
                .iter()
                .map(|(owner, entries)| OwnedEntries {
                    owner: owner.clone(),
                    entries: entries.clone(),
                })
                .collect(),
        }
    }
}

#[derive(Default)]
struct Inner {
    availability: Availability,
    link: Option<Link>,
    /// This member's id in the event.
    me: MemberId,
    event: Option<String>,
    roster: Vec<RosterEntry>,
    ships: BTreeMap<String, Ship>,
    updates: VecDeque<CrewUpdate>,
    next_update: u64,
    reassembly: Reassembly,
    last_msg: u64,
}

impl Inner {
    fn problem(&self) -> Option<&'static str> {
        match self.availability {
            Availability::NotConnected => Some(NOT_CONNECTED),
            Availability::Hosted => Some(NEEDS_P2P),
            // A peer-to-peer session whose host predates crew sharing: the session is right, the host is not.
            Availability::OldHost => Some(OLD_HOST),
            Availability::Ready => None,
        }
    }

    fn ready(&self) -> Result<(), String> {
        self.problem().map_or(Ok(()), |p| Err(p.to_owned()))
    }

    fn handle(&self, member: &str) -> String {
        self.roster
            .iter()
            .find(|e| e.member == member)
            .and_then(|e| e.handle.clone())
            .unwrap_or_default()
    }

    /// `member`'s crew key, when connected with one their identity key signed.
    fn crew_key(&self, member: &str) -> Option<CrewPublic> {
        let event = self.event.as_deref()?;
        let entry = self.roster.iter().find(|e| e.member == member)?;
        let (key, crew) = (entry.key?, entry.crew?);
        crew.verify(&key, event).then_some(crew.key)
    }

    fn next_msg(&mut self) -> u64 {
        self.last_msg = (self.last_msg + 1).max(now_ms().saturating_mul(1000));
        self.last_msg
    }

    /// Seals `body` to each of `to` who is connected with a crew key and queues the parts.
    /// Returns who it went to; nobody connected is not an error.
    fn send(
        &mut self,
        identity: &Identity,
        to: &[MemberId],
        body: CrewBody,
    ) -> Result<Vec<MemberId>, String> {
        let recipients: Vec<(MemberId, CrewPublic)> = to
            .iter()
            .filter(|m| **m != self.me)
            .filter_map(|m| Some((m.clone(), self.crew_key(m)?)))
            .collect();
        if recipients.is_empty() {
            return Ok(vec![]);
        }
        let msg = self.next_msg();
        let link = self.link.as_ref().ok_or(NOT_CONNECTED)?;
        let parts = crew::seal(
            identity,
            &self.me,
            &link.event,
            msg,
            &recipients,
            &CrewPayload::new(body).to_bytes(),
        )
        .map_err(|e| e.to_string())?;
        for part in parts {
            link.out
                .send(Message::Crew(part))
                .map_err(|_| NOT_CONNECTED.to_owned())?;
        }
        Ok(recipients.into_iter().map(|(m, _)| m).collect())
    }

    fn note(&mut self, ship: &str, from: &str, kind: UpdateKind) {
        self.next_update += 1;
        self.updates.push_back(CrewUpdate {
            seq: self.next_update,
            ship: ship.to_owned(),
            from: from.to_owned(),
            from_handle: self.handle(from),
            kind,
        });
        while self.updates.len() > MAX_UPDATES {
            self.updates.pop_front();
        }
    }

    fn owned(&self, ship: &str) -> Result<&Ship, String> {
        let s = self.ships.get(ship).ok_or("No such shared ship")?;
        if s.owner == self.me {
            Ok(s)
        } else {
            Err("Only the ship's owner can do that".to_owned())
        }
    }

    /// The owner's side: the whole state to each crew member whose crew key it was not last
    /// sent with.
    fn resend(&mut self, identity: &Identity) {
        let due: Vec<(String, Vec<MemberId>)> = self
            .ships
            .values()
            .filter(|s| s.owner == self.me)
            .map(|s| {
                let members = s
                    .crew
                    .iter()
                    .filter(|m| self.crew_key(m).is_some_and(|k| s.sent.get(*m) != Some(&k)))
                    .cloned()
                    .collect();
                (s.id.clone(), members)
            })
            .filter(|(_, m): &(String, Vec<MemberId>)| !m.is_empty())
            .collect();
        for (id, members) in due {
            let Some(state) = self.ships.get(&id).map(Ship::state) else {
                continue;
            };
            match self.send(identity, &members, state) {
                Ok(sent) => {
                    let keys: Vec<(MemberId, CrewPublic)> = sent
                        .into_iter()
                        .filter_map(|m| Some((m.clone(), self.crew_key(&m)?)))
                        .collect();
                    if let Some(s) = self.ships.get_mut(&id) {
                        s.sent.extend(keys);
                    }
                }
                Err(e) => tracing::debug!("[crew] could not send a ship's state: {e}"),
            }
        }
    }

    /// The owner's side: the whole state to the whole crew, after a change of crew.
    fn send_state(&mut self, identity: &Identity, ship: &str) -> Result<(), String> {
        let (crew, state) = {
            let s = self.ships.get_mut(ship).ok_or("No such shared ship")?;
            s.sent.clear();
            (s.crew.clone(), s.state())
        };
        let sent = self.send(identity, &crew, state)?;
        let keys: Vec<(MemberId, CrewPublic)> = sent
            .into_iter()
            .filter_map(|m| Some((m.clone(), self.crew_key(&m)?)))
            .collect();
        if let Some(s) = self.ships.get_mut(ship) {
            s.sent.extend(keys);
        }
        Ok(())
    }

    fn clear(&mut self) {
        self.ships.clear();
        self.updates.clear();
        self.reassembly.clear();
        self.roster.clear();
        self.event = None;
    }

    /// A crew message from `from`, opened.
    fn apply(&mut self, identity: &Identity, from: &str, body: CrewBody) {
        let id = body.ship().to_owned();
        let me = self.me.clone();
        match body {
            CrewBody::Ship {
                ship,
                name,
                owner,
                crew,
                plan,
                entries,
            } => {
                if owner != from || owner == me || !is_name(&name) || crew.len() >= MAX_CREW {
                    return;
                }
                if self.ships.get(&ship).is_some_and(|s| s.owner != owner) {
                    return;
                }
                if !crew.contains(&me) {
                    if self.ships.remove(&ship).is_some() {
                        self.note(&ship, from, UpdateKind::Removed);
                    }
                    return;
                }
                if !self.ships.contains_key(&ship) && self.ships.len() >= MAX_SHIPS {
                    tracing::info!("[crew] a shared ship dropped: {MAX_SHIPS} already");
                    return;
                }
                let entries = entries.into_iter().map(|e| (e.owner, e.entries)).collect();
                self.ships.insert(
                    ship.clone(),
                    Ship {
                        id: ship.clone(),
                        name,
                        owner,
                        crew,
                        plan,
                        entries,
                        sent: HashMap::new(),
                    },
                );
                self.note(&ship, from, UpdateKind::Ship);
            }
            CrewBody::Plan { plan, .. } => {
                let Some(s) = self.ships.get_mut(&id).filter(|s| s.aboard(from)) else {
                    return;
                };
                s.plan = Some(plan);
                self.note(&id, from, UpdateKind::Plan);
            }
            CrewBody::Entries { owner, entries, .. } => {
                let Some(s) = self.ships.get_mut(&id).filter(|s| s.aboard(from)) else {
                    return;
                };
                // A member sends their own; the ship's owner may only take others' off.
                let own = owner == from;
                let taken_off_by_owner = from == s.owner && entries.is_none();
                if !own && !taken_off_by_owner {
                    return;
                }
                match entries {
                    Some(e) => s.entries.insert(owner, e),
                    None => s.entries.remove(&owner),
                };
                self.note(&id, from, UpdateKind::Entries);
            }
            CrewBody::Off { reason, .. } => {
                if self.ships.get(&id).is_some_and(|s| s.owner == from) {
                    self.ships.remove(&id);
                    let kind = match reason {
                        OffReason::Removed => UpdateKind::Removed,
                        OffReason::Closed => UpdateKind::Closed,
                    };
                    self.note(&id, from, kind);
                }
            }
            CrewBody::Leave { take, .. } => {
                let Some(s) = self.ships.get_mut(&id) else {
                    return;
                };
                if !s.crew.iter().any(|c| c == from) {
                    return;
                }
                s.crew.retain(|c| c != from);
                s.sent.remove(from);
                if take {
                    s.entries.remove(from);
                }
                let mine = s.owner == me;
                self.note(&id, from, UpdateKind::Left);
                if mine && let Err(e) = self.send_state(identity, &id) {
                    tracing::debug!("[crew] could not send a ship's state: {e}");
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateKind {
    /// The whole state, from the ship's owner.
    Ship,
    Plan,
    Entries,
    /// The ship's owner took this player off the crew.
    Removed,
    /// The ship's owner closed the shared ship.
    Closed,
    /// A member left the crew.
    Left,
}

/// One update received, for the panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrewUpdate {
    pub seq: u64,
    pub ship: String,
    pub from: MemberId,
    pub from_handle: String,
    pub kind: UpdateKind,
}

/// Someone in the session the ship's owner may pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub member: MemberId,
    pub handle: String,
    /// Connected, with a Hardpoint that takes crew lines.
    pub ready: bool,
    /// Why not, when not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrewMember {
    pub member: MemberId,
    pub handle: String,
    pub ready: bool,
}

/// One owner's entries on a ship. `onCrew` false: they left or were removed, and their cargo is
/// still aboard until they or the ship's owner take it off.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntriesView {
    pub owner: MemberId,
    pub handle: String,
    pub on_crew: bool,
    pub entries: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShipView {
    pub id: String,
    pub name: String,
    pub owner: MemberId,
    pub owner_handle: String,
    /// This player opened it.
    pub mine: bool,
    pub crew: Vec<CrewMember>,
    pub plan: Option<Value>,
    pub entries: Vec<EntriesView>,
}

/// What the crew picker and the Cargo tab show.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrewView {
    pub availability: Availability,
    /// Why ship sharing is not available, as the picker says it.
    pub problem: Option<&'static str>,
    pub hint: Option<&'static str>,
    pub me: MemberId,
    pub candidates: Vec<Candidate>,
    pub ships: Vec<ShipView>,
    pub updates: Vec<CrewUpdate>,
}

/// Shared ships and crews, for one player. Made by the fleet client, which tells it about the
/// connection; the pages call the rest.
pub struct FleetCrew {
    identity: Identity,
    inner: Mutex<Inner>,
    changes: watch::Sender<u64>,
}

fn ship_id() -> Result<String, String> {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(format!(
        "ship-{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ))
}

impl FleetCrew {
    pub fn new(identity: &Identity) -> Self {
        Self {
            identity: Identity::from_seed(identity.seed()),
            inner: Mutex::default(),
            changes: watch::Sender::new(0),
        }
    }

    fn changed(&self) {
        self.changes.send_modify(|n| *n += 1);
    }

    /// Changes on every update received and every change made here.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    // The connection, from the fleet client.

    /// Online over a CIC relay that does not take crew lines: nothing is sent.
    pub(crate) fn hosted(&self) {
        let mut inner = lock(&self.inner);
        inner.link = None;
        inner.clear();
        inner.availability = Availability::Hosted;
        drop(inner);
        self.changed();
    }

    /// Joined a host or a relay. With `out` (both sides offered `crew`), returns the signed crew key
    /// to send; without it, the host takes no crew lines. Another event's ships are dropped.
    pub(crate) fn joined(
        &self,
        event: &str,
        me: &str,
        out: Option<mpsc::UnboundedSender<Message>>,
    ) -> Option<Message> {
        let mut inner = lock(&self.inner);
        if inner.event.as_deref() != Some(event) || inner.me != me {
            inner.clear();
        }
        inner.event = Some(event.to_owned());
        inner.me = me.to_owned();
        for s in inner.ships.values_mut() {
            s.sent.clear();
        }
        let announce = match out.map(|out| (out, CrewSecret::generate())) {
            Some((out, Ok(secret))) => {
                let key = secret.announce(&self.identity, event);
                inner.link = Some(Link {
                    event: event.to_owned(),
                    secret,
                    out,
                });
                inner.availability = Availability::Ready;
                Some(Message::CrewKey(key))
            }
            Some((_, Err(e))) => {
                tracing::warn!("[crew] no crew key: {e}");
                inner.link = None;
                inner.availability = Availability::NotConnected;
                None
            }
            None => {
                inner.link = None;
                inner.availability = Availability::OldHost;
                None
            }
        };
        drop(inner);
        self.changed();
        announce
    }

    /// The connection ended. `keep` while it is being tried again in the same session; else
    /// every shared ship goes, as nothing outlives the session.
    pub(crate) fn ended(&self, keep: bool) {
        let mut inner = lock(&self.inner);
        inner.link = None;
        inner.availability = Availability::NotConnected;
        if !keep {
            inner.clear();
        }
        drop(inner);
        self.changed();
    }

    pub(crate) fn set_roster(&self, roster: &[RosterEntry]) {
        let mut inner = lock(&self.inner);
        inner.roster = roster.to_vec();
        if inner.link.is_some() {
            inner.resend(&self.identity);
        }
        drop(inner);
        self.changed();
    }

    /// A crew line from the server.
    pub(crate) fn receive(&self, part: &CrewPart) {
        let mut inner = lock(&self.inner);
        let Some(sender) = inner
            .roster
            .iter()
            .find(|e| e.member == part.from)
            .and_then(|e| e.key)
        else {
            return;
        };
        let Some(link) = inner.link.as_ref() else {
            return;
        };
        let opened = crew::open(&link.secret, &inner.me, &link.event, &sender, part);
        let bytes = match opened {
            Ok(b) => b,
            Err(e) => {
                tracing::debug!("[crew] a crew line dropped: {e}");
                return;
            }
        };
        let whole = inner
            .reassembly
            .push(&part.from, part.msg, part.part, part.parts, bytes);
        let Some(payload) = whole.as_deref().and_then(CrewPayload::from_bytes) else {
            return;
        };
        inner.apply(&self.identity, &part.from, payload.body);
        drop(inner);
        self.changed();
    }

    // The API for the pages.

    pub fn view(&self) -> CrewView {
        let inner = lock(&self.inner);
        let ready = |m: &str| inner.crew_key(m).is_some();
        let candidates = inner
            .roster
            .iter()
            .filter(|e| e.member != inner.me)
            .map(|e| {
                let ok = ready(&e.member);
                Candidate {
                    member: e.member.clone(),
                    handle: e.handle.clone().unwrap_or_default(),
                    ready: ok,
                    note: match (ok, e.connected()) {
                        (true, _) => None,
                        (false, true) => Some(OLD_MEMBER),
                        (false, false) => Some(NOT_ONLINE),
                    },
                }
            })
            .collect();
        let ships = inner
            .ships
            .values()
            .map(|s| ShipView {
                id: s.id.clone(),
                name: s.name.clone(),
                owner: s.owner.clone(),
                owner_handle: inner.handle(&s.owner),
                mine: s.owner == inner.me,
                crew: s
                    .crew
                    .iter()
                    .map(|m| CrewMember {
                        member: m.clone(),
                        handle: inner.handle(m),
                        ready: ready(m),
                    })
                    .collect(),
                plan: s.plan.clone(),
                entries: s
                    .entries
                    .iter()
                    .map(|(owner, entries)| EntriesView {
                        owner: owner.clone(),
                        handle: inner.handle(owner),
                        on_crew: s.aboard(owner),
                        entries: entries.clone(),
                    })
                    .collect(),
            })
            .collect();
        CrewView {
            availability: inner.availability,
            problem: inner.problem(),
            hint: None,
            me: inner.me.clone(),
            candidates,
            ships,
            updates: inner.updates.iter().cloned().collect(),
        }
    }

    /// The updates received after `seq`.
    pub fn updates_since(&self, seq: u64) -> Vec<CrewUpdate> {
        lock(&self.inner)
            .updates
            .iter()
            .filter(|u| u.seq > seq)
            .cloned()
            .collect()
    }

    fn with<T>(
        &self,
        f: impl FnOnce(&mut Inner, &Identity) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut inner = lock(&self.inner);
        inner.ready()?;
        let out = f(&mut inner, &self.identity);
        drop(inner);
        self.changed();
        out
    }

    /// Opens a shared ship with this player as its owner; returns its id.
    pub fn open_ship(&self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if !is_name(name) {
            return Err("The ship's name must be 1 to 40 characters of plain text".to_owned());
        }
        self.with(|inner, _| {
            if inner.ships.len() >= MAX_SHIPS {
                return Err(format!("At most {MAX_SHIPS} shared ships at once"));
            }
            let id = ship_id()?;
            let me = inner.me.clone();
            inner.ships.insert(
                id.clone(),
                Ship {
                    id: id.clone(),
                    name: name.to_owned(),
                    owner: me,
                    crew: vec![],
                    plan: None,
                    entries: BTreeMap::new(),
                    sent: HashMap::new(),
                },
            );
            Ok(id)
        })
    }

    /// The owner closes a shared ship: the crew is told and drops it.
    pub fn close_ship(&self, ship: &str) -> Result<(), String> {
        self.with(|inner, identity| {
            let crew = inner.owned(ship)?.crew.clone();
            let off = CrewBody::Off {
                ship: ship.to_owned(),
                reason: OffReason::Closed,
            };
            let sent = inner.send(identity, &crew, off);
            inner.ships.remove(ship);
            sent.map(|_| ())
        })
    }

    /// The owner adds a member of the session to the crew; they get the whole state.
    pub fn add(&self, ship: &str, member: &str) -> Result<(), String> {
        self.with(|inner, identity| {
            let s = inner.owned(ship)?;
            if member == inner.me || s.aboard(member) {
                return Err("Already on the crew".to_owned());
            }
            if s.crew.len() + 1 >= MAX_CREW {
                return Err(format!("A crew has at most {MAX_CREW} people"));
            }
            let Some(entry) = inner.roster.iter().find(|e| e.member == member) else {
                return Err("No such member in the session".to_owned());
            };
            if inner.crew_key(member).is_none() {
                return Err(if entry.connected() {
                    OLD_MEMBER
                } else {
                    NOT_ONLINE
                }
                .to_owned());
            }
            if let Some(s) = inner.ships.get_mut(ship) {
                s.crew.push(member.to_owned());
            }
            inner.send_state(identity, ship)
        })
    }

    /// The owner takes a member off the crew. Their entries stay aboard, marked with them.
    pub fn remove(&self, ship: &str, member: &str) -> Result<(), String> {
        self.with(|inner, identity| {
            if !inner.owned(ship)?.crew.iter().any(|c| c == member) {
                return Err("Not on the crew".to_owned());
            }
            if let Some(s) = inner.ships.get_mut(ship) {
                s.crew.retain(|c| c != member);
                s.sent.remove(member);
            }
            let off = CrewBody::Off {
                ship: ship.to_owned(),
                reason: OffReason::Removed,
            };
            inner.send(identity, &[member.to_owned()], off)?;
            inner.send_state(identity, ship)
        })
    }

    /// A crew member leaves; with `take`, their entries come off the ship too. Their own ledger
    /// is not touched.
    pub fn leave(&self, ship: &str, take: bool) -> Result<(), String> {
        self.with(|inner, identity| {
            let s = inner.ships.get(ship).ok_or("No such shared ship")?;
            if s.owner == inner.me {
                return Err("The ship's owner closes the ship instead".to_owned());
            }
            let to = s.others(&inner.me);
            let leave = CrewBody::Leave {
                ship: ship.to_owned(),
                take,
            };
            let sent = inner.send(identity, &to, leave);
            inner.ships.remove(ship);
            sent.map(|_| ())
        })
    }

    /// Any crew member: the ship's plan (grid, placements, route) as it is now.
    pub fn send_plan(&self, ship: &str, plan: Value) -> Result<(), String> {
        self.with(|inner, identity| {
            let me = inner.me.clone();
            let s = inner
                .ships
                .get_mut(ship)
                .filter(|s| s.aboard(&me))
                .ok_or("No such shared ship")?;
            s.plan = Some(plan.clone());
            let to = s.others(&me);
            let body = CrewBody::Plan {
                ship: ship.to_owned(),
                plan,
            };
            inner.send(identity, &to, body).map(|_| ())
        })
    }

    /// This player's own entries for the ship, all of them.
    pub fn send_entries(&self, ship: &str, entries: Value) -> Result<(), String> {
        let me = lock(&self.inner).me.clone();
        self.set_entries(ship, &me, Some(entries))
    }

    /// Takes `owner`'s entries off the ship: this player's own, or anyone's for the ship's
    /// owner (such as a member who left).
    pub fn remove_entries(&self, ship: &str, owner: &str) -> Result<(), String> {
        self.set_entries(ship, owner, None)
    }

    fn set_entries(&self, ship: &str, owner: &str, entries: Option<Value>) -> Result<(), String> {
        self.with(|inner, identity| {
            let me = inner.me.clone();
            let s = inner
                .ships
                .get_mut(ship)
                .filter(|s| s.aboard(&me))
                .ok_or("No such shared ship")?;
            if owner != me && (s.owner != me || entries.is_some()) {
                return Err("Only the ship's owner can take another's entries off".to_owned());
            }
            match &entries {
                Some(e) => s.entries.insert(owner.to_owned(), e.clone()),
                None => s.entries.remove(owner),
            };
            let to = s.others(&me);
            let body = CrewBody::Entries {
                ship: ship.to_owned(),
                owner: owner.to_owned(),
                entries,
            };
            inner.send(identity, &to, body).map(|_| ())
        })
    }
}
