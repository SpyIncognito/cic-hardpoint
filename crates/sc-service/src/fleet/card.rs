//! The fleet card builder: what this player shares, built from their own game state. The card's
//! shape, its fields and the consent rules are in `fleet-proto`, shared with the relay.
//!
//! What goes on a card is capped twice: by what the sender consents to send ([`SendConsent`],
//! field by field) and by what viewers asked for (the subscription). The aUEC balance, keybinds
//! and sequences are never read here.
//!
//! Beside the fixed fields, a card carries extras (plan 3d): any catalog value, shipped or the
//! player's own, whose `"shareable"` key is true is offered in What I send by its id, and sent
//! as its value once ticked and asked for. A viewer asks for, and takes, only the extras its own
//! catalog defines, and draws them through its own definition. Values that already feed a fixed
//! field are shared through it.

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use serde_json::Value;

pub use fleet_proto::card::{
    CARD_SCHEMA, Card, Consent, Extra, ExtraValue, Extras, FIELDS, FieldDef, FieldValue, Fields,
    Life, MAX_EXTRA_TEXT, MAX_EXTRAS, Sharing, card_fields, detail_fields, field_def, is_extra_id,
};
pub use fleet_proto::consent::{SendConsent, Subscription};
use fleet_proto::consent::{sendable, sendable_extra};
use fleet_proto::strip_text;

use sc_core::catalog::{self, Catalog};
use sc_core::state::values::DASH;
use sc_core::state::{Freshness, StateModel, ValueDef, sent_value, view_of_sent};
use sc_core::{ControlCore, ListenerGuard, js};

use crate::portal::status::{Reading, Tone, shield_faces, tone_of_text};

/// How long a member shows RESPAWNED before going back to UP.
pub const RESPAWNED_MS: i64 = 30_000;
/// The game sends no revive event; a downed member whose health is back at or above this is taken
/// as revived. Not checked in game.
pub const REVIVED_AT: f64 = 0.5;

pub const EVENT_SPAWN: &str = "GAME_EVENT_TYPE_ACTOR_SPAWN";
pub const EVENT_DEAD: &str = "GAME_EVENT_TYPE_ACTOR_DEAD";
pub const EVENT_RESPAWN: &str = "GAME_EVENT_TYPE_ACTOR_RESPAWN";
pub const EVENT_DOWNED: &str = "GAME_EVENT_TYPE_ACTOR_DOWNED";

/// Follows the game's spawn, downed, dead and respawn events, frame by frame (the state model
/// keeps only the last events section, so events are read as frames arrive), and the health gauge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifeTracker {
    life: Life,
    since_ms: i64,
}

impl Default for LifeTracker {
    fn default() -> Self {
        Self {
            life: Life::Up,
            since_ms: 0,
        }
    }
}

impl LifeTracker {
    fn set(&mut self, life: Life, now_ms: i64) {
        if self.life != life {
            self.life = life;
            self.since_ms = now_ms;
        }
    }

    /// The events in one frame, in order.
    pub fn observe_frame(&mut self, frame: &Value, now_ms: i64) {
        let Some(events) = frame
            .get("events")
            .and_then(|e| e.get("events"))
            .and_then(Value::as_array)
        else {
            return;
        };
        for event in events {
            match event.get("type").and_then(Value::as_str) {
                Some(EVENT_SPAWN) => self.set(Life::Up, now_ms),
                Some(EVENT_RESPAWN) => self.set(Life::Respawned, now_ms),
                Some(EVENT_DEAD) => self.set(Life::Dead, now_ms),
                Some(EVENT_DOWNED) if self.life != Life::Dead => self.set(Life::Downed, now_ms),
                _ => {}
            }
        }
    }

    /// The health gauge as a 0..1 fraction, when fresh. Health at zero is downed; a downed member
    /// back at [`REVIVED_AT`] is up. Only a respawn ends DEAD.
    pub fn observe_health(&mut self, health: Option<f64>, now_ms: i64) {
        let Some(health) = health.filter(|h| h.is_finite()) else {
            return;
        };
        match self.life {
            Life::Up | Life::Respawned if health <= 0.0 => self.set(Life::Downed, now_ms),
            Life::Downed if health >= REVIVED_AT => self.set(Life::Up, now_ms),
            _ => {}
        }
    }

    pub fn life(&self, now_ms: i64) -> Life {
        match self.life {
            Life::Respawned if now_ms - self.since_ms >= RESPAWNED_MS => Life::Up,
            life => life,
        }
    }
}

/// The player's life as a dashboard value, from [`PlayerLife`]; a crewmate's from their card.
pub const LIFE_VALUE: &str = "actor.life";

/// A life as the dashboard words it, with its tone.
pub fn life_reading(life: Life) -> (&'static str, Tone) {
    match life {
        Life::Up => ("UP", Tone::Ok),
        Life::Downed => ("DOWNED", Tone::Warn),
        Life::Dead => ("DEAD", Tone::Bad),
        Life::Respawned => ("RESPAWNED", Tone::Info),
    }
}

/// This player's life, followed from the moment the service starts, with fleet sharing on or off:
/// the fleet card and the dashboard read this one tracker. It reads only the event types and the
/// health gauge from the telemetry frames.
pub struct PlayerLife {
    tracker: Arc<Mutex<LifeTracker>>,
    _frames: ListenerGuard,
}

impl PlayerLife {
    pub fn new(core: &ControlCore) -> Self {
        let tracker = Arc::new(Mutex::new(LifeTracker::default()));
        let frames = {
            let tracker = Arc::clone(&tracker);
            core.on_frame(move |frame| {
                let mut tracker = tracker.lock().unwrap_or_else(PoisonError::into_inner);
                tracker.observe_frame(frame, now_ms());
            })
        };
        Self {
            tracker,
            _frames: frames,
        }
    }

    /// The tracker as of now, with the state's health gauge taken in.
    pub fn read(&self, state: &StateModel) -> LifeTracker {
        let mut tracker = self.tracker.lock().unwrap_or_else(PoisonError::into_inner);
        tracker.observe_health(health_fraction(state), now_ms());
        tracker.clone()
    }
}

impl std::fmt::Debug for PlayerLife {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerLife").finish_non_exhaustive()
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn dash() -> FieldValue {
    FieldValue::text(DASH, Tone::Unknown)
}

/// Who a card is from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sender {
    pub member: String,
    pub handle: String,
    pub consent: SendConsent,
}

/// A percent value's fraction: the core's own, else the raw number when it is already 0..1
/// (hull health arrives as a 0..1 number).
fn fraction_of(cat: &Catalog, state: &StateModel, id: &str) -> FieldValue {
    let Some(view) = shareable(cat, state, id) else {
        return dash();
    };
    if view.freshness != Freshness::Fresh || view.text == DASH {
        return dash();
    }
    let fraction = view.fraction.or_else(|| {
        let def = cat.read_def(id)?;
        let n = js::to_number(state.read(&def.path, def.fallback.as_ref()).value?);
        (0.0..=1.0).contains(&n).then_some(n)
    });
    match fraction {
        Some(f) => FieldValue {
            text: format!("{}%", js::number_to_string((f * 100.0).round())),
            tone: tone_of_text("x", Some(f), None),
            fraction: Some(f),
            items: None,
        },
        None => FieldValue::text(view.text, Tone::Info),
    }
}

/// A value the catalog offers for sharing (decision K), as the app reads it.
fn shareable<'a>(
    cat: &'a Catalog,
    state: &StateModel,
    id: &str,
) -> Option<sc_core::state::ValueView<'a>> {
    cat.is_shareable(id)
        .then(|| cat.read_value(state, id))
        .flatten()
}

/// A field built from several catalog entries is shared only when every one is shareable.
fn every_shareable<S: AsRef<str>>(cat: &Catalog, ids: impl IntoIterator<Item = S>) -> bool {
    ids.into_iter().all(|id| cat.is_shareable(id.as_ref()))
}

fn text_of(cat: &Catalog, state: &StateModel, id: &str) -> FieldValue {
    match shareable(cat, state, id) {
        Some(view) if view.freshness == Freshness::Fresh && view.text != DASH => {
            let tone = tone_of_text(&view.text, view.fraction, view.on);
            FieldValue::text(view.text, tone)
        }
        _ => dash(),
    }
}

const CAUTIONS: [&str; 10] = [
    "pwr", "wpn", "thr", "shld", "cool", "qdrv", "radr", "prox", "hit", "misl",
];

/// The lit cautions by their short names, NONE when all are clear.
fn cautions(cat: &Catalog, state: &StateModel) -> FieldValue {
    if !state.in_vehicle() || !every_shareable(cat, CAUTIONS.map(|k| format!("caution.{k}"))) {
        return dash();
    }
    let mut lit = Vec::new();
    let mut warning = false;
    for k in CAUTIONS {
        let text = shareable(cat, state, &format!("caution.{k}")).map(|v| v.text);
        match text.as_deref() {
            Some("WARNING") => {
                warning = true;
                lit.push(k.to_uppercase());
            }
            Some("CAUTION") => lit.push(k.to_uppercase()),
            _ => {}
        }
    }
    if lit.is_empty() {
        FieldValue::text("NONE", Tone::Ok)
    } else {
        FieldValue::text(lit.join(" "), if warning { Tone::Bad } else { Tone::Warn })
    }
}

fn weapons_ready(cat: &Catalog, state: &StateModel) -> FieldValue {
    if !cat.list_by_id("weapons").is_some_and(|l| l.shareable) {
        return dash();
    }
    let section = state.read("weapons", None);
    let Some(weapons) = section
        .value
        .filter(|v| section.freshness == Freshness::Fresh && js::truthy(v))
        .and_then(|w| w.get("weapons"))
        .and_then(Value::as_array)
    else {
        return dash();
    };
    let ready = weapons
        .iter()
        .filter(|w| w.get("ready_to_fire").is_some_and(js::truthy))
        .count();
    let tone = match (ready, weapons.len()) {
        (_, 0) | (0, _) => Tone::Off,
        (r, n) if r == n => Tone::Ok,
        _ => Tone::Warn,
    };
    FieldValue::text(format!("{ready}/{}", weapons.len()), tone)
}

fn aboard(state: &StateModel) -> FieldValue {
    if state.in_vehicle() {
        FieldValue::text("IN SHIP", Tone::Ok)
    } else {
        FieldValue::text("NOT IN SHIP", Tone::Off)
    }
}

fn activity(cat: &Catalog, state: &StateModel) -> FieldValue {
    if !every_shareable(cat, ["actor.locomotion", "actor.crew_role"]) {
        return dash();
    }
    let read = |path| {
        let r = state.read(path, None);
        r.value
            .filter(|_| r.freshness == Freshness::Fresh)
            .and_then(Value::as_str)
    };
    let role = match read("actor.state.crew_role") {
        Some("ACTOR_CREW_ROLE_PILOT") => ", PILOT",
        Some("ACTOR_CREW_ROLE_GUNNER") => ", GUNNER",
        Some("ACTOR_CREW_ROLE_CREW") => ", CREW",
        _ => "",
    };
    match read("actor.state.locomotion") {
        Some("ACTOR_LOCOMOTION_STATE_SEATED") => {
            FieldValue::text(format!("SEATED{role}"), Tone::Info)
        }
        Some("ACTOR_LOCOMOTION_STATE_ON_FOOT") => FieldValue::text("ON FOOT", Tone::Info),
        Some("ACTOR_LOCOMOTION_STATE_EVA") => FieldValue::text("EVA", Tone::Info),
        _ => dash(),
    }
}

fn list(items: Vec<Reading>) -> FieldValue {
    if items.is_empty() {
        return dash();
    }
    FieldValue {
        text: String::new(),
        tone: Tone::Info,
        fraction: None,
        items: Some(items),
    }
}

const POWER: [&str; 9] = [
    "powerplants",
    "engines",
    "weapons",
    "shield_generators",
    "coolers",
    "life_support",
    "gravity_generators",
    "sensors",
    "shield_emitters",
];

fn power(cat: &Catalog, state: &StateModel) -> FieldValue {
    if !every_shareable(cat, POWER.map(|k| format!("power.{k}"))) {
        return dash();
    }
    let items = POWER
        .iter()
        .filter_map(|k| shareable(cat, state, &format!("power.{k}")))
        .filter(|v| v.freshness == Freshness::Fresh && v.text != DASH)
        .map(|v| Reading {
            label: v.label.to_owned(),
            tone: tone_of_text(&v.text, v.fraction, v.on),
            text: v.text,
            fraction: None,
        })
        .collect();
    list(items)
}

/// The deepest place the game names, with the whole path (system first) as items: the place id
/// as the label and the shown name as the text, so a viewer can put the member on its map.
fn location(cat: &Catalog, state: &StateModel) -> FieldValue {
    if !every_shareable(cat, ["location.place", "location.path"]) {
        return dash();
    }
    let r = state.read("actor.state.location.hierarchy", None);
    let Some(levels) = r
        .value
        .filter(|_| r.freshness == Freshness::Fresh)
        .and_then(Value::as_array)
    else {
        return dash();
    };
    let items: Vec<Reading> = levels
        .iter()
        .filter_map(|level| {
            let name = level.get("display_name").and_then(Value::as_str)?;
            let id = level.get("id").and_then(Value::as_str).unwrap_or(name);
            Some(Reading {
                label: id.to_owned(),
                text: name.to_owned(),
                tone: Tone::Info,
                fraction: None,
            })
        })
        .collect();
    let Some(deepest) = items.last() else {
        return dash();
    };
    FieldValue {
        text: deepest.text.clone(),
        tone: Tone::Info,
        fraction: None,
        items: Some(items),
    }
}

fn value_of(cat: &Catalog, state: &StateModel, id: &str) -> FieldValue {
    match id {
        "ship.name" => text_of(cat, state, "ship.name"),
        "ship.class" => text_of(cat, state, "ship.class_name"),
        "ship.mode" => text_of(cat, state, "ship.master_mode"),
        "ship.shields" => fraction_of(cat, state, "ship.shields"),
        "ship.hull" => fraction_of(cat, state, "ship.hull"),
        "ship.fuel" => fraction_of(cat, state, "ship.hydrogen_fuel"),
        "ship.quantum" => fraction_of(cat, state, "ship.quantum_fuel"),
        "ship.cautions" => cautions(cat, state),
        "ship.weapons" => weapons_ready(cat, state),
        "ship.aboard" => aboard(state),
        "ship.crew_role" => text_of(cat, state, "actor.crew_role"),
        "ship.seat" => text_of(cat, state, "actor.seat"),
        "char.health" => fraction_of(cat, state, "actor.health"),
        "char.oxygen" => fraction_of(cat, state, "actor.oxygen"),
        "char.activity" => activity(cat, state),
        "detail.shield_faces" => list(shield_faces(state)),
        "detail.power" => power(cat, state),
        "detail.speed" => text_of(cat, state, "ship.speed"),
        "detail.altitude" => text_of(cat, state, "ship.altitude"),
        "location.place" => location(cat, state),
        _ => dash(),
    }
}

/// The catalog values the fixed fields are built from: shared through those fields, so never
/// offered again as extras.
pub const FIELD_SOURCES: &[&str] = &[
    "ship.name",
    "ship.class_name",
    "ship.master_mode",
    "ship.shields",
    "ship.hull",
    "ship.hydrogen_fuel",
    "ship.quantum_fuel",
    "caution.pwr",
    "caution.wpn",
    "caution.thr",
    "caution.shld",
    "caution.cool",
    "caution.qdrv",
    "caution.radr",
    "caution.prox",
    "caution.hit",
    "caution.misl",
    "actor.crew_role",
    "actor.seat",
    "actor.health",
    "actor.oxygen",
    "actor.locomotion",
    "power.powerplants",
    "power.engines",
    "power.weapons",
    "power.shield_generators",
    "power.coolers",
    "power.life_support",
    "power.gravity_generators",
    "power.sensors",
    "power.shield_emitters",
    "ship.speed",
    "ship.altitude",
    "location.place",
    "location.path",
];

/// A value offered in What I send beside the fixed fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtraInfo {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// Where an offered extra is read from: a shipped value (through the player's override, if
/// any) or one the player's catalog adds.
enum ExtraSource<'a> {
    Shipped,
    Player(&'a ValueDef),
}

fn extra_source<'a>(cat: &'a Catalog, id: &str) -> Option<ExtraSource<'a>> {
    if !is_extra_id(id) || FIELD_SOURCES.contains(&id) {
        return None;
    }
    if cat.shipped.value_def(id).is_some() {
        return cat.is_shareable(id).then_some(ExtraSource::Shipped);
    }
    cat.player
        .value(id)
        .filter(|d| d.shareable)
        .map(ExtraSource::Player)
}

/// The name a value is shown by: the player's rename of a shipped one, else its label.
fn label_of<'a>(cat: &'a Catalog, def: &'a ValueDef) -> &'a str {
    cat.player
        .relabels
        .get(&def.id)
        .map_or(def.label.as_str(), |r| r.label.as_str())
}

/// Every value the catalog offers for sharing beyond the fixed fields, in catalog order: shipped
/// values first, then the player's. Decided by each value's `shareable` key only.
pub fn offered_extras(cat: &Catalog) -> Vec<ExtraInfo> {
    let defs = cat
        .shipped
        .values
        .iter()
        .chain(cat.player.values.iter())
        .filter(|d| extra_source(cat, &d.id).is_some());
    defs.map(|d| {
        let def = cat.read_def(&d.id).unwrap_or(d);
        ExtraInfo {
            id: d.id.clone(),
            label: label_of(cat, d).to_owned(),
            unit: def.unit.clone(),
        }
    })
    .collect()
}

fn clip(text: &str, max: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(max).collect()
}

/// An offered value as an extra: its value as the telemetry has it. None when the catalog no
/// longer offers it, or it has no value now.
pub fn read_extra(cat: &Catalog, state: &StateModel, id: &str) -> Option<Extra> {
    let def = match extra_source(cat, id)? {
        ExtraSource::Shipped => cat.read_def(id)?,
        ExtraSource::Player(def) => def,
    };
    let value = match sent_value(state, def)? {
        Value::Bool(on) => ExtraValue::Flag(on),
        Value::Number(n) => ExtraValue::Number(n.as_f64()?),
        Value::String(text) => ExtraValue::Text(clip(&text, MAX_EXTRA_TEXT)),
        _ => return None,
    };
    Some(Extra::new(id, value))
}

/// This app's own definition of an extra id, the one a received extra is drawn through: the
/// player's value, or a shipped one as the app reads it.
pub fn extra_def<'a>(cat: &'a Catalog, id: &str) -> Option<&'a ValueDef> {
    if !is_extra_id(id) || FIELD_SOURCES.contains(&id) {
        return None;
    }
    match cat.shipped.value_def(id) {
        Some(_) => cat.read_def(id),
        None => cat.player.value(id),
    }
}

/// Every extra this player's catalog defines, its own values first, then the shipped ones in
/// catalog order: all of them, whatever their `"shareable"` says, which is about sending.
fn defined_extras(cat: &Catalog) -> impl Iterator<Item = &str> {
    let player = cat.player.values.iter().map(|d| d.id.as_str());
    let shipped = cat.shipped.values.iter().map(|d| d.id.as_str());
    let mut seen = HashSet::new();
    player
        .chain(shipped)
        .filter(move |id| extra_def(cat, id).is_some() && seen.insert(*id))
}

/// How many extras this player's catalog defines; past [`MAX_EXTRAS`] the load report says
/// that only the first are asked for.
pub fn defined_extra_count(cat: &Catalog) -> usize {
    defined_extras(cat).count()
}

/// The extras this player is ready for, asked of every sender and the only ones taken in: every
/// value its own catalog defines (a widget or catalog entry for it is how it accepts it). At most
/// [`MAX_EXTRAS`], the player's own first.
pub fn ready_extras(cat: &Catalog) -> BTreeSet<String> {
    defined_extras(cat)
        .take(MAX_EXTRAS)
        .map(str::to_owned)
        .collect()
}

/// The fixed card fields that hold one value, with the catalog value each is built from: a
/// widget that reads a crewmate shows these from their card.
const FIELD_VALUES: &[(&str, &str)] = &[
    ("ship.name", "ship.name"),
    ("ship.class", "ship.class_name"),
    ("ship.mode", "ship.master_mode"),
    ("ship.shields", "ship.shields"),
    ("ship.hull", "ship.hull"),
    ("ship.fuel", "ship.hydrogen_fuel"),
    ("ship.quantum", "ship.quantum_fuel"),
    ("ship.crew_role", "actor.crew_role"),
    ("ship.seat", "actor.seat"),
    ("char.health", "actor.health"),
    ("char.oxygen", "actor.oxygen"),
    ("detail.speed", "ship.speed"),
    ("detail.altitude", "ship.altitude"),
];

/// The card fields a widget reading a crewmate needs for these catalog values.
pub fn fields_for_values<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    ids.into_iter()
        .filter_map(|id| {
            FIELD_VALUES
                .iter()
                .find(|(_, v)| *v == id)
                .map(|(field, _)| *field)
        })
        .collect()
}

/// A crewmate's single-value card fields, and their life when the card carries it, as this
/// player's page shows values, by the catalog value each is built from, labelled through this
/// app's catalog. A dash is no data.
pub fn field_entries(cat: &Catalog, card: &Card) -> Vec<(String, Value)> {
    let life = card.state.map(|life| {
        let (text, tone) = life_reading(life);
        let entry = serde_json::json!({
            "id": LIFE_VALUE, "label": "Life", "short": "LIFE", "freshness": "fresh",
            "text": text, "tone": tone, "lamp": "unknown",
        });
        (LIFE_VALUE.to_owned(), entry)
    });
    FIELD_VALUES
        .iter()
        .filter_map(|(field, id)| {
            let f = card.fields.get(field)?;
            let def = cat.read_def(id)?;
            let known = f.text != DASH && f.tone != Tone::Unknown;
            let mut entry = serde_json::json!({
                "id": id,
                "label": label_of(cat, def),
                "short": def.short,
                "freshness": if known { "fresh" } else { "absent" },
                "text": if known { strip_text(&f.text) } else { DASH.to_owned() },
                "tone": f.tone,
                "lamp": "unknown",
            });
            if let Some(x) = f.fraction.filter(|_| known) {
                entry["fraction"] = serde_json::json!(x);
            }
            Some(((*id).to_owned(), entry))
        })
        .chain(life)
        .collect()
}

/// A received extra as this player's page shows a value (`values` in the values push), drawn
/// through this app's definition; None for an id this catalog does not define.
pub fn extra_entry(cat: &Catalog, extra: &Extra) -> Option<Value> {
    let def = extra_def(cat, &extra.id)?;
    let sent = match &extra.value {
        ExtraValue::Flag(on) => Value::Bool(*on),
        ExtraValue::Number(n) => {
            serde_json::Number::from_f64(*n).map_or(Value::Null, Value::Number)
        }
        ExtraValue::Text(t) => Value::String(t.clone()),
    };
    let view = view_of_sent(def, &sent);
    let tone = tone_of_text(&view.text, view.fraction, view.on);
    let live = view.freshness == Freshness::Fresh;
    let mut entry = serde_json::to_value(&view).ok()?;
    entry["label"] = Value::String(label_of(cat, def).to_owned());
    entry["tone"] = serde_json::to_value(if live { tone } else { Tone::Unknown }).ok()?;
    entry["lamp"] = Value::String(
        match view.on {
            Some(true) => "on",
            Some(false) => "off",
            None => "unknown",
        }
        .to_owned(),
    );
    Some(entry)
}

/// The health gauge as a 0..1 fraction while the actor section is fresh, for [`LifeTracker`].
pub fn health_fraction(state: &StateModel) -> Option<f64> {
    catalog::current()
        .read_value(state, "actor.health")
        .filter(|v| v.freshness == Freshness::Fresh)
        .and_then(|v| v.fraction)
}

/// Build the card a sender sends for `wanted`: the fields and extras both consented to and asked
/// for, each extra only while the catalog still offers it.
pub fn build_card_for(
    state: &StateModel,
    life: &LifeTracker,
    now_ms: i64,
    sender: &Sender,
    wanted: &Subscription,
    cat: &Catalog,
) -> Card {
    let fields: HashSet<&'static str> = wanted.fields.iter().copied().collect();
    let mut card = build_card(state, life, now_ms, sender, &fields);
    card.extra = Extras::new(
        sendable_extra(&sender.consent, |id| wanted.wants(id))
            .filter_map(|id| read_extra(cat, state, id)),
    );
    card
}

/// Build the card a sender sends: only fields that are both consented to and `wanted`.
pub fn build_card(
    state: &StateModel,
    life: &LifeTracker,
    now_ms: i64,
    sender: &Sender,
    wanted: &HashSet<&'static str>,
) -> Card {
    let cat = catalog::current();
    let fields = sendable(&sender.consent, |id| wanted.contains(id))
        .map(|f| (f.id, value_of(&cat, state, f.id)))
        .collect();
    let sharing = sender.consent.sharing();
    Card {
        schema: CARD_SCHEMA,
        member: sender.member.clone(),
        handle: sender.handle.clone(),
        sharing,
        state: sharing.character.then(|| life.life(now_ms)),
        fields: Fields(fields),
        source: None,
        extra: Default::default(),
    }
}
