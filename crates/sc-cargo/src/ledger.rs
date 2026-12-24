//! The contract ledger: one entry per accepted contract, plus entries added by hand.
//!
//! It learns from the tracked contract in telemetry (judged on every frame), from the allowlisted
//! game log lines when the host reads them, from contract-page text and from the player. Nothing
//! is removed except what the player clears. All of it is serde data, kept on the PC running
//! Hardpoint across restarts.

use crate::boxes::BoxSize;
use crate::ids::{EntryId, ItemRef};
use crate::parse::{self, Check, ParsedItem, ParsedPage};
use crate::places::{Place, PlaceId, PlaceIndex, normalise};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryState {
    Open,
    /// n of n objectives done while still tracked.
    LooksComplete,
    Done,
    /// Left the frame without n of n: untracked, abandoned or failed (the game does not say).
    Untracked,
    /// Its end time passed; offered for clearing.
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoneBy {
    /// n of n, then the tracked contract left the frame.
    Telemetry,
    /// `<MissionEnded>` COMPLETED or `<EndMission>` Complete.
    Log,
    Player,
}

/// Where a pickup or destination came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceSource {
    /// Suggested by the mod's "from > to" title part, for the player to confirm.
    Title,
    /// Named by the game's objective text.
    Game,
    /// Read from the contract page.
    Page,
    /// Set by the player.
    Player,
}

/// An item's pickup or destination.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceField {
    pub text: Option<String>,
    /// The matched place, when the text matched one.
    pub place: Option<PlaceId>,
    pub source: Option<PlaceSource>,
    /// The game named a different place than the player set; kept here, never written over.
    pub game_disagrees: Option<String>,
}

impl PlaceField {
    fn set(&mut self, text: &str, source: PlaceSource, places: &PlaceIndex) {
        self.text = Some(text.to_string());
        self.place = places.find(text).place().cloned();
        self.source = Some(source);
        self.game_disagrees = None;
    }

    fn same_as(&self, text: &str, places: &PlaceIndex) -> bool {
        match (&self.place, places.find(text).place()) {
            (Some(a), Some(b)) => a == b,
            _ => self.text.as_deref().map(normalise) == Some(normalise(text)),
        }
    }

    /// The game named the place: fills an empty or title-derived field; a field the player set
    /// that disagrees is flagged instead.
    fn game_named(&mut self, text: &str, places: &PlaceIndex) {
        match self.source {
            None | Some(PlaceSource::Title) | Some(PlaceSource::Game) => {
                self.set(text, PlaceSource::Game, places)
            }
            Some(PlaceSource::Page | PlaceSource::Player) if !self.same_as(text, places) => {
                self.game_disagrees = Some(text.to_string());
            }
            Some(_) => self.game_disagrees = None,
        }
    }
}

/// One cargo item: contract + commodity + pickup + destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: u32,
    pub commodity: String,
    pub scu_total: Option<u32>,
    pub scu_done: Option<u32>,
    pub pickup: PlaceField,
    pub destination: PlaceField,
    /// The system the game names while the destination is not yet known.
    pub destination_system: Option<String>,
    /// The `n` of the game log's `pickup_<guid>_<n>` and `dropoff_<guid>_<n>` objectives.
    pub objective_n: Option<u32>,
    pub picked_up: bool,
    /// The player's own "loaded" tap; the game never sets it.
    #[serde(default)]
    pub loaded: bool,
    pub delivered: bool,
    /// Values read from a screenshot that the player has to check.
    pub checks: Vec<Check>,
    /// Entered by the player: the game may update its progress, never its commodity or total.
    #[serde(default)]
    pub by_player: bool,
}

/// How an item's recorded boxes compare with its amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "eighths", rename_all = "snake_case")]
pub enum CountCheck {
    None,
    Match,
    /// Short by this many eighths of an SCU.
    Short(u32),
    Over(u32),
    /// The amount is not known yet.
    NoAmount,
}

/// Recorded boxes (in eighths of an SCU, as `CargoPlan::item_eighths` gives) against an amount.
pub fn count_check(recorded_eighths: u32, total_scu: Option<u32>) -> CountCheck {
    let Some(total) = total_scu else {
        return CountCheck::NoAmount;
    };
    let need = total * 8;
    match recorded_eighths {
        0 => CountCheck::None,
        r if r == need => CountCheck::Match,
        r if r < need => CountCheck::Short(need - r),
        r => CountCheck::Over(r - need),
    }
}

/// One ledger entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: EntryId,
    /// A, B, ... Z, AA: one sequence per ship, kept by the contract when the list reorders.
    pub letter: String,
    /// The crew member whose contract it is.
    pub owner: String,
    pub manual: bool,
    pub contract_id: Option<String>,
    pub mission_id: Option<String>,
    /// The title as the game sent it.
    pub title: String,
    pub giver: Option<String>,
    pub objective_texts: Vec<String>,
    pub objectives_completed: Option<u32>,
    pub objectives_total: Option<u32>,
    pub ends_at_ms: Option<i64>,
    pub first_seen_ms: i64,
    pub last_seen_ms: i64,
    pub state: EntryState,
    pub done_by: Option<DoneBy>,
    pub largest_box: Option<BoxSize>,
    pub items: Vec<Item>,
    next_item: u32,
}

impl Entry {
    pub fn item(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn item_ref(&self, item: &Item) -> ItemRef {
        ItemRef {
            entry: self.id.clone(),
            item: item.id,
        }
    }

    /// The title without the mod's tags and "from > to" part, for joins.
    pub fn plain_title(&self) -> String {
        parse::clean_title(&self.title).text
    }

    fn is_live(&self) -> bool {
        matches!(
            self.state,
            EntryState::Open | EntryState::LooksComplete | EntryState::Untracked
        )
    }

    fn add_item(&mut self, commodity: &str) -> &mut Item {
        let id = self.next_item;
        self.next_item += 1;
        self.items.push(Item {
            id,
            commodity: commodity.to_string(),
            scu_total: None,
            scu_done: None,
            pickup: PlaceField::default(),
            destination: PlaceField::default(),
            destination_system: None,
            objective_n: None,
            picked_up: false,
            loaded: false,
            delivered: false,
            checks: Vec::new(),
            by_player: false,
        });
        self.items.last_mut().expect("just pushed")
    }

    /// A new item for a commodity, with the title's "from > to" places as suggestions.
    fn new_item(&mut self, commodity: &str, title: &parse::Title, places: &PlaceIndex) -> usize {
        let item = self.add_item(commodity);
        if let Some(from) = &title.from {
            item.pickup.set(from, PlaceSource::Title, places);
        }
        if let Some(to) = &title.to {
            item.destination.set(to, PlaceSource::Title, places);
        }
        self.items.len() - 1
    }

    fn update_item(&mut self, index: usize, parsed: &ParsedItem, places: &PlaceIndex) -> u32 {
        let item = &mut self.items[index];
        item.scu_done = parsed.done.or(item.scu_done);
        if !item.by_player || item.scu_total.is_none() {
            item.scu_total = parsed.total.or(item.scu_total);
        }
        match &parsed.destination {
            Some(d) => {
                item.destination.game_named(d, places);
                item.destination_system = None;
            }
            None => {
                item.destination_system = parsed
                    .destination_system
                    .clone()
                    .or(item.destination_system.take())
            }
        }
        item.id
    }

    /// An objective from telemetry: updates the item of that commodity whose destination agrees,
    /// or adds one.
    fn apply_objective(&mut self, parsed: &ParsedItem, places: &PlaceIndex) -> u32 {
        let same = |i: &Item| {
            i.commodity.eq_ignore_ascii_case(&parsed.commodity)
                && parsed.destination.as_deref().is_none_or(|d| {
                    i.destination.text.is_none()
                        || i.destination.same_as(d, places)
                        || i.destination.source != Some(PlaceSource::Game)
                })
        };
        let index = match self.items.iter().position(same) {
            Some(i) => i,
            None => self.new_item(&parsed.commodity, &parse::clean_title(&self.title), places),
        };
        self.update_item(index, parsed, places)
    }
}

/// The tracked contract as one telemetry frame shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackedContract {
    pub contract_id: String,
    pub title: String,
    pub giver: Option<String>,
    pub current_objective: Option<String>,
    pub objectives_completed: Option<u32>,
    pub objectives_total: Option<u32>,
    pub ends_at_ms: Option<i64>,
}

/// What a telemetry frame did to the ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Tracked {
    Nothing,
    Updated {
        entry: EntryId,
    },
    Created {
        entry: EntryId,
    },
    /// The contract left the frame.
    Left {
        entry: EntryId,
        state: EntryState,
    },
    /// It may be a contract the ship already has (shared in game): ask the player, then call
    /// `Ledger::link_tracked`.
    Ask {
        candidates: Vec<EntryId>,
    },
}

/// The answer to joining a contract seen again, for example after an in-game share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShareJoin {
    Joined { entry: EntryId },
    Ask { candidates: Vec<EntryId> },
    New,
}

/// The ledger of one ship (or of one player, before any ship is shared).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    pub entries: Vec<Entry>,
    /// The entry telemetry tracked in the last frame, and whether it showed n of n.
    tracked: Option<(EntryId, bool)>,
    letters_used: u32,
    entries_made: u64,
}

/// The letter for the n-th contract: A to Z, then AA, AB and so on.
pub fn letter(n: u32) -> String {
    let mut n = n + 1;
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'A' + (n % 26) as u8);
        n /= 26;
    }
    out.reverse();
    String::from_utf8(out).expect("ASCII")
}

impl Ledger {
    pub fn get(&self, id: &EntryId) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == *id)
    }

    fn get_mut(&mut self, id: &EntryId) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.id == *id)
    }

    /// Adds an entry. `id_prefix` makes the id unique across a crew (for example the member id).
    fn create(
        &mut self,
        id_prefix: &str,
        owner: &str,
        title: &str,
        manual: bool,
        now_ms: i64,
    ) -> EntryId {
        self.entries_made += 1;
        let id = EntryId(format!("{id_prefix}-{}", self.entries_made));
        let letter = letter(self.letters_used);
        self.letters_used += 1;
        self.entries.push(Entry {
            id: id.clone(),
            letter,
            owner: owner.to_string(),
            manual,
            contract_id: None,
            mission_id: None,
            title: title.to_string(),
            giver: None,
            objective_texts: Vec::new(),
            objectives_completed: None,
            objectives_total: None,
            ends_at_ms: None,
            first_seen_ms: now_ms,
            last_seen_ms: now_ms,
            state: EntryState::Open,
            done_by: None,
            largest_box: None,
            items: Vec::new(),
            next_item: 0,
        });
        id
    }

    /// An entry typed in by the player.
    pub fn add_manual(
        &mut self,
        id_prefix: &str,
        owner: &str,
        title: &str,
        now_ms: i64,
    ) -> EntryId {
        self.create(id_prefix, owner, title, true, now_ms)
    }

    /// Adds an item by hand and returns its id.
    pub fn add_item(
        &mut self,
        entry: &EntryId,
        commodity: &str,
        scu_total: Option<u32>,
    ) -> Option<u32> {
        let item = self.get_mut(entry)?.add_item(commodity);
        item.scu_total = scu_total;
        item.by_player = true;
        Some(item.id)
    }

    /// Corrects an item the player entered: its commodity and total. Refused for the game's.
    pub fn edit_item(
        &mut self,
        entry: &EntryId,
        item: u32,
        commodity: Option<&str>,
        scu_total: Option<u32>,
    ) -> bool {
        let Some(it) = self.item_mut(entry, item).filter(|i| i.by_player) else {
            return false;
        };
        if let Some(c) = commodity.map(str::trim).filter(|c| !c.is_empty()) {
            it.commodity = c.to_string();
        }
        if let Some(n) = scu_total {
            it.scu_total = Some(n);
        }
        true
    }

    /// Removes an item the player entered. Refused for the game's.
    pub fn remove_item(&mut self, entry: &EntryId, item: u32) -> bool {
        let Some(e) = self.get_mut(entry) else {
            return false;
        };
        let before = e.items.len();
        e.items.retain(|i| !(i.id == item && i.by_player));
        e.items.len() != before
    }

    /// Sets an item's pickup or destination by hand.
    pub fn set_place(
        &mut self,
        entry: &EntryId,
        item: u32,
        pickup: bool,
        text: &str,
        places: &PlaceIndex,
    ) -> bool {
        let Some(it) = self
            .get_mut(entry)
            .and_then(|e| e.items.iter_mut().find(|i| i.id == item))
        else {
            return false;
        };
        let field = if pickup {
            &mut it.pickup
        } else {
            &mut it.destination
        };
        field.set(text, PlaceSource::Player, places);
        true
    }

    fn item_mut(&mut self, entry: &EntryId, item: u32) -> Option<&mut Item> {
        self.get_mut(entry)?.items.iter_mut().find(|i| i.id == item)
    }

    /// Sets an item's pickup or destination to a place picked from the list by the player.
    pub fn pick_place(&mut self, entry: &EntryId, item: u32, pickup: bool, place: &Place) -> bool {
        let Some(it) = self.item_mut(entry, item) else {
            return false;
        };
        let field = if pickup {
            &mut it.pickup
        } else {
            &mut it.destination
        };
        *field = PlaceField {
            text: Some(place.name.clone()),
            place: Some(place.id.clone()),
            source: Some(PlaceSource::Player),
            game_disagrees: None,
        };
        true
    }

    /// The player confirms a suggested place as it is.
    pub fn confirm_place(&mut self, entry: &EntryId, item: u32, pickup: bool) -> bool {
        let Some(it) = self.item_mut(entry, item) else {
            return false;
        };
        let field = if pickup {
            &mut it.pickup
        } else {
            &mut it.destination
        };
        if field.text.is_none() {
            return false;
        }
        field.source = Some(PlaceSource::Player);
        true
    }

    /// "Same as above": copies another item's pickup and destination, as set by the player.
    pub fn copy_places(&mut self, entry: &EntryId, item: u32, from: u32) -> bool {
        let Some(src) = self
            .get(entry)
            .and_then(|e| e.item(from))
            .map(|i| (i.pickup.clone(), i.destination.clone()))
        else {
            return false;
        };
        let Some(it) = self.item_mut(entry, item) else {
            return false;
        };
        let player = |mut f: PlaceField| {
            if f.text.is_some() {
                f.source = Some(PlaceSource::Player);
            }
            f.game_disagrees = None;
            f
        };
        it.pickup = player(src.0);
        it.destination = player(src.1);
        true
    }

    /// Adds a contract page's items to an entry. A line already there (same commodity, pickup and
    /// destination) is not added twice, so several snips of one long page can be added.
    pub fn add_page(
        &mut self,
        entry: &EntryId,
        page: &ParsedPage,
        places: &PlaceIndex,
    ) -> Vec<u32> {
        let Some(e) = self.get_mut(entry) else {
            return Vec::new();
        };
        if page.largest_box.is_some() {
            e.largest_box = page.largest_box;
        }
        let mut added = Vec::new();
        for p in &page.items {
            let same = |i: &Item| {
                i.commodity.eq_ignore_ascii_case(&p.commodity)
                    && p.pickup
                        .as_deref()
                        .is_none_or(|t| i.pickup.text.is_none() || i.pickup.same_as(t, places))
                    && p.destination.as_deref().is_none_or(|t| {
                        i.destination.text.is_none() || i.destination.same_as(t, places)
                    })
            };
            let item = match e.items.iter().position(same) {
                Some(i) => &mut e.items[i],
                None => {
                    let item = e.add_item(&p.commodity);
                    added.push(item.id);
                    item
                }
            };
            item.scu_total = p.total.or(item.scu_total);
            item.scu_done = p.done.or(item.scu_done);
            if let Some(t) = &p.pickup {
                item.pickup.set(t, PlaceSource::Page, places);
            }
            if let Some(t) = &p.destination {
                item.destination.set(t, PlaceSource::Page, places);
            }
            item.checks = p.checks.clone();
        }
        added
    }

    // ---------- Telemetry ----------

    /// Judges one telemetry frame's tracked contract (None when the frame has none). Call it on
    /// every frame, never on a sampled timer, or the last n-of-n frame before completion is
    /// missed.
    pub fn observe_tracked(
        &mut self,
        frame: Option<&TrackedContract>,
        id_prefix: &str,
        owner: &str,
        places: &PlaceIndex,
        now_ms: i64,
    ) -> Tracked {
        let Some(frame) = frame else {
            let Some((id, complete)) = self.tracked.take() else {
                return Tracked::Nothing;
            };
            let Some(e) = self.get_mut(&id) else {
                return Tracked::Nothing;
            };
            if e.state != EntryState::Done {
                if complete {
                    e.state = EntryState::Done;
                    e.done_by = Some(DoneBy::Telemetry);
                } else {
                    e.state = EntryState::Untracked;
                }
            }
            return Tracked::Left {
                entry: id,
                state: e.state,
            };
        };

        let found = self.match_tracked(frame, owner, now_ms);
        let (id, created) = match found {
            Some(id) => (id, false),
            None => match self.join_share(&frame.title, &[]) {
                ShareJoin::Ask { candidates } => return Tracked::Ask { candidates },
                _ => (
                    self.create(id_prefix, owner, &frame.title, false, now_ms),
                    true,
                ),
            },
        };
        self.update_tracked(&id, frame, places, now_ms);
        if created {
            Tracked::Created { entry: id }
        } else {
            Tracked::Updated { entry: id }
        }
    }

    /// Joins the tracked contract to the entry the player picked, or makes a new one.
    pub fn link_tracked(
        &mut self,
        frame: &TrackedContract,
        entry: Option<&EntryId>,
        id_prefix: &str,
        owner: &str,
        places: &PlaceIndex,
        now_ms: i64,
    ) -> EntryId {
        let id = match entry {
            Some(id) if self.get(id).is_some() => id.clone(),
            _ => self.create(id_prefix, owner, &frame.title, false, now_ms),
        };
        if let Some(e) = self.get_mut(&id) {
            e.contract_id = Some(frame.contract_id.clone());
        }
        self.update_tracked(&id, frame, places, now_ms);
        id
    }

    /// The entry a tracked frame belongs to: the same contract and end time among live entries,
    /// else a log-only accept with the same title seen before (title plus time).
    fn match_tracked(&self, frame: &TrackedContract, owner: &str, now_ms: i64) -> Option<EntryId> {
        let live = || {
            self.entries
                .iter()
                .filter(|e| e.is_live() || e.state == EntryState::Expired)
        };
        let by_contract = live()
            .filter(|e| e.contract_id.as_deref() == Some(frame.contract_id.as_str()))
            .find(|e| {
                e.ends_at_ms.is_none()
                    || frame.ends_at_ms.is_none()
                    || e.ends_at_ms == frame.ends_at_ms
            });
        if let Some(e) = by_contract {
            return Some(e.id.clone());
        }
        let title = parse::clean_title(&frame.title).text;
        live()
            .filter(|e| e.contract_id.is_none() && e.mission_id.is_some() && e.owner == owner)
            .filter(|e| e.first_seen_ms <= now_ms && e.plain_title() == title)
            .max_by_key(|e| e.first_seen_ms)
            .map(|e| e.id.clone())
    }

    fn update_tracked(
        &mut self,
        id: &EntryId,
        frame: &TrackedContract,
        places: &PlaceIndex,
        now_ms: i64,
    ) {
        let Some(e) = self.get_mut(id) else { return };
        e.contract_id = Some(frame.contract_id.clone());
        e.title = frame.title.clone();
        e.giver = frame.giver.clone().or(e.giver.take());
        e.objectives_total = frame.objectives_total.or(e.objectives_total);
        e.objectives_completed = frame.objectives_completed;
        e.ends_at_ms = frame.ends_at_ms.or(e.ends_at_ms);
        e.last_seen_ms = now_ms;
        if let Some(text) = &frame.current_objective {
            if !e.objective_texts.contains(text) {
                e.objective_texts.push(text.clone());
            }
            if let Some(parsed) = parse::parse_objective(text) {
                e.apply_objective(&parsed, places);
            }
        }
        let complete = matches!((e.objectives_completed, e.objectives_total), (Some(d), Some(t)) if t > 0 && d >= t);
        if e.state != EntryState::Done {
            e.state = if complete {
                EntryState::LooksComplete
            } else {
                EntryState::Open
            };
        }
        self.tracked = Some((id.clone(), complete));
    }

    // ---------- Game log (allowlisted fields only) ----------

    /// "Contract Accepted": the title and `MissionId`.
    pub fn log_accepted(
        &mut self,
        mission_id: &str,
        title: &str,
        id_prefix: &str,
        owner: &str,
        now_ms: i64,
    ) -> EntryId {
        if let Some(e) = self
            .entries
            .iter()
            .find(|e| e.mission_id.as_deref() == Some(mission_id))
        {
            return e.id.clone();
        }
        let id = self.create(id_prefix, owner, title, false, now_ms);
        self.get_mut(&id).expect("created").mission_id = Some(mission_id.to_string());
        id
    }

    /// "New Objective": the text, `MissionId` and `ObjectiveId` (`dropoff_<guid>_<n>`).
    pub fn log_objective(
        &mut self,
        mission_id: &str,
        objective_id: &str,
        text: &str,
        places: &PlaceIndex,
    ) -> Option<u32> {
        let e = self
            .entries
            .iter_mut()
            .find(|e| e.mission_id.as_deref() == Some(mission_id))?;
        let parsed = parse::parse_objective(text)?;
        let n = objective_number(objective_id);
        let index = n
            .and_then(|n| e.items.iter().position(|i| i.objective_n == Some(n)))
            .or_else(|| {
                e.items.iter().position(|i| {
                    i.objective_n.is_none() && i.commodity.eq_ignore_ascii_case(&parsed.commodity)
                })
            });
        let index = match index {
            Some(i) => i,
            None => e.new_item(&parsed.commodity, &parse::clean_title(&e.title), places),
        };
        let id = e.update_item(index, &parsed, places);
        e.items[index].objective_n = n;
        if !e.objective_texts.iter().any(|t| t == text) {
            e.objective_texts.push(text.to_string());
        }
        Some(id)
    }

    /// `<ObjectiveUpserted>`: `mission_id`, `objective_id` and `state`. A completed pickup or
    /// dropoff marks its item picked up or delivered.
    pub fn log_objective_state(&mut self, mission_id: &str, objective_id: &str, completed: bool) {
        if !completed {
            return;
        }
        let Some(e) = self
            .entries
            .iter_mut()
            .find(|e| e.mission_id.as_deref() == Some(mission_id))
        else {
            return;
        };
        let Some(n) = objective_number(objective_id) else {
            return;
        };
        let Some(item) = e.items.iter_mut().find(|i| i.objective_n == Some(n)) else {
            return;
        };
        if objective_id.starts_with("pickup_") {
            item.picked_up = true;
        } else if objective_id.starts_with("dropoff_") {
            item.delivered = true;
            item.picked_up = true;
            item.scu_done = item.scu_total;
        }
    }

    /// `<MissionEnded>` or `<EndMission>`: completed marks the entry done; any other end leaves it
    /// for the player as untracked or abandoned.
    pub fn log_ended(&mut self, mission_id: &str, completed: bool) -> Option<EntryId> {
        let e = self
            .entries
            .iter_mut()
            .find(|e| e.mission_id.as_deref() == Some(mission_id))?;
        if completed {
            e.state = EntryState::Done;
            e.done_by = Some(DoneBy::Log);
        } else if e.state != EntryState::Done {
            e.state = EntryState::Untracked;
        }
        Some(e.id.clone())
    }

    // ---------- The player ----------

    /// The player's "loaded" tap on a step, or its undo.
    pub fn set_loaded(&mut self, entry: &EntryId, item: u32, loaded: bool) -> bool {
        let Some(it) = self.item_mut(entry, item) else {
            return false;
        };
        it.loaded = loaded;
        true
    }

    pub fn mark_done(&mut self, id: &EntryId) -> bool {
        let Some(e) = self.get_mut(id) else {
            return false;
        };
        e.state = EntryState::Done;
        e.done_by = Some(DoneBy::Player);
        true
    }

    /// Removes an entry. Its letter is not given out again.
    pub fn clear(&mut self, id: &EntryId) -> Option<Entry> {
        let i = self.entries.iter().position(|e| e.id == *id)?;
        if self.tracked.as_ref().is_some_and(|(t, _)| t == id) {
            self.tracked = None;
        }
        Some(self.entries.remove(i))
    }

    /// Marks entries whose end time has passed as expired, and returns them to offer for
    /// clearing. Nothing is cleared by itself.
    pub fn expire(&mut self, now_ms: i64) -> Vec<EntryId> {
        let mut out = Vec::new();
        for e in &mut self.entries {
            if e.is_live() && e.ends_at_ms.is_some_and(|t| t < now_ms) {
                e.state = EntryState::Expired;
                out.push(e.id.clone());
            }
        }
        out
    }

    /// Finds the entry a contract seen again belongs to (an in-game share arriving late), by its
    /// title and, when given, its items' commodities and amounts. One sure match joins; a title
    /// match that is not sure asks.
    pub fn join_share(&self, title: &str, items: &[(String, u32)]) -> ShareJoin {
        let title = parse::clean_title(title).text;
        let candidates: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| e.is_live() && e.plain_title() == title)
            .collect();
        if candidates.is_empty() {
            return ShareJoin::New;
        }
        let key = |list: Vec<(String, u32)>| {
            let mut list: Vec<(String, u32)> =
                list.into_iter().map(|(c, n)| (normalise(&c), n)).collect();
            list.sort();
            list
        };
        let wanted = key(items.to_vec());
        let sure: Vec<&Entry> = candidates
            .iter()
            .copied()
            .filter(|e| {
                !wanted.is_empty()
                    && key(e
                        .items
                        .iter()
                        .filter_map(|i| Some((i.commodity.clone(), i.scu_total?)))
                        .collect())
                        == wanted
            })
            .collect();
        match sure.as_slice() {
            [one] => ShareJoin::Joined {
                entry: one.id.clone(),
            },
            _ => ShareJoin::Ask {
                candidates: candidates.iter().map(|e| e.id.clone()).collect(),
            },
        }
    }
}

fn objective_number(objective_id: &str) -> Option<u32> {
    objective_id.rsplit('_').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::tests::index;

    const LING: &str =
        "Cargo Hauling Opportunity with Ling Hauling | Levski > NB Int. Spaceport [100 Rep] [BP]";

    fn frame(objective: Option<&str>, done: Option<u32>) -> TrackedContract {
        TrackedContract {
            contract_id: "contract-1".into(),
            title: LING.into(),
            giver: Some("Ling Family Hauling".into()),
            current_objective: objective.map(str::to_string),
            objectives_completed: done,
            objectives_total: Some(4),
            ends_at_ms: None,
        }
    }

    #[test]
    fn letters_run_past_z() {
        assert_eq!(letter(0), "A");
        assert_eq!(letter(25), "Z");
        assert_eq!(letter(26), "AA");
        assert_eq!(letter(27), "AB");
        assert_eq!(letter(26 + 26 * 26), "AAA");
    }

    #[test]
    fn n_of_n_then_gone_is_done() {
        let places = index();
        let mut l = Ledger::default();
        let first = l.observe_tracked(
            Some(&frame(
                Some("Deliver 0/24 SCU of Distilled Spirits to Stanton System"),
                None,
            )),
            "me",
            "you",
            &places,
            1,
        );
        let Tracked::Created { entry } = first else {
            panic!("{first:?}")
        };
        let e = l.get(&entry).unwrap();
        assert_eq!(e.letter, "A");
        assert_eq!(e.items.len(), 1);
        let spirits = &e.items[0];
        assert_eq!(
            spirits.destination.text.as_deref(),
            Some("NB Int. Spaceport")
        );
        assert_eq!(spirits.destination.source, Some(PlaceSource::Title));
        assert_eq!(spirits.destination_system.as_deref(), Some("Stanton"));

        // Revision 2 names the destination: the title's suggestion becomes "from the game".
        l.observe_tracked(
            Some(&frame(
                Some("Deliver 0/24 SCU of Distilled Spirits to NB Int. Spaceport"),
                None,
            )),
            "me",
            "you",
            &places,
            2,
        );
        let spirits = &l.get(&entry).unwrap().items[0];
        assert_eq!(spirits.destination.source, Some(PlaceSource::Game));
        assert_eq!(
            spirits.destination.place.as_deref(),
            Some("stanton.microtech.nb-int-spaceport")
        );
        assert_eq!(spirits.destination_system, None);

        l.observe_tracked(Some(&frame(None, Some(4))), "me", "you", &places, 3);
        assert_eq!(l.get(&entry).unwrap().state, EntryState::LooksComplete);
        let left = l.observe_tracked(None, "me", "you", &places, 4);
        assert_eq!(
            left,
            Tracked::Left {
                entry: entry.clone(),
                state: EntryState::Done
            }
        );
        assert_eq!(l.get(&entry).unwrap().done_by, Some(DoneBy::Telemetry));
        assert_eq!(
            l.observe_tracked(None, "me", "you", &places, 5),
            Tracked::Nothing
        );
    }

    #[test]
    fn gone_without_n_of_n_stays_untracked_and_comes_back() {
        let places = index();
        let mut l = Ledger::default();
        let f = frame(
            Some("Deliver 0/24 SCU of Distilled Spirits to Stanton System"),
            None,
        );
        l.observe_tracked(Some(&f), "me", "you", &places, 1);
        let Tracked::Left { entry, state } = l.observe_tracked(None, "me", "you", &places, 2)
        else {
            panic!()
        };
        assert_eq!(state, EntryState::Untracked);
        assert_eq!(
            l.observe_tracked(Some(&f), "me", "you", &places, 3),
            Tracked::Updated {
                entry: entry.clone()
            }
        );
        assert_eq!(l.get(&entry).unwrap().state, EntryState::Open);
        assert_eq!(l.entries.len(), 1);
    }

    #[test]
    fn a_hand_set_destination_that_disagrees_is_flagged() {
        let places = index();
        let mut l = Ledger::default();
        let id = l.add_manual("me", "you", LING, 1);
        let item = l.add_item(&id, "Distilled Spirits", Some(24)).unwrap();
        l.set_place(&id, item, false, "Levski", &places);
        l.get_mut(&id).unwrap().contract_id = Some("contract-1".into());
        l.observe_tracked(
            Some(&frame(
                Some("Deliver 0/24 SCU of Distilled Spirits to NB Int. Spaceport"),
                None,
            )),
            "me",
            "you",
            &places,
            2,
        );
        let dest = &l.get(&id).unwrap().items[0].destination;
        assert_eq!(dest.text.as_deref(), Some("Levski"));
        assert_eq!(dest.game_disagrees.as_deref(), Some("NB Int. Spaceport"));
    }

    #[test]
    fn log_lines_fill_and_complete_an_entry() {
        let places = index();
        let mut l = Ledger::default();
        let id = l.log_accepted("m1", "Cargo Hauling Opportunity with Ling Hauling | Levski > NB Int. Spaceport <EM4>[100 Rep] [BP]</EM4>", "me", "you", 1);
        let lines = [
            "Deliver 0/24 SCU of Distilled Spirits to Stanton System",
            "Deliver 0/12 SCU of Party Favors to Stanton System",
            "Deliver 0/3 SCU of Audio-Visual Equipment to Stanton System",
            "Deliver 0/3 SCU of Souvenirs to Stanton System",
        ];
        for (n, text) in lines.iter().enumerate() {
            l.log_objective("m1", &format!("dropoff_guid_{n}"), text, &places)
                .unwrap();
        }
        assert_eq!(l.get(&id).unwrap().items.len(), 4);
        // Telemetry's first frame joins the log's entry by title and time.
        let t = l.observe_tracked(Some(&frame(Some(lines[0]), None)), "me", "you", &places, 2);
        assert_eq!(t, Tracked::Updated { entry: id.clone() });
        assert_eq!(l.entries.len(), 1);
        l.log_objective_state("m1", "pickup_guid_0", true);
        l.log_objective_state("m1", "dropoff_guid_3", true);
        let e = l.get(&id).unwrap();
        assert!(e.items[0].picked_up && !e.items[0].delivered);
        assert!(e.items[3].delivered);
        assert_eq!(l.log_ended("m1", true), Some(id.clone()));
        assert_eq!(l.get(&id).unwrap().state, EntryState::Done);
        assert_eq!(l.get(&id).unwrap().done_by, Some(DoneBy::Log));
    }

    #[test]
    fn expired_is_offered_never_cleared() {
        let places = index();
        let mut l = Ledger::default();
        let mut f = frame(None, None);
        f.ends_at_ms = Some(100);
        l.observe_tracked(Some(&f), "me", "you", &places, 1);
        assert_eq!(l.expire(50), Vec::<EntryId>::new());
        let gone = l.expire(150);
        assert_eq!(gone.len(), 1);
        assert_eq!(l.entries[0].state, EntryState::Expired);
        assert!(l.clear(&gone[0]).is_some());
        assert!(l.entries.is_empty());
        let next = l.add_manual("me", "you", "Copper run", 200);
        assert_eq!(l.get(&next).unwrap().letter, "B");
    }

    #[test]
    fn loaded_is_the_players_tap_only() {
        let places = index();
        let mut l = Ledger::default();
        let id = l.log_accepted("m1", "Copper run", "me", "you", 1);
        l.log_objective(
            "m1",
            "dropoff_guid_0",
            "Deliver 0/4 SCU of Copper to Stanton System",
            &places,
        )
        .unwrap();
        l.log_objective_state("m1", "pickup_guid_0", true);
        l.log_objective_state("m1", "dropoff_guid_0", true);
        let item = &l.get(&id).unwrap().items[0];
        assert!(item.picked_up && item.delivered && !item.loaded);
        assert!(l.set_loaded(&id, 0, true));
        assert!(l.get(&id).unwrap().items[0].loaded);
        assert!(l.set_loaded(&id, 0, false), "undo");
        assert!(!l.get(&id).unwrap().items[0].loaded);
        assert!(!l.set_loaded(&id, 9, true));
        // An item saved before the tap existed reads as not loaded.
        let mut v = serde_json::to_value(&l).unwrap();
        v["entries"][0]["items"][0]
            .as_object_mut()
            .unwrap()
            .remove("loaded");
        let back: Ledger = serde_json::from_value(v).unwrap();
        assert!(!back.entries[0].items[0].loaded);
    }

    #[test]
    fn mark_done_by_hand() {
        let mut l = Ledger::default();
        let id = l.add_manual("me", "you", "Copper run", 1);
        assert!(l.mark_done(&id));
        assert_eq!(l.get(&id).unwrap().done_by, Some(DoneBy::Player));
    }

    #[test]
    fn late_share_joins_by_title_items_and_amounts() {
        let mut l = Ledger::default();
        let a = l.add_manual("w1", "wingmate", "Small Haul", 1);
        l.add_item(&a, "Tungsten", Some(5));
        l.add_item(&a, "Tungsten", Some(6));
        let items = vec![("tungsten".to_string(), 6), ("Tungsten".to_string(), 5)];
        assert_eq!(
            l.join_share("Small Haul [BP]", &items),
            ShareJoin::Joined { entry: a.clone() }
        );
        assert_eq!(
            l.join_share("Small Haul", &[("Tungsten".into(), 9)]),
            ShareJoin::Ask {
                candidates: vec![a.clone()]
            }
        );
        assert_eq!(l.join_share("Big Haul", &items), ShareJoin::New);
        // A second accept of the same title makes it unsure.
        let b = l.add_manual("me", "you", "Small Haul", 2);
        l.add_item(&b, "Tungsten", Some(5));
        l.add_item(&b, "Tungsten", Some(6));
        assert_eq!(
            l.join_share("Small Haul", &items),
            ShareJoin::Ask {
                candidates: vec![a, b]
            }
        );
    }

    #[test]
    fn places_picked_confirmed_and_copied_by_the_player() {
        let places = index();
        let mut l = Ledger::default();
        l.observe_tracked(
            Some(&frame(
                Some("Deliver 0/24 SCU of Distilled Spirits to Stanton System"),
                None,
            )),
            "me",
            "you",
            &places,
            1,
        );
        let id = l.entries[0].id.clone();
        let second = l.add_item(&id, "Party Favors", Some(12)).unwrap();
        assert!(l.confirm_place(&id, 0, false));
        assert_eq!(
            l.get(&id).unwrap().items[0].destination.source,
            Some(PlaceSource::Player)
        );
        assert!(
            !l.confirm_place(&id, second, true),
            "nothing to confirm yet"
        );
        let tressler = places.get("stanton.port-tressler").unwrap().clone();
        assert!(l.pick_place(&id, 0, true, &tressler));
        assert!(l.copy_places(&id, second, 0));
        let item = l.get(&id).unwrap().item(second).unwrap();
        assert_eq!(item.pickup.place.as_deref(), Some("stanton.port-tressler"));
        assert_eq!(item.destination.source, Some(PlaceSource::Player));
    }

    #[test]
    fn count_checks() {
        assert_eq!(count_check(0, Some(24)), CountCheck::None);
        assert_eq!(count_check(24 * 8, Some(24)), CountCheck::Match);
        assert_eq!(count_check(12 * 8, Some(24)), CountCheck::Short(96));
        assert_eq!(count_check(25 * 8, Some(24)), CountCheck::Over(8));
        assert_eq!(count_check(8, None), CountCheck::NoAmount);
    }

    #[test]
    fn round_trips_as_json() {
        let places = index();
        let mut l = Ledger::default();
        l.observe_tracked(
            Some(&frame(
                Some("Deliver 0/24 SCU of Distilled Spirits to Stanton System"),
                None,
            )),
            "me",
            "you",
            &places,
            1,
        );
        let json = serde_json::to_string(&l).unwrap();
        let back: Ledger = serde_json::from_str(&json).unwrap();
        assert_eq!(back, l);
    }
}
