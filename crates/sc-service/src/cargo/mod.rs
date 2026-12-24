//! The Cargo and Map tabs' data (cargo build plan 3.3 to 3.9): the contract ledger, the ship's
//! grid plan, the route and the places learned here, on the PC running Hardpoint only.
//!
//! - **Kept until the player clears it.** `cargo.json` (the ledger and the plans) and
//!   `cargo-places.json` (places learned from telemetry) sit beside `fleet-layout.json`. No
//!   history: an entry the player clears is gone.
//! - **Host and companion.** A companion's page runs here over the relay link, so both show the
//!   same data at once and every `cargo.*` message works the same from either. Reading a picture
//!   is the contract inputs' (`contract.*`), whose policy keeps the picture on the game PC.
//! - **The ledger** is the contract inputs' ([`crate::contracts`]), fed by telemetry and the game
//!   log; this store keeps it on disk and changes it for the player.
//! - **Crew sharing** goes through [`crate::fleet::crew`]: while a shared ship is in use and the
//!   Cargo tab is on, the plan and this player's entries go to its crew. Hiding the tab stops it.
//! - **Never a game action.** Telemetry is read and shown; nothing here presses anything.

mod share;
pub mod telemetry;
mod view;

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::watch;

use sc_cargo::ledger::ShareJoin;
use sc_cargo::places::LocalPlaces;
use sc_cargo::{
    AutoPlaceOptions, BoxCargo, BoxId, BoxSize, CargoPlan, Entry, EntryId, Extent, GridFile,
    ItemRef, Ledger, PlaceIndex, RemoveError, Route, RouteItem, Selection, Setup, auto_place_with,
    plan_route,
};
use sc_core::ControlCore;

use crate::app_settings;
use crate::contracts::ContractInputs;
use crate::fleet::board::FleetBoard;
use crate::fleet::crew::FleetCrew;
use crate::json::to_pretty_text;
use telemetry::Live;

pub const FILE: &str = "cargo.json";
pub const PLACES_FILE: &str = "cargo-places.json";
/// The field in app-settings.json.
pub const SETTINGS_KEY: &str = "cargo";
const FORMAT: u32 = 1;
/// The route's capacity with no ship known: large enough that no stop reads as over.
pub(crate) const NO_SHIP_CAPACITY: u32 = 1_000_000;
/// This player's entries and boxes, as the crew sees the owner.
pub const ME: &str = "you";

pub static GRIDS_JSON: &str = include_str!("../../../../data/cargo-grids.json");
static COMMODITIES_JSON: &str = include_str!("../../../../data/commodities.json");

/// The commodity names for the search (the game's English strings, names only).
fn commodities() -> Value {
    let file: Value =
        serde_json::from_str(COMMODITIES_JSON).expect("the shipped commodity list is JSON");
    let names: Vec<Value> = file["commodities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.get("name").cloned())
        .collect();
    json!({ "commodities": names })
}

pub static SYSTEMS_JSON: &str = include_str!("../../../../data/places/systems.json");
static SURFACE_JSON: &str = include_str!("../../../../data/places/surface-places.json");
static API_JSON: &str = include_str!("../../../../data/places/surface-places.api.json");

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What `cargo.json` holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    format: u32,
    /// Makes this PC's entry ids unique across a crew.
    id_prefix: String,
    ledger: Ledger,
    /// One plan per ship (the list entry's key), whatever module is fitted.
    plans: BTreeMap<String, CargoPlan>,
    /// The ship picked from the dropdown; none follows the game. Sitting in another ship clears it.
    ship_pick: Option<String>,
    /// After ROUTE the contract order follows the stops.
    routed: bool,
    event_mode: bool,
    /// Share hints the player dismissed.
    share_dismissed: Vec<EntryId>,
    /// The ship the player last sat in, kept when they leave the seat.
    #[serde(default)]
    last_seated: Option<String>,
    /// The module last chosen per ship and slot: the game does not say which is fitted.
    #[serde(default)]
    modules: BTreeMap<String, Selection>,
    /// Per ship and module: the player's unload order, grids off for auto-place, sides swapped.
    #[serde(default)]
    grid_prefs: BTreeMap<String, GridPrefs>,
    /// Share to CIC: the shared entries, the location tick, the first-press text read.
    #[serde(default)]
    board: share::Sharing,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct GridPrefs {
    /// Rank per grid id, 1 off first; none takes the data's order, if it has one.
    unload: Option<BTreeMap<String, u32>>,
    /// Grids auto-place leaves alone.
    off: BTreeSet<String>,
    /// The mirror grids' names exchanged.
    swapped: bool,
}

/// The ship on screen as fitted.
struct Current {
    key: String,
    selection: Selection,
    /// Whether the game's class named the module, else it is remembered or the default.
    module_from_game: bool,
    setup_key: String,
    setup: Setup,
    prefs: GridPrefs,
}

impl Current {
    /// The unload order auto-place uses: the player's, else the data's.
    fn unload(&self) -> Option<&BTreeMap<String, u32>> {
        self.prefs.unload.as_ref().or(self.setup.unload.as_ref())
    }
}

impl Default for Saved {
    fn default() -> Self {
        let mut b = [0u8; 4];
        let _ = getrandom::fill(&mut b);
        Self {
            format: FORMAT,
            id_prefix: b.iter().map(|x| format!("{x:02x}")).collect(),
            ledger: Ledger::default(),
            plans: BTreeMap::new(),
            ship_pick: None,
            routed: false,
            event_mode: false,
            share_dismissed: Vec::new(),
            last_seated: None,
            modules: BTreeMap::new(),
            grid_prefs: BTreeMap::new(),
            board: share::Sharing::default(),
        }
    }
}

/// The app setting: the tab on or off, and whether the first-run screen was seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub tab: bool,
    pub first_run_seen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tab: true,
            first_run_seen: false,
        }
    }
}

/// The shared ship this tab shows and edits, and its plan when another player owns it.
#[derive(Debug, Clone, Default)]
struct Using {
    ship: String,
    /// Another owner's plan as last received (or as changed here); none for this player's own.
    plan: Option<CargoPlan>,
    received: Option<Value>,
    /// The ship's letters, one sequence across all owners; a letter stays with its contract.
    letters: BTreeMap<EntryId, String>,
}

/// A crew member's contract on the shared ship: whose it is, and whether they are still aboard.
pub(crate) struct Remote {
    owner: String,
    handle: String,
    on_crew: bool,
}

/// An entry on the ship: this player's own (no remote), or a crew member's.
pub(crate) type ShipEntry = (Entry, Option<Remote>);

struct Inner {
    saved: Saved,
    settings: Settings,
    places: PlaceIndex,
    local: LocalPlaces,
    live: Live,
    here: Option<String>,
    using: Option<Using>,
    /// What the board's connection was sent, and the live readings a share takes.
    link: share::Link,
    whereabouts: share::Whereabouts,
    arrival: share::Arrival,
}

pub struct CargoStore {
    file: Option<PathBuf>,
    places_file: Option<PathBuf>,
    settings_file: Option<PathBuf>,
    grids: GridFile,
    inner: Mutex<Inner>,
    changes: watch::Sender<u64>,
    contracts: Arc<ContractInputs>,
    crew: Mutex<Option<Arc<FleetCrew>>>,
    board: Mutex<Option<Arc<FleetBoard>>>,
    /// A change the board may need to hear of; a run of them is one send.
    board_due: tokio::sync::Notify,
    /// A problem reading `cargo.json`, said once.
    pub file_problem: Option<String>,
    /// The last save's problem, shown on the tab until a save works.
    save_problem: Mutex<Option<String>>,
    game: Mutex<Option<Arc<crate::game_connection::GameConnection>>>,
}

fn read_json<T: for<'de> Deserialize<'de>>(file: Option<&Path>) -> Result<Option<T>, String> {
    let Some(file) = file else { return Ok(None) };
    match fs::read_to_string(file) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| format!("{} could not be read ({e})", file.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} could not be read ({e})", file.display())),
    }
}

fn write_json(file: Option<&Path>, value: &impl Serialize) -> io::Result<()> {
    let Some(file) = file else { return Ok(()) };
    if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("json.tmp");
    fs::write(&tmp, to_pretty_text(value))?;
    fs::rename(&tmp, file)
}

fn read_settings(file: Option<&Path>) -> Settings {
    let Some(file) = file else {
        return Settings::default();
    };
    fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get(SETTINGS_KEY).cloned())
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn size_of(msg: &Value) -> Result<BoxSize, String> {
    msg.get("size")
        .and_then(Value::as_f64)
        .and_then(|s| BoxSize::ALL.into_iter().find(|b| b.scu() == s))
        .ok_or_else(|| "size must be a box size in SCU".to_owned())
}

fn text<'a>(msg: &'a Value, key: &str) -> Result<&'a str, String> {
    msg.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{key} must be a string"))
}

fn uint(msg: &Value, key: &str) -> Result<u32, String> {
    msg.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| format!("{key} must be a whole number"))
}

fn item_ref(msg: &Value) -> Result<ItemRef, String> {
    Ok(ItemRef {
        entry: EntryId(text(msg, "entry")?.to_owned()),
        item: uint(msg, "item")?,
    })
}

fn problems(list: &[String]) -> Value {
    json!({ "problems": list })
}

fn ok() -> Value {
    problems(&[])
}

fn refused(text: impl Into<String>) -> Value {
    json!({ "problems": [text.into()] })
}

impl CargoStore {
    /// The store, reading its files from `settings_dir` (in memory only without one).
    pub fn new(settings_dir: Option<&Path>, contracts: Arc<ContractInputs>) -> Self {
        let file = settings_dir.map(|d| d.join(FILE));
        let places_file = settings_dir.map(|d| d.join(PLACES_FILE));
        let settings_file = settings_dir.map(|d| d.join(app_settings::FILE));
        let settings = read_settings(settings_file.as_deref());
        let (saved, file_problem) = match read_json::<Saved>(file.as_deref()) {
            Ok(saved) => (saved.unwrap_or_default(), None),
            Err(problem) => {
                tracing::error!("[cargo] {problem}; starting an empty ledger and keeping the file");
                (Saved::default(), Some(problem))
            }
        };
        let local: LocalPlaces = read_json(places_file.as_deref())
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut places = PlaceIndex::load(SYSTEMS_JSON, SURFACE_JSON, API_JSON)
            .expect("the shipped place files load");
        local.apply(&mut places);
        let grids = GridFile::from_json(GRIDS_JSON).expect("the shipped grid file loads");
        let mut saved = saved;
        migrate(&grids, &mut saved);
        // A test build of 0.3 kept the location in the saved share.
        for sent in saved
            .board
            .shares
            .values_mut()
            .filter_map(|s| s.sent.as_mut())
        {
            sent.location = None;
        }
        // The contract inputs feed the ledger; it is kept here, across restarts.
        *contracts.ledger() = saved.ledger.clone();
        Self {
            // A file that did not read is not written over.
            file: if file_problem.is_some() { None } else { file },
            places_file,
            settings_file,
            grids,
            inner: Mutex::new(Inner {
                saved,
                settings,
                places,
                local,
                live: Live::default(),
                here: None,
                using: None,
                link: share::Link::default(),
                whereabouts: share::Whereabouts::default(),
                arrival: share::Arrival::default(),
            }),
            changes: watch::Sender::new(0),
            crew: Mutex::new(None),
            board: Mutex::new(None),
            board_due: tokio::sync::Notify::new(),
            contracts,
            file_problem,
            save_problem: Mutex::new(None),
            game: Mutex::new(None),
        }
    }

    /// Settings > Game connection, for the log reader's folder on the tab.
    pub fn attach_game(&self, game: Arc<crate::game_connection::GameConnection>) {
        *lock(&self.game) = Some(game);
    }

    /// Ship sharing, once the fleet client is made.
    pub fn attach_crew(&self, crew: Arc<FleetCrew>) {
        *lock(&self.crew) = Some(crew);
    }

    /// The contract board on a CIC relay, once the fleet client is made.
    pub fn attach_board(&self, board: Arc<FleetBoard>) {
        *lock(&self.board) = Some(board);
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    fn changed(&self) {
        self.changes.send_modify(|n| *n += 1);
    }

    pub fn enabled(&self) -> bool {
        lock(&self.inner).settings.tab
    }

    fn save(&self, inner: &Inner) {
        let mut saved = serde_json::to_value(&inner.saved).expect("the ledger file serializes");
        saved["ledger"] =
            serde_json::to_value(&*self.contracts.ledger()).expect("the ledger serializes");
        let problem = write_json(self.file.as_deref(), &saved).err().map(|e| {
            let where_ = self
                .file
                .as_deref()
                .map_or_else(String::new, |f| f.display().to_string());
            tracing::error!("[cargo] the ledger could not be saved to {where_}: {e}");
            format!("The ledger could not be saved to {where_} ({e})")
        });
        *lock(&self.save_problem) = problem;
    }

    fn save_settings(&self, settings: Settings) -> io::Result<()> {
        match &self.settings_file {
            Some(f) => app_settings::write_field(
                f,
                SETTINGS_KEY,
                serde_json::to_value(settings).expect("settings serialize"),
            ),
            None => Ok(()),
        }
    }

    // ---------- Telemetry ----------

    /// The contract inputs changed the ledger (telemetry, the game log, an answer).
    pub fn on_ledger(&self) {
        let mut inner = lock(&self.inner);
        // A contract the game ended as done has left the ship with its boxes.
        let done: Vec<EntryId> = self
            .contracts
            .ledger()
            .entries
            .iter()
            .filter(|e| e.state == sc_cargo::EntryState::Done)
            .map(|e| e.id.clone())
            .collect();
        let mut moved = false;
        for plan in inner.saved.plans.values_mut() {
            for id in &done {
                moved |= !plan.remove_entry(id).is_empty();
            }
        }
        if moved {
            self.after_plan(&mut inner);
        }
        self.after_ledger(&mut inner);
    }

    /// The live readings, after a state change; true when the tabs need a redraw.
    pub fn on_live(&self, live: Live, now_ms: i64) -> bool {
        let mut inner = lock(&self.inner);
        let expired = !self.contracts.ledger().expire(now_ms).is_empty();
        if inner.live == live && !expired {
            return false;
        }
        if inner.places.learn(&live.hierarchy).is_some() {
            inner.local.learned.push(live.hierarchy.clone());
            if let Err(e) = write_json(self.places_file.as_deref(), &inner.local) {
                tracing::error!("[cargo] a learned place could not be saved: {e}");
            }
        }
        inner.here = inner.places.here(&live.hierarchy);
        let seated = live
            .class_name
            .clone()
            .filter(|c| self.grids.family_of(c).is_some());
        let new_seat = seated.is_some() && seated != inner.saved.last_seated;
        if new_seat {
            let family = |c: Option<&str>| c.and_then(|c| self.grids.family_of(c));
            let now = family(seated.as_deref()).expect("filtered above");
            if Some(now.key) != family(inner.saved.last_seated.as_deref()).map(|m| m.key) {
                inner.saved.ship_pick = None;
            }
            if !now.implied.is_empty() {
                let (key, implied) = (now.key.to_owned(), now.implied.clone());
                inner.saved.modules.entry(key).or_default().extend(implied);
            }
            inner.saved.last_seated = seated;
        }
        inner.live = live;
        if new_seat {
            // Boxes recorded before any ship was known move onto this one.
            self.adopt_unplaced(&mut inner);
            self.sync_plan(&mut inner);
        }
        if expired || new_seat {
            self.save(&inner);
        }
        drop(inner);
        self.changed();
        true
    }

    /// The crew view changed: another owner's plan may have arrived.
    pub fn on_crew(&self) {
        // The view is read under `inner`: after_plan updates `received` and the crew's copy
        // under the same lock, so an older view can never put an older plan back.
        let mut inner = lock(&self.inner);
        let view = self.crew_view();
        if let Some(using) = &mut inner.using {
            match view
                .as_ref()
                .and_then(|v| v.ships.iter().find(|s| s.id == using.ship))
            {
                None => inner.using = None,
                Some(ship) if !ship.mine && ship.plan.is_some() && ship.plan != using.received => {
                    using.received.clone_from(&ship.plan);
                    using.plan = ship
                        .plan
                        .clone()
                        .and_then(|p| serde_json::from_value(p).ok());
                }
                Some(_) => {}
            }
        }
        self.keep_letters(&mut inner);
        drop(inner);
        self.changed();
    }

    fn crew_view(&self) -> Option<crate::fleet::crew::CrewView> {
        lock(&self.crew).as_ref().map(|c| c.view())
    }

    // ---------- Plans and sharing ----------

    /// The ship on screen (its list key): the dropdown's pick, else the seat, else the last seat.
    fn ship_class(&self, inner: &Inner) -> Option<String> {
        let wanted = inner
            .saved
            .ship_pick
            .as_deref()
            .or(inner.live.class_name.as_deref())
            .or(inner.saved.last_seated.as_deref())?;
        self.grids.family_of(wanted).map(|m| m.key.to_owned())
    }

    /// The ship on screen as fitted: the module the game's class names, else the one remembered.
    fn current(&self, inner: &Inner) -> Option<Current> {
        let key = self.ship_class(inner)?;
        let mut remembered = inner.saved.modules.get(&key).cloned().unwrap_or_default();
        let from_game = inner
            .live
            .class_name
            .as_deref()
            .and_then(|c| self.grids.family_of(c))
            .filter(|m| m.key == key && !m.implied.is_empty())
            .map(|m| remembered.extend(m.implied))
            .is_some();
        let selection = self.grids.selection(&key, Some(&remembered));
        let setup_key = self.grids.setup_key(&key, &selection);
        let prefs = inner
            .saved
            .grid_prefs
            .get(&setup_key)
            .cloned()
            .unwrap_or_default();
        let setup = self.grids.setup(&key, &selection, prefs.swapped);
        Some(Current {
            key,
            selection,
            module_from_game: from_game,
            setup_key,
            setup,
            prefs,
        })
    }

    /// Brings the shown ship's own plan to its grids as fitted. Boxes on grids it no longer has
    /// go back to the queue, with a note.
    fn sync_plan(&self, inner: &mut Inner) {
        let Some(current) = self.current(inner) else {
            return;
        };
        let Some(plan) = inner.saved.plans.get_mut(&current.key) else {
            return;
        };
        if plan.grids == current.setup.grids {
            return;
        }
        let back = plan.set_grids(current.setup.grids);
        if !back.is_empty() {
            plan.note = Some(back_note(back.len()));
        }
    }

    fn plan_mut<'a>(&self, inner: &'a mut Inner) -> Option<&'a mut CargoPlan> {
        if matches!(inner.using, Some(Using { plan: Some(_), .. })) {
            return inner.using.as_mut().and_then(|u| u.plan.as_mut());
        }
        let Some(class) = self.ship_class(inner) else {
            // No ship known yet: boxes still record, and wait to be placed.
            return Some(
                inner
                    .saved
                    .plans
                    .entry(String::new())
                    .or_insert_with(|| CargoPlan::new("", Vec::new())),
            );
        };
        let grids = self.current(inner)?.setup.grids;
        Some(
            inner
                .saved
                .plans
                .entry(class.clone())
                .or_insert_with(|| CargoPlan::new(class, grids)),
        )
    }

    /// The plan on screen: the shared ship's, else this ship class's, empty until a box is
    /// recorded.
    fn plan<'a>(&self, inner: &'a Inner) -> Option<Cow<'a, CargoPlan>> {
        if let Some(Using {
            plan: Some(plan), ..
        }) = &inner.using
        {
            return Some(Cow::Borrowed(plan));
        }
        let Some(class) = self.ship_class(inner) else {
            return inner.saved.plans.get("").map(Cow::Borrowed);
        };
        match inner.saved.plans.get(&class) {
            Some(plan) => Some(Cow::Borrowed(plan)),
            None => Some(Cow::Owned(CargoPlan::new(
                class.clone(),
                self.current(inner)?.setup.grids,
            ))),
        }
    }

    /// Moves boxes recorded with no ship known onto the ship now known, as waiting to be placed.
    fn adopt_unplaced(&self, inner: &mut Inner) {
        let Some(loose) = inner.saved.plans.remove("") else {
            return;
        };
        if self.ship_class(inner).is_none() {
            inner.saved.plans.insert(String::new(), loose);
            return;
        }
        if let Some(plan) = self.plan_mut(inner) {
            for b in loose.queue {
                plan.queue_box(b.size, b.cargo, b.recorded_by);
            }
        }
    }

    /// Every entry on the ship: this player's, and the crew's on a shared ship.
    fn all_entries(&self, inner: &Inner) -> Vec<ShipEntry> {
        let mine = || {
            self.contracts
                .ledger()
                .entries
                .iter()
                .cloned()
                .map(|e| (e, None))
                .collect::<Vec<ShipEntry>>()
        };
        let Some(using) = &inner.using else {
            return mine();
        };
        let Some(view) = self.crew_view() else {
            return mine();
        };
        let Some(ship) = view.ships.iter().find(|s| s.id == using.ship) else {
            return mine();
        };
        // The ship owner's contracts first, then each member's in the order they joined, then
        // those of anyone who left with cargo still aboard.
        let mut owners: Vec<&str> = std::iter::once(ship.owner.as_str())
            .chain(ship.crew.iter().map(|m| m.member.as_str()))
            .collect();
        owners.extend(
            ship.entries
                .iter()
                .map(|o| o.owner.as_str())
                .filter(|o| !owners.contains(o))
                .collect::<Vec<_>>(),
        );
        if !owners.contains(&view.me.as_str()) {
            owners.push(&view.me);
        }
        let mut out: Vec<ShipEntry> = Vec::new();
        for owner in owners {
            if owner == view.me {
                out.extend(mine());
                continue;
            }
            let Some(owned) = ship.entries.iter().find(|o| o.owner == owner) else {
                continue;
            };
            let Ok(entries) = serde_json::from_value::<Vec<Entry>>(owned.entries.clone()) else {
                continue;
            };
            out.extend(entries.into_iter().map(|e| {
                (
                    e,
                    Some(Remote {
                        owner: owned.owner.clone(),
                        handle: owned.handle.clone(),
                        on_crew: owned.on_crew,
                    }),
                )
            }));
        }
        let mut next = using.letters.len();
        for (e, _) in &mut out {
            e.letter = match using.letters.get(&e.id) {
                Some(l) => l.clone(),
                None => {
                    next += 1;
                    sc_cargo::ledger::letter(u32::try_from(next - 1).unwrap_or(u32::MAX))
                }
            };
        }
        out
    }

    /// Keeps the ship letters given so far, so each stays with its contract.
    fn keep_letters(&self, inner: &mut Inner) {
        if inner.using.is_none() {
            return;
        }
        let given: Vec<(EntryId, String)> = self
            .all_entries(inner)
            .into_iter()
            .map(|(e, _)| (e.id, e.letter))
            .collect();
        if let Some(u) = &mut inner.using {
            for (id, letter) in given {
                u.letters.entry(id).or_insert(letter);
            }
        }
    }

    fn route(&self, inner: &Inner) -> Route {
        let plan = self.plan(inner);
        let plan = plan.as_deref();
        let items: Vec<RouteItem> = self
            .all_entries(inner)
            .iter()
            .filter(|(e, _)| {
                matches!(
                    e.state,
                    sc_cargo::EntryState::Open
                        | sc_cargo::EntryState::LooksComplete
                        | sc_cargo::EntryState::Untracked
                        | sc_cargo::EntryState::Expired
                )
            })
            .flat_map(|(e, _)| {
                e.items
                    .iter()
                    .filter(|i| !i.delivered)
                    .map(move |i| RouteItem {
                        item: e.item_ref(i),
                        letter: e.letter.clone(),
                        scu: i.scu_total.unwrap_or(0),
                        pickup: i.pickup.place.clone(),
                        destination: i.destination.place.clone(),
                        aboard: plan.is_some_and(|p| p.item_aboard(&e.item_ref(i))),
                    })
            })
            .collect();
        // With no ship known the free space is not known either: the route orders the stops only.
        let capacity = plan
            .map(CargoPlan::capacity_scu)
            .filter(|c| *c > 0)
            .unwrap_or(NO_SHIP_CAPACITY);
        plan_route(&inner.places, inner.here.as_deref(), capacity, &items)
    }

    /// After the ledger changed: save, and send this player's entries to the crew.
    fn after_ledger(&self, inner: &mut Inner) {
        self.keep_letters(inner);
        self.save(inner);
        self.board_due.notify_one();
        if let (Some(using), true) = (&inner.using, inner.settings.tab)
            && let Some(crew) = lock(&self.crew).as_ref()
        {
            let entries =
                serde_json::to_value(&self.contracts.ledger().entries).expect("entries serialize");
            if let Err(e) = crew.send_entries(&using.ship, entries) {
                tracing::debug!("[cargo] entries not sent to the crew: {e}");
            }
        }
        self.changed();
    }

    fn after_plan(&self, inner: &mut Inner) {
        self.save(inner);
        let shared = inner
            .using
            .as_ref()
            .map(|u| u.ship.clone())
            .filter(|_| inner.settings.tab);
        if let Some(ship) = shared
            && let Some(plan) = self
                .plan(inner)
                .map(|p| serde_json::to_value(p).expect("plan serializes"))
            && let Some(crew) = lock(&self.crew).clone()
        {
            if let Some(u) = &mut inner.using {
                u.received = Some(plan.clone());
            }
            if let Err(e) = crew.send_plan(&ship, plan) {
                tracing::debug!("[cargo] plan not sent to the crew: {e}");
            }
        }
        self.changed();
    }

    // ---------- The view ----------

    pub fn view(&self) -> Value {
        let inner = lock(&self.inner);
        view::build(self, &inner)
    }

    // ---------- Page messages ----------

    /// One `cargo.*` page message; a companion's page may send every one of them.
    pub fn page_message(&self, kind: &str, msg: &Value, now_ms: i64) -> Result<Value, String> {
        match kind {
            "cargo.get" => return Ok(self.view()),
            "cargo.ships" => return Ok(self.ships()),
            "cargo.places" => return Ok(view::place_list(&lock(&self.inner).places)),
            "cargo.map" => {
                return Ok(serde_json::from_str(SYSTEMS_JSON).expect("systems.json is JSON"));
            }
            "cargo.setting" => return self.set_setting(msg),
            "cargo.match" => {
                let inner = lock(&self.inner);
                let texts = msg
                    .get("texts")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let matched: Vec<Value> = texts
                    .iter()
                    .map(|t| view::matched(&inner.places, t.as_str()))
                    .collect();
                return Ok(json!({ "places": matched }));
            }
            "cargo.bodies" => return Ok(view::bodies(&lock(&self.inner).places)),
            "cargo.commodities" => return Ok(commodities()),
            kind if kind.starts_with("cargo.crew.") => return self.crew_message(kind, msg),
            _ => {}
        }
        let mut inner = lock(&self.inner);
        let result = self.edit(&mut inner, kind, msg, now_ms)?;
        Ok(result)
    }

    fn ships(&self) -> Value {
        let ships: Vec<Value> = self
            .grids
            .list()
            .into_iter()
            .map(|(key, name)| {
                let fitted = self.grids.setup(key, &self.grids.selection(key, None), false);
                json!({ "className": key, "name": name, "scu": fitted.grids.iter().map(|g| g.scu).sum::<u32>(), "modules": !self.grids.slots(key).is_empty() })
            })
            .collect();
        json!({ "ships": ships })
    }

    fn set_setting(&self, msg: &Value) -> Result<Value, String> {
        let mut inner = lock(&self.inner);
        let mut s = inner.settings;
        if let Some(on) = msg.get("tab").and_then(Value::as_bool) {
            s.tab = on;
        }
        if msg.get("firstRunSeen").and_then(Value::as_bool) == Some(true) {
            s.first_run_seen = true;
        }
        self.save_settings(s).map_err(|e| e.to_string())?;
        inner.settings = s;
        drop(inner);
        self.changed();
        Ok(ok())
    }

    fn crew_message(&self, kind: &str, msg: &Value) -> Result<Value, String> {
        let Some(crew) = lock(&self.crew).clone() else {
            return Ok(refused(crate::fleet::crew::NEEDS_P2P));
        };
        let ship = || text(msg, "ship");
        let done = |r: Result<(), String>| r.map_or_else(refused, |()| ok());
        let result = match kind {
            "cargo.crew.open" => match crew.open_ship(text(msg, "name")?) {
                Ok(id) => {
                    let mut inner = lock(&self.inner);
                    inner.using = Some(Using {
                        ship: id.clone(),
                        ..Using::default()
                    });
                    self.after_plan(&mut inner);
                    self.after_ledger(&mut inner);
                    json!({ "problems": [], "ship": id })
                }
                Err(p) => refused(p),
            },
            "cargo.crew.add" => done(crew.add(ship()?, text(msg, "member")?)),
            "cargo.crew.remove" => done(crew.remove(ship()?, text(msg, "member")?)),
            "cargo.crew.dropOwner" => done(crew.remove_entries(ship()?, text(msg, "owner")?)),
            "cargo.crew.leave" => done(crew.leave(ship()?, false)),
            "cargo.crew.close" => done(crew.close_ship(ship()?)),
            "cargo.crew.use" => {
                let wanted = msg.get("ship").and_then(Value::as_str).map(str::to_owned);
                let view = crew.view();
                let mut inner = lock(&self.inner);
                inner.using = match wanted {
                    None => None,
                    Some(id) => {
                        let Some(s) = view.ships.iter().find(|s| s.id == id) else {
                            return Ok(refused("No such shared ship"));
                        };
                        let plan = (!s.mine)
                            .then(|| s.plan.clone().and_then(|p| serde_json::from_value(p).ok()))
                            .flatten();
                        Some(Using {
                            ship: id,
                            plan,
                            received: s.plan.clone(),
                            letters: BTreeMap::new(),
                        })
                    }
                };
                // This player's contracts go to the crew of the ship now in use.
                self.after_ledger(&mut inner);
                ok()
            }
            _ => return Err(format!("unknown message {kind}")),
        };
        self.changed();
        Ok(result)
    }

    fn own_entry(&self, id: &EntryId) -> Result<(), Value> {
        if self.contracts.ledger().get(id).is_some() {
            Ok(())
        } else {
            Err(refused("Only its owner can change that contract"))
        }
    }

    fn edit(
        &self,
        inner: &mut Inner,
        kind: &str,
        msg: &Value,
        now_ms: i64,
    ) -> Result<Value, String> {
        let entry_id = || text(msg, "entry").map(|e| EntryId(e.to_owned()));
        macro_rules! own {
            ($id:expr) => {
                if let Err(v) = self.own_entry(&$id) {
                    return Ok(v);
                }
            };
        }
        match kind {
            "cargo.ship" => {
                let pick = msg
                    .get("className")
                    .and_then(Value::as_str)
                    .and_then(|c| self.grids.family_of(c))
                    .map(|m| m.key.to_owned());
                // Picking the ship the game is in is following the game.
                let seat = inner
                    .live
                    .class_name
                    .as_deref()
                    .or(inner.saved.last_seated.as_deref())
                    .and_then(|c| self.grids.family_of(c))
                    .map(|m| m.key);
                inner.saved.ship_pick = pick.filter(|p| seat != Some(p.as_str()));
                inner.using = inner.using.take().filter(|u| u.plan.is_none());
                self.adopt_unplaced(inner);
                self.sync_plan(inner);
                self.after_plan(inner);
                Ok(ok())
            }
            "cargo.module" => {
                if matches!(inner.using, Some(Using { plan: Some(_), .. })) {
                    return Ok(refused("Only the ship's owner changes its modules"));
                }
                let Some(key) = self.ship_class(inner) else {
                    return Ok(refused("Pick a ship first"));
                };
                let (slot, option) = (text(msg, "slot")?, text(msg, "option")?);
                let usable = self.grids.slots(&key).iter().any(|s| {
                    s.id == slot && s.options.iter().any(|o| o.id == option && !o.planned)
                });
                if !usable {
                    return Ok(refused("That module is not in the game yet"));
                }
                inner
                    .saved
                    .modules
                    .entry(key.clone())
                    .or_default()
                    .insert(slot.to_owned(), option.to_owned());
                let before = inner.saved.plans.get(&key).map_or(0, |p| p.queue.len());
                self.sync_plan(inner);
                let after = inner.saved.plans.get(&key).map_or(0, |p| p.queue.len());
                self.after_plan(inner);
                Ok(json!({ "problems": [], "back": after.saturating_sub(before) }))
            }
            "cargo.grid.auto" | "cargo.grid.unload" | "cargo.grid.swap" => {
                let Some(current) = self.current(inner) else {
                    return Ok(refused("Pick a ship first"));
                };
                let has = |id: &str| current.setup.grids.iter().any(|g| g.id == id);
                let mut prefs = current.prefs.clone();
                match kind {
                    "cargo.grid.auto" => {
                        let grid = text(msg, "grid")?;
                        if !has(grid) {
                            return Ok(refused("No such grid"));
                        }
                        if msg.get("on").and_then(Value::as_bool).unwrap_or(true) {
                            prefs.off.remove(grid);
                        } else {
                            prefs.off.insert(grid.to_owned());
                        }
                    }
                    "cargo.grid.unload" => {
                        prefs.unload = match msg.get("ranks") {
                            None | Some(Value::Null) => None,
                            Some(ranks) => {
                                let ranks: BTreeMap<String, u32> =
                                    serde_json::from_value(ranks.clone())
                                        .map_err(|_| "ranks must map grid ids to numbers")?;
                                if ranks.keys().any(|g| !has(g)) {
                                    return Ok(refused("No such grid"));
                                }
                                Some(ranks)
                            }
                        };
                    }
                    _ => {
                        if current.setup.swap.is_none() {
                            return Ok(refused("This ship has no grids to swap"));
                        }
                        prefs.swapped = !prefs.swapped;
                    }
                }
                if prefs == GridPrefs::default() {
                    inner.saved.grid_prefs.remove(&current.setup_key);
                } else {
                    inner.saved.grid_prefs.insert(current.setup_key, prefs);
                }
                self.sync_plan(inner);
                self.after_plan(inner);
                Ok(ok())
            }
            "cargo.box.add" => {
                let item = item_ref(msg)?;
                let size = size_of(msg)?;
                let Some((letter, material)) = self
                    .all_entries(inner)
                    .iter()
                    .find(|(e, _)| e.id == item.entry)
                    .and_then(|(e, _)| {
                        Some((e.letter.clone(), e.item(item.item)?.commodity.clone()))
                    })
                else {
                    return Ok(refused("No such cargo item"));
                };
                let Some(plan) = self.plan_mut(inner) else {
                    return Ok(refused("Pick a ship first"));
                };
                if plan.max_box().is_some_and(|m| size > m) {
                    return Ok(
                        json!({ "problems": [], "refused": format!("No room for a {} SCU box (largest box on this ship is {} SCU)", size.scu(), plan.max_box().map_or(0.0, BoxSize::scu)) }),
                    );
                }
                let id = plan.queue_box(
                    size,
                    BoxCargo {
                        material,
                        letter,
                        item,
                    },
                    ME,
                );
                self.after_plan(inner);
                Ok(json!({ "problems": [], "box": id }))
            }
            "cargo.box.minus" => {
                let item = item_ref(msg)?;
                let size = size_of(msg)?;
                let Some(plan) = self.plan_mut(inner) else {
                    return Ok(refused("Pick a ship first"));
                };
                let queued = plan
                    .queue
                    .iter()
                    .filter(|b| b.cargo.item == item && b.size == size)
                    .map(|b| b.id)
                    .max();
                let placed = plan
                    .boxes
                    .iter()
                    .filter(|b| b.cargo.item == item && b.size == size)
                    .map(|b| b.id)
                    .max();
                let Some(id) = queued.or(placed) else {
                    return Ok(ok());
                };
                let result = Self::remove_box(plan, id, queued.is_some());
                self.after_plan(inner);
                Ok(result)
            }
            "cargo.box.remove" => {
                let id: BoxId = uint(msg, "box")?;
                let Some(plan) = self.plan_mut(inner) else {
                    return Ok(refused("Pick a ship first"));
                };
                let queued = plan.queue.iter().any(|b| b.id == id);
                let result = Self::remove_box(plan, id, queued);
                self.after_plan(inner);
                Ok(result)
            }
            "cargo.box.place" => {
                let id: BoxId = uint(msg, "box")?;
                let grid = text(msg, "grid")?.to_owned();
                let extent: Extent =
                    serde_json::from_value(msg.get("extent").cloned().unwrap_or_default())
                        .map_err(|_| "extent must be { x, y, z }".to_owned())?;
                let (x, y) = (uint(msg, "x")?, uint(msg, "y")?);
                let Some(plan) = self.plan_mut(inner) else {
                    return Ok(refused("Pick a ship first"));
                };
                match plan.place(id, &grid, extent, x, y, ME) {
                    Ok(cell) => {
                        self.after_plan(inner);
                        Ok(json!({ "problems": [], "cell": cell }))
                    }
                    Err(e) => Ok(json!({ "problems": [], "refused": capitalise(&e.to_string()) })),
                }
            }
            "cargo.autoplace" => {
                let route = self.route(inner);
                let order = route.drop_order();
                let own = inner.using.as_ref().is_none_or(|u| u.plan.is_none());
                let current = self.current(inner).filter(|_| own);
                let options = AutoPlaceOptions {
                    stops: route.drop_stops(),
                    unload: current
                        .as_ref()
                        .and_then(Current::unload)
                        .cloned()
                        .unwrap_or_default(),
                    off: current.map(|c| c.prefs.off).unwrap_or_default(),
                    gaps: true,
                };
                let Some(plan) = self.plan_mut(inner) else {
                    return Ok(refused("Pick a ship first"));
                };
                plan.note = None;
                let report = auto_place_with(plan, &order, &options, ME);
                let stuck: Vec<f64> = report
                    .unplaced
                    .iter()
                    .filter_map(|id| plan.queue.iter().find(|b| b.id == *id))
                    .map(|b| b.size.scu())
                    .collect();
                self.after_plan(inner);
                Ok(
                    json!({ "problems": [], "placed": report.placed.len(), "unplaced": report.unplaced.len(), "stuckSizes": stuck, "gaps": report.gaps, "gapsDropped": report.gaps_dropped, "offScu": report.off_scu }),
                )
            }
            "cargo.place.pick" => {
                let item = item_ref(msg)?;
                own!(item.entry);
                let pickup = text(msg, "field")? == "pickup";
                let Some(place) = inner.places.get(text(msg, "place")?).cloned() else {
                    return Ok(refused("No such place"));
                };
                self.contracts
                    .ledger()
                    .pick_place(&item.entry, item.item, pickup, &place);
                self.after_ledger(inner);
                Ok(ok())
            }
            "cargo.place.body" => {
                let place_text = text(msg, "text")?.trim().to_owned();
                let body = text(msg, "body")?;
                if place_text.is_empty() {
                    return Ok(refused("The place needs its name"));
                }
                let item = msg
                    .get("entry")
                    .is_some()
                    .then(|| item_ref(msg))
                    .transpose()?;
                if let Some(item) = &item {
                    own!(item.entry);
                }
                let Some(id) = inner.places.add_on_body(&place_text, body) else {
                    return Ok(refused("Pick a planet or moon"));
                };
                inner.local.remember_body(&place_text, body);
                if let Err(e) = write_json(self.places_file.as_deref(), &inner.local) {
                    tracing::error!("[cargo] a picked place could not be saved: {e}");
                }
                if let Some(item) = item {
                    let place = inner.places.get(&id).cloned().expect("just added");
                    self.contracts.ledger().pick_place(
                        &item.entry,
                        item.item,
                        text(msg, "field")? == "pickup",
                        &place,
                    );
                    self.after_ledger(inner);
                } else {
                    self.changed();
                }
                Ok(
                    json!({ "problems": [], "place": id, "desc": view::describe(&inner.places, &id) }),
                )
            }
            "cargo.item.add" => {
                let id = entry_id()?;
                own!(id);
                let commodity = text(msg, "commodity")?.trim().to_owned();
                let scu = uint(msg, "scu").ok().filter(|n| *n > 0);
                let (Some(scu), false) = (scu, commodity.is_empty()) else {
                    return Ok(refused("An item needs its commodity and SCU"));
                };
                let pickup = msg
                    .get("pickup")
                    .and_then(Value::as_str)
                    .and_then(|p| inner.places.get(p))
                    .cloned();
                let dest = msg
                    .get("destination")
                    .and_then(Value::as_str)
                    .and_then(|p| inner.places.get(p))
                    .cloned();
                let mut ledger = self.contracts.ledger();
                let Some(item) = ledger.add_item(&id, &commodity, Some(scu)) else {
                    return Ok(refused("No such contract"));
                };
                if let Some(p) = &pickup {
                    ledger.pick_place(&id, item, true, p);
                }
                if let Some(p) = &dest {
                    ledger.pick_place(&id, item, false, p);
                }
                drop(ledger);
                self.after_ledger(inner);
                Ok(json!({ "problems": [], "item": item }))
            }
            "cargo.item.edit" => {
                let item = item_ref(msg)?;
                own!(item.entry);
                let scu = uint(msg, "scu").ok().filter(|n| *n > 0);
                let done = self.contracts.ledger().edit_item(
                    &item.entry,
                    item.item,
                    msg.get("commodity").and_then(Value::as_str),
                    scu,
                );
                if !done {
                    return Ok(refused("Only an item you entered can be changed"));
                }
                self.after_ledger(inner);
                Ok(ok())
            }
            "cargo.item.remove" => {
                let item = item_ref(msg)?;
                own!(item.entry);
                if !self.contracts.ledger().remove_item(&item.entry, item.item) {
                    return Ok(refused("Only an item you entered can be removed"));
                }
                // Its boxes go with it.
                for plan in inner.saved.plans.values_mut() {
                    plan.boxes.retain(|b| b.cargo.item != item);
                    plan.queue.retain(|b| b.cargo.item != item);
                }
                self.after_plan(inner);
                self.after_ledger(inner);
                Ok(ok())
            }
            "cargo.place.confirm" => {
                let item = item_ref(msg)?;
                own!(item.entry);
                self.contracts.ledger().confirm_place(
                    &item.entry,
                    item.item,
                    text(msg, "field")? == "pickup",
                );
                self.after_ledger(inner);
                Ok(ok())
            }
            "cargo.place.same" => {
                let item = item_ref(msg)?;
                own!(item.entry);
                let above = self.contracts.ledger().get(&item.entry).and_then(|e| {
                    let i = e.items.iter().position(|i| i.id == item.item)?;
                    Some(e.items.get(i.checked_sub(1)?)?.id)
                });
                let Some(above) = above else {
                    return Ok(refused("No card above"));
                };
                self.contracts
                    .ledger()
                    .copy_places(&item.entry, item.item, above);
                self.after_ledger(inner);
                Ok(ok())
            }
            "cargo.loaded" => {
                let item = item_ref(msg)?;
                own!(item.entry);
                let mut ledger = self.contracts.ledger();
                let now = ledger
                    .get(&item.entry)
                    .and_then(|e| e.item(item.item))
                    .map(|i| i.loaded);
                let Some(now) = now else {
                    return Ok(refused("No such cargo item"));
                };
                let on = msg.get("on").and_then(Value::as_bool).unwrap_or(!now);
                ledger.set_loaded(&item.entry, item.item, on);
                drop(ledger);
                self.after_ledger(inner);
                Ok(json!({ "problems": [], "loaded": on }))
            }
            "cargo.share" => {
                let id = entry_id()?;
                own!(id);
                Ok(self.share(inner, &id, msg.get("location").and_then(Value::as_bool)))
            }
            "cargo.unshare" => {
                let id = entry_id()?;
                own!(id);
                self.unshare(inner, &id);
                Ok(ok())
            }
            "cargo.done" => {
                let id = entry_id()?;
                own!(id);
                self.contracts.ledger().mark_done(&id);
                if let Some(plan) = self.plan_mut(inner) {
                    plan.remove_entry(&id);
                }
                self.after_plan(inner);
                self.after_ledger(inner);
                Ok(ok())
            }
            "cargo.clear" => {
                let id = entry_id()?;
                own!(id);
                self.contracts.ledger().clear(&id);
                inner.saved.share_dismissed.retain(|d| *d != id);
                for plan in inner.saved.plans.values_mut() {
                    plan.remove_entry(&id);
                }
                self.after_plan(inner);
                self.after_ledger(inner);
                Ok(ok())
            }
            "cargo.route" => {
                inner.saved.routed = true;
                self.save(inner);
                self.changed();
                Ok(ok())
            }
            "cargo.event" => {
                inner.saved.event_mode = msg.get("on").and_then(Value::as_bool).unwrap_or(false);
                self.save(inner);
                self.changed();
                Ok(ok())
            }
            "cargo.share.dismiss" => {
                let id = entry_id()?;
                if !inner.saved.share_dismissed.contains(&id) {
                    inner.saved.share_dismissed.push(id);
                }
                self.save(inner);
                self.changed();
                Ok(ok())
            }
            "cargo.add" => self.add(inner, msg, now_ms),
            _ => Err(format!("unknown message {kind}")),
        }
    }

    // ---------- Share to CIC ----------

    fn board(&self) -> Option<Arc<FleetBoard>> {
        lock(&self.board).clone()
    }

    /// The ship and module the entry is planned on: the plan holding its boxes, else the ship
    /// on screen.
    fn ship_of(&self, inner: &Inner, entry: &EntryId) -> Option<fleet_proto::contracts::ShipRef> {
        use fleet_proto::contracts::{MAX_NAME, ShipRef, clean};
        let key = inner
            .saved
            .plans
            .iter()
            .find(|(k, p)| {
                !k.is_empty()
                    && (p.boxes.iter().any(|b| b.cargo.item.entry == *entry)
                        || p.queue.iter().any(|b| b.cargo.item.entry == *entry))
            })
            .map(|(k, _)| k.clone())
            .or_else(|| self.ship_class(inner))
            .filter(|k| !k.is_empty())?;
        let slots = self.grids.slots(&key);
        let module = (!slots.is_empty())
            .then(|| {
                let selection = self.grids.selection(&key, inner.saved.modules.get(&key));
                let labels: Vec<&str> = slots
                    .iter()
                    .filter_map(|slot| {
                        let picked = selection.get(&slot.id)?;
                        slot.options
                            .iter()
                            .find(|o| &o.id == picked)
                            .map(|o| o.label.as_str())
                    })
                    .collect();
                clean(&labels.join(", "), MAX_NAME)
            })
            .filter(|m| !m.is_empty());
        Some(ShipRef {
            class: clean(self.grids.name_of(&key).unwrap_or(&key), MAX_NAME),
            module,
            name: None,
        })
    }

    /// The entry as the board would show it now.
    fn build_share(
        &self,
        inner: &Inner,
        entry: &Entry,
        share: &str,
    ) -> fleet_proto::contracts::ContractShare {
        share::build(
            entry,
            share,
            self.ship_of(inner, &entry.id),
            &inner.places,
            &inner.whereabouts,
            share::location(
                inner.saved.board.location,
                &inner.whereabouts,
                &inner.arrival,
            ),
        )
    }

    /// Share to CIC, or Update CIC on a shared entry: the whole contract, same id while shared,
    /// a new one after a removal or a stop. `location` is the tick as the press left it.
    fn share(&self, inner: &mut Inner, id: &EntryId, location: Option<bool>) -> Value {
        let Some(board) = self.board() else {
            return refused(crate::fleet::board::NEEDS_CIC);
        };
        if board.ready().is_none() {
            return refused(
                board
                    .availability()
                    .reason()
                    .unwrap_or(crate::fleet::board::NEEDS_CIC),
            );
        }
        if let Err(p) = share::may_share(&inner.saved.board, id) {
            return refused(p);
        }
        let Some(entry) = self.contracts.ledger().get(id).cloned() else {
            return refused("No such contract");
        };
        if let Some(tick) = location {
            inner.saved.board.location = tick;
        }
        inner.saved.board.consent_seen = true;
        let existing = inner
            .saved
            .board
            .shares
            .get(id)
            .filter(|s| !s.removed)
            .and_then(|s| s.sent.as_ref())
            .map(|s| s.share.clone());
        let share_id = match existing {
            Some(s) => s,
            None => match fleet_proto::contracts::new_share_id() {
                Ok(s) => s,
                Err(e) => return refused(format!("No share id: {e}")),
            },
        };
        let built = self.build_share(inner, &entry, &share_id);
        if let Err(p) = built.check() {
            return refused(format!("This contract cannot be shared: {p}"));
        }
        if !board.send(fleet_proto::Message::ContractShare(built.clone())) {
            return refused("Not connected to the fleet");
        }
        let progress = share::progress(
            &built,
            Some(&entry),
            &inner.whereabouts,
            built.location.clone(),
        );
        inner.link.progress.insert(share_id.clone(), progress);
        // cargo.json keeps no place from the location; a resend takes it fresh.
        let stored = fleet_proto::contracts::ContractShare {
            location: None,
            ..built
        };
        inner.saved.board.shares.insert(
            id.clone(),
            share::ShareState {
                sent: Some(stored),
                removed: false,
                refused: None,
            },
        );
        self.save(inner);
        // The tick may have changed for the other shares too.
        self.board_due.notify_one();
        self.changed();
        json!({ "problems": [], "share": share_id })
    }

    fn unshare(&self, inner: &mut Inner, id: &EntryId) {
        let Some(state) = inner.saved.board.shares.remove(id) else {
            return;
        };
        if let (Some(sent), Some(board)) = (state.sent.filter(|_| !state.removed), self.board()) {
            board.send(fleet_proto::Message::ContractUnshare {
                share: sent.share.clone(),
            });
            board.share_gone(&sent.share);
            inner.link.progress.remove(&sent.share);
        }
        self.save(inner);
        self.changed();
    }

    /// The live readings for the board: only a change of place, destination or travel counts,
    /// never the countdown.
    pub fn on_whereabouts(&self, w: share::Whereabouts, eta_s: Option<f64>, now_ms: i64) {
        let mut inner = lock(&self.inner);
        let moved = inner.arrival.follow(&w, eta_s, now_ms);
        if inner.whereabouts == w && !moved {
            return;
        }
        inner.whereabouts = w;
        drop(inner);
        self.board_due.notify_one();
    }

    /// Sends the board what changed: removals taken in, entries cleared unshared, then every
    /// row again on a new connection, else the marks that changed.
    pub fn sync_board(&self) {
        let Some(board) = self.board() else { return };
        let mut inner = lock(&self.inner);
        let mut saved = false;
        for share in board.take_removed() {
            if inner.saved.board.removed(&share) {
                inner.link.progress.remove(&share);
                saved = true;
            }
        }
        for (share, reason) in board.take_refused() {
            if inner.saved.board.refused(&share, reason) {
                // An update sent before the refusal was read would be taken as a new share, and
                // could go up unseen if a place opened meanwhile; the relay drops an unshare of an
                // id it does not hold.
                board.send(fleet_proto::Message::ContractUnshare {
                    share: share.clone(),
                });
                inner.link.progress.remove(&share);
                saved = true;
            }
        }
        let entries = self.contracts.ledger().entries.clone();
        let cleared: Vec<(EntryId, String)> = inner
            .saved
            .board
            .shared()
            .filter(|(id, _)| !entries.iter().any(|e| e.id == **id))
            .map(|(id, s)| (id.clone(), s.share.clone()))
            .collect();
        for (id, share) in cleared {
            board.send(fleet_proto::Message::ContractUnshare {
                share: share.clone(),
            });
            board.share_gone(&share);
            inner.saved.board.shares.remove(&id);
            inner.link.progress.remove(&share);
            saved = true;
        }
        let Inner {
            saved: s,
            link,
            whereabouts,
            arrival,
            ..
        } = &mut *inner;
        for m in share::sync(
            &s.board,
            link,
            board.ready(),
            &entries,
            whereabouts,
            arrival,
        ) {
            board.send(m);
        }
        if saved {
            self.save(&inner);
            drop(inner);
            self.changed();
        }
    }

    fn remove_box(plan: &mut CargoPlan, id: BoxId, queued: bool) -> Value {
        match plan.remove(id) {
            Ok(()) => json!({ "problems": [], "removed": id, "queued": queued }),
            Err(RemoveError::BoxesOnTop(on_top)) => {
                json!({ "problems": [], "refused": "Unload the boxes on top first", "onTop": on_top })
            }
            Err(RemoveError::NoSuchBox(_)) => ok(),
        }
    }

    /// `cargo.add`: a contract from the confirm step or typed in by hand. Each item needs a
    /// commodity, SCU, pickup and drop-off.
    fn add(&self, inner: &mut Inner, msg: &Value, now_ms: i64) -> Result<Value, String> {
        let title = msg
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or("Untitled contract")
            .to_owned();
        let items: Vec<&Value> = msg
            .get("items")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect())
            .unwrap_or_default();
        let wanted: Vec<(
            String,
            u32,
            sc_cargo::places::Place,
            sc_cargo::places::Place,
        )> = items
            .iter()
            .filter_map(|it| {
                let commodity = it
                    .get("commodity")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|c| !c.is_empty())?;
                let scu = it
                    .get("scu")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0)?;
                let pickup = inner
                    .places
                    .get(it.get("pickup").and_then(Value::as_str)?)?
                    .clone();
                let dest = inner
                    .places
                    .get(it.get("destination").and_then(Value::as_str)?)?
                    .clone();
                Some((commodity.to_owned(), scu, pickup, dest))
            })
            .collect();
        if wanted.is_empty() || wanted.len() != items.len() {
            return Ok(refused(
                "Not added: each item needs a commodity, SCU, pickup and drop-off",
            ));
        }
        let mut ledger = self.contracts.ledger();
        // A contract the ledger already has (the tracked one, say) takes the page's items, never
        // a second entry with a second set of boxes.
        let amounts: Vec<(String, u32)> =
            wanted.iter().map(|(c, n, _, _)| (c.clone(), *n)).collect();
        let joined = match ledger.join_share(&title, &amounts) {
            ShareJoin::Joined { entry } => Some(entry),
            ShareJoin::Ask { candidates } if candidates.len() == 1 => candidates.into_iter().next(),
            _ => None,
        };
        let merged = joined.is_some();
        let from_page = msg.get("source").and_then(Value::as_str) == Some("page");
        let id =
            joined.unwrap_or_else(|| ledger.add_manual(&inner.saved.id_prefix, ME, &title, now_ms));
        let largest = msg
            .get("largest")
            .and_then(Value::as_f64)
            .and_then(|s| BoxSize::ALL.into_iter().find(|b| b.scu() == s));
        let total = msg
            .get("total")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());
        let giver = msg
            .get("giver")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|g| !g.is_empty())
            .map(str::to_owned);
        if let Some(e) = ledger.entries.iter_mut().find(|e| e.id == id) {
            e.largest_box = largest.or(e.largest_box);
            e.giver = giver.or(e.giver.take());
            e.objectives_total = e.objectives_total.or(total);
        }
        for (commodity, scu, pickup, dest) in &wanted {
            let existing = ledger.get(&id).and_then(|e| {
                let same = |f: &sc_cargo::ledger::PlaceField, p: &sc_cargo::places::Place| {
                    f.place.is_none() || f.place.as_deref() == Some(p.id.as_str())
                };
                e.items
                    .iter()
                    .find(|i| {
                        i.commodity.eq_ignore_ascii_case(commodity)
                            && same(&i.pickup, pickup)
                            && same(&i.destination, dest)
                    })
                    .map(|i| i.id)
            });
            let item = match existing {
                Some(item) => {
                    if let Some(i) = ledger
                        .entries
                        .iter_mut()
                        .find(|e| e.id == id)
                        .and_then(|e| e.items.iter_mut().find(|i| i.id == item))
                    {
                        i.scu_total = Some(*scu);
                    }
                    Some(item)
                }
                None => ledger.add_item(&id, commodity, Some(*scu)),
            };
            if let Some(item) = item {
                ledger.pick_place(&id, item, true, pickup);
                ledger.pick_place(&id, item, false, dest);
                if from_page
                    && let Some(i) = ledger
                        .entries
                        .iter_mut()
                        .find(|e| e.id == id)
                        .and_then(|e| e.items.iter_mut().find(|i| i.id == item))
                {
                    i.pickup.source = Some(sc_cargo::ledger::PlaceSource::Page);
                    i.destination.source = Some(sc_cargo::ledger::PlaceSource::Page);
                }
            }
        }
        drop(ledger);
        self.after_ledger(inner);
        Ok(json!({ "problems": [], "entry": id, "merged": merged }))
    }
}

fn back_note(n: usize) -> String {
    if n == 1 {
        "1 box was on a grid this ship no longer has: it is back in the queue".to_owned()
    } else {
        format!("{n} boxes were on grids this ship no longer has: they are back in the queue")
    }
}

/// A `cargo.json` from before one entry per ship: a pick or plan keyed by an edition or module
/// class moves to its ship, with the module that class names. Where a ship already has a plan
/// the one on screen before wins, and the other plans' boxes join its queue, so none is lost.
fn migrate(grids: &GridFile, saved: &mut Saved) {
    let shown = saved
        .ship_pick
        .clone()
        .or_else(|| saved.last_seated.clone());
    if let Some(pick) = saved.ship_pick.take()
        && let Some(m) = grids.family_of(&pick)
    {
        let modules = saved.modules.entry(m.key.to_owned()).or_default();
        for (slot, option) in m.implied {
            modules.entry(slot).or_insert(option);
        }
        saved.ship_pick = Some(m.key.to_owned());
    }
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for class in saved.plans.keys().filter(|k| !k.is_empty()) {
        if let Some(m) = grids.family_of(class) {
            groups
                .entry(m.key.to_owned())
                .or_default()
                .push(class.clone());
        }
    }
    for (key, classes) in groups {
        if classes == [key.clone()] {
            continue;
        }
        let winner = shown
            .clone()
            .filter(|s| classes.contains(s))
            .or_else(|| classes.contains(&key).then(|| key.clone()))
            .or_else(|| {
                classes
                    .iter()
                    .max_by_key(|c| {
                        let p = &saved.plans[*c];
                        (p.boxes.len() + p.queue.len(), Reverse(*c))
                    })
                    .cloned()
            })
            .expect("a group has a class");
        let mut plan = saved.plans.remove(&winner).expect("grouped from the plans");
        if let Some(m) = grids.family_of(&winner) {
            let modules = saved.modules.entry(key.clone()).or_default();
            for (slot, option) in m.implied {
                modules.entry(slot).or_insert(option);
            }
        }
        let mut joined = 0;
        for other in classes.iter().filter(|c| **c != winner) {
            let old = saved.plans.remove(other).expect("grouped from the plans");
            for b in old.boxes {
                plan.queue_box(b.size, b.cargo, b.placed_by);
                joined += 1;
            }
            for b in old.queue {
                plan.queue_box(b.size, b.cargo, b.recorded_by);
                joined += 1;
            }
        }
        plan.ship_class.clone_from(&key);
        plan.note = match joined {
            0 => None,
            1 => Some("1 box from this ship's other plan is in the queue: remove it if it was recorded twice".to_owned()),
            n => Some(format!("{n} boxes from this ship's other plans are in the queue: remove any recorded twice")),
        };
        saved.plans.insert(key, plan);
    }
    // Every ship's plan takes its grids as fitted now, so a data fix reaches it.
    for (key, plan) in &mut saved.plans {
        if key.is_empty() || grids.family_of(key).is_none_or(|m| m.key != key) {
            continue;
        }
        let selection = grids.selection(key, saved.modules.get(key));
        let swapped = saved
            .grid_prefs
            .get(&grids.setup_key(key, &selection))
            .is_some_and(|p| p.swapped);
        let fitted = grids.setup(key, &selection, swapped).grids;
        if plan.grids != fitted {
            let back = plan.set_grids(fitted);
            if !back.is_empty() {
                plan.note = Some(back_note(back.len()));
            }
        }
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// Follows the game while the Cargo tab is on, so the ledger sees every tracked-contract frame
/// even with no page open, and keeps the live readings and the crew's plan current. Every change
/// of the ledger (telemetry, the game log, a page) is saved at once, from its own task.
///
/// The subscriptions are taken when this is called, before the task first runs, so a change made
/// between the service starting and the task's first poll is never missed.
pub fn watch(
    core: Arc<ControlCore>,
    store: Arc<CargoStore>,
    crew: Arc<FleetCrew>,
    closing: watch::Receiver<bool>,
) -> impl std::future::Future<Output = ()> + Send + 'static {
    let ledger = store.contracts.subscribe();
    let crew_changes = crew.subscribe();
    let board_changes = store.board().map(|b| b.subscribe());
    let settings = store.subscribe();
    let changed = Arc::new(tokio::sync::Notify::new());
    let on_change = Arc::clone(&changed);
    let changes = core.on_change(move || on_change.notify_one());
    async move {
        let saver = {
            let store = Arc::clone(&store);
            let mut ledger = ledger;
            let mut closing = closing.clone();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = closing.changed() => return,
                        r = ledger.changed() => {
                            if r.is_err() { return; }
                            store.on_ledger();
                        }
                    }
                }
            })
        };
        let _saver = AbortOnDrop(saver);
        // A run of changes within this is one send to the board: taps coalesce.
        let sender = {
            let store = Arc::clone(&store);
            let mut closing = closing.clone();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = closing.changed() => return,
                        () = store.board_due.notified() => {
                            tokio::time::sleep(BOARD_GAP).await;
                            store.sync_board();
                        }
                    }
                }
            })
        };
        let _sender = AbortOnDrop(sender);
        let mut board_changes = board_changes;
        let _changes = changes;
        let (mut crew_changes, mut settings, mut closing) = (crew_changes, settings, closing);
        let mut follow = store.enabled().then(|| core.follow());
        loop {
            tokio::select! {
                _ = closing.changed() => return,
                () = changed.notified() => {
                    let (live, (whereabouts, eta)) = {
                        let state = lock(core.state());
                        (telemetry::read(&state), share::whereabouts(&state))
                    };
                    let now = crate::portal::session::now_ms();
                    store.on_whereabouts(whereabouts, eta, now);
                    store.on_live(live, now);
                }
                r = next_change(&mut board_changes) => {
                    if r.is_err() { return; }
                    store.board_due.notify_one();
                    store.changed();
                }
                r = crew_changes.changed() => {
                    if r.is_err() { return; }
                    store.on_crew();
                }
                r = settings.changed() => {
                    if r.is_err() { return; }
                    match (store.enabled(), follow.is_some()) {
                        (true, false) => follow = Some(core.follow()),
                        (false, true) => follow = None,
                        _ => {}
                    }
                }
            }
        }
    }
}

/// Taps closer together than this go to the board as one send.
const BOARD_GAP: std::time::Duration = std::time::Duration::from_millis(300);

async fn next_change(rx: &mut Option<watch::Receiver<u64>>) -> Result<(), watch::error::RecvError> {
    match rx {
        Some(rx) => rx.changed().await,
        None => std::future::pending().await,
    }
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
