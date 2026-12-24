//! Share to CIC (design 2026-12-20-contract-board-design.md, sections 1 to 3): the owner shares
//! one contract at a time to the event's contract board on a CIC relay.
//!
//! - **Kept in cargo.json:** per shared entry its share id and the share as last pushed whole
//!   (on Share to CIC or Update CIC), whether an admin removed it, the one per-owner tick
//!   "Include my location and heading on my shared contracts" (starting on) and whether the
//!   first-press text was read. Asks and answers are never written.
//! - **Marks go by themselves** (loaded, delivered, done, and the status), as progress for the
//!   steps the row has; edits wait for Update CIC, shown as "Changed since shared".
//! - **Removed by an admin:** the flag clears and nothing is sent again by itself, also not after
//!   a reconnect or a restart; a new press makes a new share id.
//! - **Location and heading** are names only, never coordinates or a distance, and only while
//!   the tick is on.

use std::collections::{BTreeMap, HashMap};

use fleet_proto::Message;
use fleet_proto::contracts::{
    self, ContractKind, ContractProgress, ContractShare, ContractStatus, Location, MAX_NAME,
    MAX_PLACE, MAX_SHARES, MAX_STEPS, MAX_TITLE, ShipRef, Step, StepMark, StepState, clean,
};
use sc_cargo::ledger::{Item, PlaceField};
use sc_cargo::{Entry, EntryId, EntryState, PlaceIndex};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What cargo.json keeps of the board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sharing {
    pub shares: BTreeMap<EntryId, ShareState>,
    /// "Include my location and heading on my shared contracts": one per owner, starting on.
    pub location: bool,
    /// The full text was shown at the first press.
    pub consent_seen: bool,
}

impl Default for Sharing {
    fn default() -> Self {
        Self {
            shares: BTreeMap::new(),
            location: true,
            consent_seen: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShareState {
    /// The share as last pushed whole; none while not shared.
    pub sent: Option<ContractShare>,
    /// An admin removed it from the board; cleared by a new press.
    pub removed: bool,
    /// The relay did not put it on the board, and why; cleared by a new press.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<fleet_proto::contracts::ShareRefusal>,
}

impl Sharing {
    /// The entries shared now, with their shares.
    pub fn shared(&self) -> impl Iterator<Item = (&EntryId, &ContractShare)> {
        self.shares
            .iter()
            .filter(|(_, s)| !s.removed)
            .filter_map(|(id, s)| s.sent.as_ref().map(|sent| (id, sent)))
    }

    pub fn count(&self) -> usize {
        self.shared().count()
    }

    /// An admin removed `share`: its entry is no longer shared. True when it was one of ours.
    pub fn removed(&mut self, share: &str) -> bool {
        let Some(state) = self
            .shares
            .values_mut()
            .find(|s| s.sent.as_ref().is_some_and(|x| x.share == share))
        else {
            return false;
        };
        state.sent = None;
        state.removed = true;
        true
    }

    /// The relay refused `share`, a new one: its entry is not shared. True when it was one of ours.
    pub fn refused(&mut self, share: &str, reason: fleet_proto::contracts::ShareRefusal) -> bool {
        let Some(state) = self
            .shares
            .values_mut()
            .find(|s| s.sent.as_ref().is_some_and(|x| x.share == share))
        else {
            return false;
        };
        state.sent = None;
        state.refused = Some(reason);
        true
    }
}

/// The live readings a share's status and location come from, read only while fresh.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Whereabouts {
    /// The last one or two of the game's place names, outermost first.
    pub place: Option<String>,
    /// The quantum destination's name.
    pub heading: Option<String>,
    pub traveling: bool,
}

/// `actor.state.location.hierarchy` and `vehicle.state.quantum_travel`, fresh only. Never the
/// remaining distance or any position.
pub fn whereabouts(state: &sc_core::state::StateModel) -> (Whereabouts, Option<f64>) {
    use sc_core::state::Freshness;
    let fresh = |path: &str| {
        let r = state.read(path, None);
        r.value.filter(|_| r.freshness == Freshness::Fresh)
    };
    let place = fresh("actor.state.location.hierarchy")
        .and_then(Value::as_array)
        .map(|levels| {
            levels
                .iter()
                .filter_map(|l| l.get("display_name").and_then(Value::as_str))
                .filter(|n| !n.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|names| !names.is_empty())
        .map(|names| {
            let tail = &names[names.len().saturating_sub(2)..];
            let tail: Vec<String> = tail.iter().map(|n| clean(n, MAX_NAME)).collect();
            clean(&tail.join(" › "), MAX_PLACE)
        });
    let quantum = fresh("vehicle.state.quantum_travel");
    let heading = quantum
        .and_then(|q| q.get("destination"))
        .and_then(|d| d.get("display_name"))
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .map(|n| clean(n, MAX_NAME));
    let traveling = quantum
        .and_then(|q| q.get("state"))
        .and_then(Value::as_str)
        .is_some_and(|s| s == "QUANTUM_TRAVEL_STATE_TRAVELING");
    let eta = quantum
        .and_then(|q| q.get("eta_seconds"))
        .and_then(Value::as_f64)
        .filter(|e| e.is_finite() && *e >= 0.0);
    (
        Whereabouts {
            place,
            heading,
            traveling,
        },
        eta,
    )
}

/// The arrival time, worked out once per destination: a countdown would change every second.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Arrival {
    pub to: Option<String>,
    pub at_ms: Option<i64>,
}

impl Arrival {
    /// Follows `w`; true when what is sent changes.
    pub fn follow(&mut self, w: &Whereabouts, eta_s: Option<f64>, now_ms: i64) -> bool {
        let to = w.heading.clone().filter(|_| w.traveling);
        if to.is_some() && to == self.to && self.at_ms.is_some() {
            return false;
        }
        let at_ms = to
            .as_ref()
            .and(eta_s)
            .map(|e| now_ms + (e * 1000.0).round() as i64);
        let changed = (self.to.as_ref(), self.at_ms) != (to.as_ref(), at_ms);
        self.to = to;
        self.at_ms = at_ms;
        changed
    }
}

/// The location a share carries: none with the tick off; with it on, the names while fresh, or
/// an empty one ("not known").
pub fn location(tick: bool, w: &Whereabouts, arrival: &Arrival) -> Option<Location> {
    tick.then(|| Location {
        place: w.place.clone(),
        heading: w.heading.clone(),
        arrives_at_ms: arrival.at_ms.filter(|_| w.traveling),
    })
}

fn step_state(i: &Item) -> StepState {
    if i.delivered {
        StepState::Delivered
    } else if i.loaded {
        StepState::Loaded
    } else {
        StepState::Todo
    }
}

fn place_text(places: &PlaceIndex, f: &PlaceField) -> Option<String> {
    f.place
        .as_deref()
        .and_then(|p| places.get(p))
        .map(|p| p.name.clone())
        .or_else(|| f.text.clone())
        .map(|t| clean(&t, MAX_NAME))
        .filter(|t| !t.is_empty())
}

/// The status from the steps the row has and the live reading.
fn status(done: bool, steps: &[(StepState, bool)], traveling: bool) -> ContractStatus {
    let s = contracts::ledger_status(
        done,
        steps.iter().map(|(st, picked)| {
            (
                *st != StepState::Todo || *picked,
                *st == StepState::Delivered,
            )
        }),
    );
    if s != ContractStatus::Done && traveling {
        ContractStatus::Traveling
    } else {
        s
    }
}

/// The whole contract as the board shows it, from the ledger entry.
pub fn build(
    entry: &Entry,
    share: &str,
    ship: Option<ShipRef>,
    places: &PlaceIndex,
    w: &Whereabouts,
    location: Option<Location>,
) -> ContractShare {
    let items: Vec<&Item> = entry.items.iter().take(MAX_STEPS).collect();
    let steps: Vec<Step> = items
        .iter()
        .zip(1..)
        .map(|(i, n)| Step {
            id: i.id,
            n,
            commodity: {
                let c = clean(&i.commodity, MAX_NAME);
                if c.is_empty() { "Cargo".to_owned() } else { c }
            },
            scu: i.scu_total,
            pickup: place_text(places, &i.pickup),
            drop: place_text(places, &i.destination),
            state: step_state(i),
        })
        .collect();
    let done = entry.state == EntryState::Done;
    let marks: Vec<(StepState, bool)> =
        items.iter().map(|i| (step_state(i), i.picked_up)).collect();
    let title = {
        let t = clean(&entry.plain_title(), MAX_TITLE);
        if t.is_empty() {
            "Untitled contract".to_owned()
        } else {
            t
        }
    };
    let letter: String = entry
        .letter
        .chars()
        .filter(char::is_ascii_uppercase)
        .take(4)
        .collect();
    ContractShare {
        share: share.to_owned(),
        owner: None,
        handle: None,
        unit: None,
        letter: if letter.is_empty() {
            "A".to_owned()
        } else {
            letter
        },
        title,
        kind: ContractKind::of(
            steps
                .iter()
                .map(|s| (s.pickup.as_deref(), s.drop.as_deref())),
        ),
        giver: entry
            .giver
            .as_deref()
            .map(|g| clean(g, MAX_NAME))
            .filter(|g| !g.is_empty()),
        ship,
        status: status(done, &marks, w.traveling),
        steps,
        done,
        location,
        away_since_ms: None,
    }
}

/// What a share says apart from its marks: an edit changes it, a mark does not.
pub fn fingerprint(s: &ContractShare) -> String {
    let steps: Vec<Value> = s
        .steps
        .iter()
        .map(|st| serde_json::json!([st.id, st.n, st.commodity, st.scu, st.pickup, st.drop]))
        .collect();
    serde_json::json!([s.title, s.kind, s.giver, s.ship, steps]).to_string()
}

/// The marks for the steps `sent` has, as the entry has them now. A step added since is left
/// out; a step taken off keeps its last state.
pub fn progress(
    sent: &ContractShare,
    entry: Option<&Entry>,
    w: &Whereabouts,
    location: Option<Location>,
) -> ContractProgress {
    let marks: Vec<(StepMark, bool)> = sent
        .steps
        .iter()
        .map(|s| {
            let item = entry.and_then(|e| e.item(s.id));
            let state = item.map_or(s.state, step_state);
            (
                StepMark { id: s.id, state },
                item.is_some_and(|i| i.picked_up),
            )
        })
        .collect();
    let done = entry.map_or(sent.done, |e| e.state == EntryState::Done);
    let states: Vec<(StepState, bool)> = marks.iter().map(|(m, p)| (m.state, *p)).collect();
    ContractProgress {
        share: sent.share.clone(),
        steps: marks.into_iter().map(|(m, _)| m).collect(),
        status: status(done, &states, w.traveling),
        done,
        location,
    }
}

/// `sent` with the marks of `p`, as it is sent again after a reconnect.
pub fn with_marks(sent: &ContractShare, p: &ContractProgress) -> ContractShare {
    let mut s = sent.clone();
    let _ = s.apply(p);
    s
}

/// What this connection was last sent, so only changes go, and a run of taps is one send.
#[derive(Debug, Default)]
pub struct Link {
    pub epoch: Option<u64>,
    pub progress: HashMap<String, ContractProgress>,
}

/// The lines to send now: every shared row again on a new connection, else the marks that
/// changed. `entries` are this player's own.
pub fn sync(
    sharing: &Sharing,
    link: &mut Link,
    epoch: Option<u64>,
    entries: &[Entry],
    w: &Whereabouts,
    arrival: &Arrival,
) -> Vec<Message> {
    let Some(epoch) = epoch else {
        link.epoch = None;
        link.progress.clear();
        return Vec::new();
    };
    let fresh = link.epoch != Some(epoch);
    if fresh {
        link.progress.clear();
        link.epoch = Some(epoch);
    }
    let loc = location(sharing.location, w, arrival);
    let mut out = Vec::new();
    for (id, sent) in sharing.shared() {
        let entry = entries.iter().find(|e| e.id == *id);
        let p = progress(sent, entry, w, loc.clone());
        if fresh {
            out.push(Message::ContractShare(with_marks(sent, &p)));
        } else if link.progress.get(&sent.share) != Some(&p) {
            out.push(Message::ContractProgress(p.clone()));
        }
        link.progress.insert(sent.share.clone(), p);
    }
    out
}

/// Why a press of Share to CIC is refused, if it is.
pub fn may_share(sharing: &Sharing, entry: &EntryId) -> Result<(), String> {
    let already = sharing
        .shares
        .get(entry)
        .is_some_and(|s| s.sent.is_some() && !s.removed);
    if !already && sharing.count() >= MAX_SHARES {
        return Err(format!(
            "At most {MAX_SHARES} contracts can be shared at once: stop sharing one first"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_cargo::Ledger;

    fn places() -> PlaceIndex {
        PlaceIndex::load(
            super::super::SYSTEMS_JSON,
            include_str!("../../../../data/places/surface-places.json"),
            include_str!("../../../../data/places/surface-places.api.json"),
        )
        .unwrap()
    }

    fn ledger() -> (Ledger, EntryId) {
        let mut l = Ledger::default();
        let id = l.add_manual("p", "you", "Agricium haul", 1);
        let a = l.add_item(&id, "Agricium", Some(12)).unwrap();
        let b = l.add_item(&id, "Agricium", Some(8)).unwrap();
        let p = places();
        l.set_place(&id, a, true, "Shubin SMO-10", &p);
        l.set_place(&id, a, false, "Lorville", &p);
        l.set_place(&id, b, true, "Shubin SMO-10", &p);
        l.set_place(&id, b, false, "Area18", &p);
        (l, id)
    }

    fn shared(l: &Ledger, id: &EntryId, tick: bool) -> Sharing {
        let e = l.get(id).unwrap();
        let s = build(
            e,
            "AAAAAAAAAAAA",
            None,
            &places(),
            &Whereabouts::default(),
            None,
        );
        let mut sharing = Sharing {
            location: tick,
            ..Sharing::default()
        };
        sharing.shares.insert(
            id.clone(),
            ShareState {
                sent: Some(s),
                removed: false,
                refused: None,
            },
        );
        sharing
    }

    #[test]
    fn a_share_is_the_contract_as_the_cargo_tab_has_it() {
        let (l, id) = ledger();
        let s = build(
            l.get(&id).unwrap(),
            "AAAAAAAAAAAA",
            Some(ShipRef {
                class: "RSI Galaxy".into(),
                module: Some("Cargo".into()),
                name: None,
            }),
            &places(),
            &Whereabouts::default(),
            None,
        );
        assert!(s.check().is_ok(), "{:?}", s.check());
        assert_eq!(s.kind, ContractKind::MultiDrop);
        assert_eq!(s.steps[1].n, 2);
        assert_eq!(s.steps[0].drop.as_deref(), Some("Lorville"));
        assert_eq!(s.status, ContractStatus::Todo);
        assert!(s.location.is_none());
    }

    #[test]
    fn marks_go_by_themselves_edits_wait_for_update() {
        let (mut l, id) = ledger();
        let sharing = shared(&l, &id, false);
        let sent = sharing.shares[&id].sent.clone().unwrap();
        let before = fingerprint(&sent);
        let w = Whereabouts::default();
        let mut link = Link::default();
        let first = sync(
            &sharing,
            &mut link,
            Some(1),
            &l.entries,
            &w,
            &Arrival::default(),
        );
        assert!(matches!(first.as_slice(), [Message::ContractShare(_)]));
        assert!(
            sync(
                &sharing,
                &mut link,
                Some(1),
                &l.entries,
                &w,
                &Arrival::default()
            )
            .is_empty()
        );

        // Two taps between syncs are one send.
        l.set_loaded(&id, 0, true);
        l.set_loaded(&id, 1, true);
        let out = sync(
            &sharing,
            &mut link,
            Some(1),
            &l.entries,
            &w,
            &Arrival::default(),
        );
        let [Message::ContractProgress(p)] = out.as_slice() else {
            panic!("{out:?}")
        };
        assert_eq!(p.status, ContractStatus::Delivering);
        assert!(p.steps.iter().all(|m| m.state == StepState::Loaded));

        // An edit changes the fingerprint and sends nothing; a step added locally is not sent.
        l.edit_item(&id, 0, Some("Gold"), None);
        let b = l.add_item(&id, "Tin", Some(2)).unwrap();
        l.set_loaded(&id, b, true);
        let now = build(l.get(&id).unwrap(), &sent.share, None, &places(), &w, None);
        assert_ne!(fingerprint(&now), before, "changed since shared");
        assert!(
            sync(
                &sharing,
                &mut link,
                Some(1),
                &l.entries,
                &w,
                &Arrival::default()
            )
            .is_empty()
        );
        // A mark alone is not an edit.
        let mut marked = sent.clone();
        marked.steps[0].state = StepState::Delivered;
        assert_eq!(fingerprint(&marked), before);

        // A new connection sends the share as last pushed, with today's marks.
        let out = sync(
            &sharing,
            &mut link,
            Some(2),
            &l.entries,
            &w,
            &Arrival::default(),
        );
        let [Message::ContractShare(again)] = out.as_slice() else {
            panic!()
        };
        assert_eq!(again.steps.len(), 2);
        assert_eq!(again.steps[0].commodity, "Agricium");
        assert_eq!(again.steps[0].state, StepState::Loaded);
        // Offline: nothing.
        assert!(
            sync(
                &sharing,
                &mut link,
                None,
                &l.entries,
                &w,
                &Arrival::default()
            )
            .is_empty()
        );
    }

    #[test]
    fn refused_by_the_relay_is_not_shared_and_never_sent_again() {
        use fleet_proto::contracts::ShareRefusal;
        let (l, id) = ledger();
        let mut sharing = shared(&l, &id, true);
        assert!(
            !sharing.refused("BBBBBBBBBBBB", ShareRefusal::BoardFull),
            "not ours"
        );
        assert!(sharing.refused("AAAAAAAAAAAA", ShareRefusal::ShareLimit));
        assert_eq!(sharing.shares[&id].refused, Some(ShareRefusal::ShareLimit));
        assert_eq!(sharing.count(), 0);
        let mut link = Link::default();
        assert!(
            sync(
                &sharing,
                &mut link,
                Some(1),
                &l.entries,
                &Whereabouts::default(),
                &Arrival::default()
            )
            .is_empty()
        );
    }

    #[test]
    fn removed_by_an_admin_is_never_sent_again() {
        let (l, id) = ledger();
        let mut sharing = shared(&l, &id, true);
        assert!(sharing.removed("AAAAAAAAAAAA"));
        assert!(sharing.shares[&id].removed);
        let mut link = Link::default();
        for epoch in [1, 2, 3] {
            assert!(
                sync(
                    &sharing,
                    &mut link,
                    Some(epoch),
                    &l.entries,
                    &Whereabouts::default(),
                    &Arrival::default()
                )
                .is_empty()
            );
        }
        // Kept across a restart as written.
        let back: Sharing =
            serde_json::from_value(serde_json::to_value(&sharing).unwrap()).unwrap();
        assert_eq!(back, sharing);
        assert!(!sharing.removed("BBBBBBBBBBBB"));
    }

    #[test]
    fn location_follows_the_tick_and_freshness_names_only() {
        let w = Whereabouts {
            place: Some("Crusader › Seraphim Station".into()),
            heading: Some("Lorville".into()),
            traveling: true,
        };
        let mut a = Arrival::default();
        assert!(a.follow(&w, Some(100.0), 1_000));
        assert_eq!(a.at_ms, Some(101_000));
        // The countdown does not move the arrival time.
        assert!(!a.follow(&w, Some(99.0), 2_000));
        assert_eq!(a.at_ms, Some(101_000));
        let l = location(true, &w, &a).unwrap();
        assert_eq!(l.heading.as_deref(), Some("Lorville"));
        assert_eq!(l.arrives_at_ms, Some(101_000));
        let text = serde_json::to_string(&l).unwrap();
        assert!(
            !text.contains("istance") && !text.contains("position"),
            "{text}"
        );
        assert!(location(false, &w, &a).is_none(), "tick off: none");
        let stale = location(true, &Whereabouts::default(), &Arrival::default()).unwrap();
        assert_eq!(stale, Location::default(), "tick on, stale: not known");
        // A new destination: a new arrival time.
        let w2 = Whereabouts {
            heading: Some("Area18".into()),
            ..w.clone()
        };
        assert!(a.follow(&w2, Some(50.0), 3_000));
        assert_eq!(a.at_ms, Some(53_000));
        // Out of quantum: no arrival.
        assert!(a.follow(
            &Whereabouts {
                traveling: false,
                ..w2
            },
            None,
            4_000
        ));
        assert_eq!(a.at_ms, None);
    }

    #[test]
    fn traveling_and_unticking_go_as_progress() {
        let (l, id) = ledger();
        let mut sharing = shared(&l, &id, true);
        let mut link = Link::default();
        let w = Whereabouts {
            place: Some("Hurston".into()),
            heading: None,
            traveling: false,
        };
        sync(
            &sharing,
            &mut link,
            Some(1),
            &l.entries,
            &w,
            &Arrival::default(),
        );
        let moving = Whereabouts {
            traveling: true,
            heading: Some("Lorville".into()),
            ..w.clone()
        };
        let out = sync(
            &sharing,
            &mut link,
            Some(1),
            &l.entries,
            &moving,
            &Arrival::default(),
        );
        let [Message::ContractProgress(p)] = out.as_slice() else {
            panic!()
        };
        assert_eq!(p.status, ContractStatus::Traveling);
        assert!(p.location.is_some());
        sharing.location = false;
        let out = sync(
            &sharing,
            &mut link,
            Some(1),
            &l.entries,
            &moving,
            &Arrival::default(),
        );
        let [Message::ContractProgress(p)] = out.as_slice() else {
            panic!()
        };
        assert_eq!(p.status, ContractStatus::Traveling, "the word still goes");
        assert!(p.location.is_none());
    }

    #[test]
    fn a_ninth_share_is_refused() {
        let mut sharing = Sharing::default();
        let (l, id) = ledger();
        let s = build(
            l.get(&id).unwrap(),
            "AAAAAAAAAAAA",
            None,
            &places(),
            &Whereabouts::default(),
            None,
        );
        for n in 0..MAX_SHARES {
            sharing.shares.insert(
                EntryId(format!("e{n}")),
                ShareState {
                    sent: Some(s.clone()),
                    removed: false,
                    refused: None,
                },
            );
        }
        assert!(
            may_share(&sharing, &EntryId("e0".into())).is_ok(),
            "an update"
        );
        assert!(may_share(&sharing, &EntryId("new".into())).is_err());
    }
}
