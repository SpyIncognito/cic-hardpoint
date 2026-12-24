//! A player's catalog entry with a shipped id may change how that value, toggle, mode or list is
//! read (plan 3a), so a game patch that moves a field can be fixed in JSON, and since format 3
//! a switch's or mode's actions too (decision E). Never push-to-talk, a kind or master mode.
//!
//! Everything this adds is here, behind [`READ_SIDE_OVERRIDES`], so it can be removed alone: with
//! the switch off, such an entry is refused as before.
//!
//! - An entry read another way is shareable only if it says so (decision K): `"shareable"` left
//!   out is false, so a repaired path is not offered to the fleet until the player sets it.
//! - A shipped toggle or mode running on an override shows a mark (decision E). Its presses keep
//!   exactly the holds their actions have without the override; the override adds none.

use serde::Serialize;

use super::catalog::ToggleDefOf;
use super::lists::ListDef;
use super::modes::ModeDef;
use super::player::{self, PlayerCatalog, PlayerToggle};
use crate::catalog::{Catalog, Shipped};
use crate::state::{StateModel, ValueDef, ValueView, ValueViewOf, read_value_of};

/// Off: an entry that changes more than a shipped id's label is refused, as before 3a.
pub const READ_SIDE_OVERRIDES: bool = true;

/// One entry of the player's catalog that overrides a shipped id, for the load report.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Override {
    pub id: String,
    /// `actions.json`, say.
    pub file: String,
    /// The keys that differ from the shipped entry, as the file writes them.
    pub changed: Vec<&'static str>,
    /// It reads another path than the shipped one.
    pub moved: bool,
    /// The shipped catalog now reads it the same way: the entry changes nothing.
    pub moot: bool,
    pub note: String,
    /// What the app reads in place of the shipped entry; `None` when moot.
    #[serde(skip)]
    read: Option<Read>,
}

#[derive(Debug, Clone, PartialEq)]
enum Read {
    Value(ValueDef),
    Toggle(PlayerToggle),
    Mode(ModeDef),
    List(ListDef),
}

impl Override {
    fn new(id: &str, file: &str, changed: Vec<&'static str>, moved: bool, read: Read) -> Self {
        Self {
            id: id.to_owned(),
            file: file.to_owned(),
            changed,
            moved,
            moot: false,
            note: format!("Using your catalog entry for {id}; Reset"),
            read: Some(read),
        }
    }
}

/// An entry that now says exactly what the shipped catalog says.
pub(super) fn moot(id: &str, file: &str) -> Override {
    Override {
        id: id.to_owned(),
        file: file.to_owned(),
        changed: Vec::new(),
        moved: false,
        moot: true,
        note: format!("Hardpoint now carries {id} at that path; your entry can go"),
        read: None,
    }
}

/// What the values push carries for an override: on a moved one of any kind, and on any toggle
/// or mode override (its tile shows the mark either way).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mark {
    #[serde(rename = "override")]
    pub overridden: bool,
    pub note: String,
}

// ------------------------------------------------------------------ checks, at load

/// A value entry with a shipped value's id that changes more than its label and short.
pub(super) fn check_value(
    file: &str,
    shipped: &ValueDef,
    given: &ValueDef,
) -> Result<Override, String> {
    let id = &given.id;
    // Destructured so that a field added to ValueDef must be placed on one side or the other.
    let ValueDef {
        id: _,
        label,
        short,
        kind,
        path,
        gauge,
        fallback,
        enum_text,
        in_seat,
        unit,
        fraction_as_percent,
        sentinel_text,
        words,
        integer,
        derive,
        shareable,
        scale,
        group: _,
    } = given;
    let fixed = [
        ("gauge", *gauge != shipped.gauge),
        ("fallback", *fallback != shipped.fallback),
        (
            "fractionAsPercent",
            *fraction_as_percent != shipped.fraction_as_percent,
        ),
        ("sentinelText", *sentinel_text != shipped.sentinel_text),
        ("derive", *derive != shipped.derive),
    ];
    if let Some((key, _)) = fixed.iter().find(|(_, differs)| *differs) {
        return Err(format!(
            "{id} is a shipped value; only its path, kind, unit, integer, words, enumText, inSeat, shareable, label and short may change, not {key}"
        ));
    }
    if *path != shipped.path {
        player::check_path(path)?;
    }
    let texts = words
        .iter()
        .flat_map(|(yes, no)| [yes, no])
        .chain(enum_text.iter().flatten().map(|(_, text)| text));
    for text in texts {
        player::check_text("a word", text, player::MAX_LABEL)?;
    }
    let changed: Vec<&'static str> = [
        ("path", *path != shipped.path),
        ("kind", *kind != shipped.kind),
        ("unit", *unit != shipped.unit),
        ("integer", *integer != shipped.integer),
        ("words", *words != shipped.words),
        ("enumText", *enum_text != shipped.enum_text),
        ("label", *label != shipped.label),
        ("short", *short != shipped.short),
        ("scale", *scale != shipped.scale),
        ("shareable", *shareable != shipped.shareable),
        ("inSeat", *in_seat != shipped.in_seat),
    ]
    .into_iter()
    .filter_map(|(key, differs)| differs.then_some(key))
    .collect();
    let moved = *path != shipped.path;
    Ok(Override::new(
        id,
        file,
        changed,
        moved,
        Read::Value(given.clone()),
    ))
}

/// A switch entry with a shipped id that changes more than its label and short.
pub(super) fn check_toggle(
    sh: &Shipped,
    file: &str,
    shipped: &PlayerToggle,
    given: &PlayerToggle,
) -> Result<Override, String> {
    let ToggleDefOf {
        id,
        label,
        short,
        toggle,
        on,
        off,
        path,
        fallback,
        field,
        on_when,
        off_when,
        moving_on_when,
        moving_off_when,
        support,
        on_label,
        off_label,
        reported,
        shareable,
        in_seat,
        group: _,
    } = given;
    // Decision E: a switch's actions may be mended after a game patch, as its path may.
    player::check_actions(
        [toggle]
            .into_iter()
            .chain(on)
            .chain(off)
            .map(String::as_str),
    )?;
    let fixed = [
        ("fallback", *fallback != shipped.fallback),
        ("support", *support != shipped.support),
        ("reported", *reported != shipped.reported),
    ];
    if let Some((key, _)) = fixed.iter().find(|(_, differs)| *differs) {
        return Err(format!(
            "{id} is a shipped toggle; only its path, field, onWhen, offWhen, movingOnWhen, movingOffWhen, toggle, on, off, inSeat, shareable, label and short may change, not {key}"
        ));
    }
    if *path != shipped.path {
        check_state_path(sh, path)?;
    }
    if field.as_deref().is_some_and(|f| !player::plain_id(f)) {
        return Err("field is lower-case letters, digits and _".into());
    }
    let changed: Vec<&'static str> = [
        ("path", *path != shipped.path),
        ("field", *field != shipped.field),
        ("onWhen", *on_when != shipped.on_when),
        ("offWhen", *off_when != shipped.off_when),
        ("movingOnWhen", *moving_on_when != shipped.moving_on_when),
        ("movingOffWhen", *moving_off_when != shipped.moving_off_when),
        ("label", *label != shipped.label),
        ("short", *short != shipped.short),
        (
            "onLabel",
            on_label.is_some() && *on_label != shipped.on_label,
        ),
        (
            "offLabel",
            off_label.is_some() && *off_label != shipped.off_label,
        ),
        ("shareable", *shareable != shipped.shareable),
        ("toggle", *toggle != shipped.toggle),
        ("on", *on != shipped.on),
        ("off", *off != shipped.off),
        (
            "inSeat",
            in_seat.is_some_and(|s| Some(s) != shipped.in_seat),
        ),
    ]
    .into_iter()
    .filter_map(|(key, differs)| differs.then_some(key))
    .collect();
    let moved = (path, field) != (&shipped.path, &shipped.field);
    Ok(Override::new(
        id,
        file,
        changed,
        moved,
        // A position left without its own word keeps the shipped one.
        Read::Toggle(ToggleDefOf {
            on_label: on_label.clone().or_else(|| shipped.on_label.clone()),
            off_label: off_label.clone().or_else(|| shipped.off_label.clone()),
            in_seat: in_seat.or(shipped.in_seat),
            ..given.clone()
        }),
    ))
}

/// A mode entry with a shipped id that changes more than its label.
pub(super) fn check_mode(
    sh: &Shipped,
    file: &str,
    shipped: &ModeDef,
    given: &ModeDef,
) -> Result<Override, String> {
    let ModeDef {
        id,
        label,
        path,
        in_seat,
        spooled,
        positions,
        support,
        shareable,
        group: _,
    } = given;
    if shipped.is_master_mode() {
        return Err(format!(
            "{id} is a shipped mode; only its label may change, since master mode is the app's own"
        ));
    }
    let same_names = positions.len() == shipped.positions.len()
        && positions
            .iter()
            .zip(&shipped.positions)
            .all(|(p, s)| p.name == s.name);
    if !same_names {
        return Err(format!(
            "{id} is a shipped mode; its positions' names cannot change, only their values, labels and actions"
        ));
    }
    player::check_actions(given.set_actions())?;
    let fixed = [
        ("spooled", *spooled != shipped.spooled),
        ("support", *support != shipped.support),
    ];
    if let Some((key, _)) = fixed.iter().find(|(_, differs)| *differs) {
        return Err(format!(
            "{id} is a shipped mode; only its path, positions' values, labels and actions, inSeat, shareable and label may change, not {key}"
        ));
    }
    if *path != shipped.path {
        check_state_path(sh, path)?;
    }
    let changed: Vec<&'static str> = [
        ("path", *path != shipped.path),
        ("positions", *positions != shipped.positions),
        ("label", *label != shipped.label),
        ("shareable", *shareable != shipped.shareable),
        (
            "inSeat",
            in_seat.is_some_and(|s| Some(s) != shipped.in_seat),
        ),
    ]
    .into_iter()
    .filter_map(|(key, differs)| differs.then_some(key))
    .collect();
    let moved = *path != shipped.path;
    Ok(Override::new(
        id,
        file,
        changed,
        moved,
        Read::Mode(ModeDef {
            in_seat: in_seat.or(shipped.in_seat),
            ..given.clone()
        }),
    ))
}

/// A list with a shipped id that the player's actions.json changes: read whole as it says.
pub(super) fn list_override(shipped: &ListDef, given: &ListDef) -> Override {
    let changed = [
        ("path", given.path != shipped.path),
        ("fields", given.fields != shipped.fields),
        ("label", given.label != shipped.label),
        ("short", given.short != shipped.short),
        ("shareable", given.shareable != shipped.shareable),
        ("inSeat", given.in_seat != shipped.in_seat),
    ]
    .into_iter()
    .filter_map(|(key, differs)| differs.then_some(key))
    .collect();
    Override::new(
        &given.id,
        player::FORMAT_3_FILE,
        changed,
        given.path != shipped.path,
        Read::List(given.clone()),
    )
}

/// A shipped state moved to a new path may not read another shipped state's (master mode's above
/// all), so one switch is never read as another.
fn check_state_path(sh: &Shipped, path: &str) -> Result<(), String> {
    player::check_path(path)?;
    if sh.state_path(path) {
        return Err(format!(
            "{path} is read by the app's own states; read it there"
        ));
    }
    Ok(())
}

// ------------------------------------------------------------------ reading

fn find_in<'a, T>(
    catalog: &'a PlayerCatalog,
    id: &str,
    pick: impl FnOnce(&'a Override, &'a Read) -> Option<T>,
) -> Option<T> {
    if !READ_SIDE_OVERRIDES {
        return None;
    }
    let o = catalog.overrides.iter().find(|o| o.id == id)?;
    pick(o, o.read.as_ref()?)
}

impl Catalog {
    /// A shipped value as the app reads it: the player's override, else the shipped definition.
    pub fn read_def(&self, id: &str) -> Option<&ValueDef> {
        let shipped = self.value_def(id)?;
        let read = find_in(&self.player, id, |_, r| match r {
            Read::Value(v) => Some(v),
            _ => None,
        });
        Some(read.unwrap_or(shipped))
    }

    /// A shipped value read through the player's override when there is one. The view keeps the
    /// shipped names (a relabel is applied where the names are shown).
    pub fn read_value(&self, state: &StateModel, id: &str) -> Option<ValueView<'_>> {
        let shipped = self.value_def(id)?;
        let def = self.read_def(id)?;
        if std::ptr::eq(def, shipped) {
            return Some(read_value_of(state, shipped));
        }
        Some(ValueViewOf {
            id: &shipped.id,
            label: &shipped.label,
            short: &shipped.short,
            ..read_value_of(state, def)
        })
    }

    /// Whether a shipped value may be offered to the fleet: its key as the app reads it, the
    /// player's entry's where one overrides it.
    pub fn is_shareable(&self, id: &str) -> bool {
        self.read_def(id).is_some_and(|d| d.shareable)
    }

    /// The player's reading of a shipped toggle, when an override is in use.
    pub fn override_toggle(&self, id: &str) -> Option<&PlayerToggle> {
        toggle_in(&self.player, id)
    }

    /// A shipped toggle as the app reads it: the player's override, else the shipped one.
    pub fn reading_toggle(&self, id: &str) -> Option<&PlayerToggle> {
        let shipped = self.toggle_by_id(id)?;
        Some(self.override_toggle(id).unwrap_or(shipped))
    }

    /// The player's reading of a shipped mode, when an override is in use.
    pub fn override_mode(&self, id: &str) -> Option<&ModeDef> {
        find_in(&self.player, id, |_, r| match r {
            Read::Mode(m) => Some(m),
            _ => None,
        })
    }

    /// What the values push carries for this id, if anything.
    pub fn mark(&self, id: &str) -> Option<Mark> {
        find_in(&self.player, id, mark_of)
    }
}

/// The player's reading of a shipped toggle in a given catalog, when an override is in use.
pub fn toggle_in<'a>(catalog: &'a PlayerCatalog, id: &str) -> Option<&'a PlayerToggle> {
    find_in(catalog, id, |_, r| match r {
        Read::Toggle(t) => Some(t),
        _ => None,
    })
}

/// Every mark a given catalog makes, by id.
pub fn marks_in(catalog: &PlayerCatalog) -> impl Iterator<Item = (&str, Mark)> {
    catalog
        .overrides
        .iter()
        .filter_map(|o| Some((o.id.as_str(), mark_of(o, o.read.as_ref()?)?)))
}

fn mark_of(o: &Override, r: &Read) -> Option<Mark> {
    let repaired = match r {
        Read::Value(_) => false,
        Read::List(_) => o.changed.contains(&"fields"),
        Read::Toggle(_) | Read::Mode(_) => true,
    };
    (o.moved || repaired).then(|| Mark {
        overridden: true,
        note: o.note.clone(),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sc_game::{BoxFuture, FrameStream, GameAction, GameApi, TriggerResult, TriggerStatus};
    use serde_json::{Value, json};

    use std::sync::Mutex;

    use super::*;
    use crate::catalog::current;
    use crate::engine::{Engine, EngineOptions};
    use crate::state::Freshness;

    fn toggle_by_id(id: &str) -> Option<PlayerToggle> {
        current().toggle_by_id(id).cloned()
    }

    fn shipped_value(id: &str) -> Option<ValueDef> {
        current().value_def(id).cloned()
    }

    fn is_shareable(id: &str) -> bool {
        current().is_shareable(id)
    }

    fn mark(id: &str) -> Option<Mark> {
        current().mark(id)
    }

    fn toggle(id: &str) -> Option<PlayerToggle> {
        current().override_toggle(id).cloned()
    }

    fn mode_by_id(id: &str) -> Option<ModeDef> {
        current().mode_by_id(id).cloned()
    }

    #[derive(Default)]
    struct Game {
        sent: Mutex<Vec<String>>,
    }

    impl GameApi for Game {
        fn open_stream(&self) -> FrameStream {
            Box::pin(futures_util::stream::empty())
        }

        fn list_actions(&self) -> BoxFuture<'_, Vec<GameAction>> {
            Box::pin(async { Vec::new() })
        }

        fn trigger_action(&self, name: &str, _: Option<u32>) -> BoxFuture<'_, TriggerResult> {
            self.sent.lock().unwrap().push(name.to_owned());
            Box::pin(async { TriggerResult::new(TriggerStatus::Ok, "") })
        }

        fn close(&self) {}
    }

    fn catalog(values: Value, toggles: Value) -> PlayerCatalog {
        let values = json!({ "format": 1, "values": values }).to_string();
        let states = json!({ "format": 1, "toggles": toggles }).to_string();
        let c = player::from_texts(Some(&values), None, Some(&states));
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        c
    }

    /// A shipped toggle as a player's file writes it, read from `path` instead.
    fn moved_toggle(id: &str, path: &str) -> Value {
        let t = toggle_by_id(id).unwrap();
        json!({
            "id": t.id, "label": t.label, "short": t.short, "toggle": t.toggle, "on": t.on,
            "off": t.off, "path": path, "fallback": t.fallback, "field": t.field,
            "onWhen": t.on_when, "offWhen": t.off_when,
            "movingOnWhen": t.moving_on_when, "movingOffWhen": t.moving_off_when
        })
    }

    fn engine() -> (Engine, Arc<Game>, Arc<Mutex<StateModel>>) {
        let game = Arc::new(Game::default());
        let state = Arc::new(Mutex::new(StateModel::default()));
        let engine = Engine::new(game.clone(), state.clone(), EngineOptions::default());
        (engine, game, state)
    }

    #[test]
    fn a_shipped_value_with_a_wrong_path_repaired_by_a_player_file_reads_the_new_path_and_is_not_shareable()
     {
        player::install_on_this_thread(catalog(
            json!([{
                "id": "ship.speed", "label": "Speed", "short": "SPD", "kind": "number",
                "path": "vehicle.state.flight.instruments.airspeed", "vehicle": true,
                "fallback": 0, "unit": "m/s"
            }]),
            json!([]),
        ));
        let mut state = StateModel::default();
        state.ingest(
            &json!({ "vehicle": { "state": { "flight": { "instruments": {
            "speed": 1.0, "airspeed": 42.0
        } } } } }),
        );
        let cat = current();
        let view = cat.read_value(&state, "ship.speed").unwrap();
        assert_eq!((view.text.as_str(), view.unit), ("42.0 m/s", Some("m/s")));
        assert!(
            !is_shareable("ship.speed"),
            "a player's entry is not shareable unless it says so"
        );
        let mark = mark("ship.speed").unwrap();
        assert!(mark.overridden);
        assert_eq!(mark.note, "Using your catalog entry for ship.speed; Reset");
        assert!(is_shareable("ship.altitude"));
    }

    #[test]
    fn a_players_value_reads_the_path_its_entry_gives_and_a_wrong_path_shows_no_data() {
        let c = catalog(
            json!([
                { "id": "ship.cabin_temp", "label": "Cabin", "short": "CAB", "kind": "number",
                  "path": "vehicle.state.cabin.temperature", "unit": "C" },
                { "id": "ship.typo", "label": "Typo", "short": "TYP", "kind": "number",
                  "path": "vehicle.state.cabin.temprature", "unit": "C" }
            ]),
            json!([]),
        );
        let mut state = StateModel::default();
        state.ingest(&json!({ "vehicle": { "state": { "cabin": { "temperature": 21.5 } } } }));
        let read = |id: &str| read_value_of(&state, c.value(id).unwrap()).text;
        assert!(read("ship.cabin_temp").starts_with("21"));
        assert_eq!(
            read("ship.typo"),
            crate::state::values::DASH,
            "a wrong path shows no data"
        );
        assert!(
            !c.value("ship.typo").unwrap().shareable,
            "a value a file adds is not shareable unless it says so"
        );
    }

    #[test]
    fn a_relabel_keeps_the_shipped_key_and_a_new_unit_is_shareable_only_when_it_says_so() {
        let shipped = shipped_value("ship.speed").unwrap();
        let entry = |label: &str, unit: &str, shareable: Option<bool>| {
            let mut v = json!({
                "id": "ship.speed", "label": label, "short": "AS", "kind": "number",
                "path": shipped.path, "vehicle": true, "fallback": 0, "unit": unit
            });
            if let Some(s) = shareable {
                v["shareable"] = json!(s);
            }
            v
        };
        let relabel = catalog(json!([entry("Airspeed", "m/s", None)]), json!([]));
        assert_eq!(relabel.relabels["ship.speed"].label, "Airspeed");
        assert!(relabel.overrides.is_empty());
        player::install_on_this_thread(relabel);
        assert!(is_shareable("ship.speed"));

        let unit = catalog(json!([entry("Airspeed", "km/s", None)]), json!([]));
        assert_eq!(
            unit.overrides[0].changed,
            ["unit", "label", "short", "shareable"]
        );
        player::install_on_this_thread(unit);
        let mut state = StateModel::default();
        state.ingest(
            &json!({ "vehicle": { "state": { "flight": { "instruments": { "speed": 3.0 } } } } }),
        );
        assert_eq!(
            current().read_value(&state, "ship.speed").unwrap().unit,
            Some("km/s")
        );
        assert!(!is_shareable("ship.speed"));
        assert_eq!(mark("ship.speed"), None);

        let shared = catalog(json!([entry("Airspeed", "km/s", Some(true))]), json!([]));
        assert_eq!(shared.overrides[0].changed, ["unit", "label", "short"]);
        player::install_on_this_thread(shared);
        assert!(is_shareable("ship.speed"));

        let kept_out = catalog(json!([entry("Speed", "m/s", Some(false))]), json!([]));
        assert_eq!(kept_out.overrides[0].changed, ["short", "shareable"]);
        player::install_on_this_thread(kept_out);
        assert!(!is_shareable("ship.speed"));
    }

    #[test]
    fn an_entry_the_shipped_catalog_now_matches_is_flagged_and_changes_nothing() {
        let shipped = shipped_value("ship.speed").unwrap();
        let c = catalog(
            json!([{
                "id": "ship.speed", "label": shipped.label, "short": shipped.short,
                "kind": "number", "path": shipped.path, "vehicle": true, "fallback": 0, "unit": "m/s"
            }]),
            json!([moved_toggle("gear", &toggle_by_id("gear").unwrap().path)]),
        );
        let notes: Vec<_> = c
            .overrides
            .iter()
            .map(|o| (o.moot, o.note.as_str()))
            .collect();
        assert_eq!(
            notes,
            [
                (
                    true,
                    "Hardpoint now carries ship.speed at that path; your entry can go"
                ),
                (
                    true,
                    "Hardpoint now carries gear at that path; your entry can go"
                )
            ]
        );
        player::install_on_this_thread(c);
        assert!(toggle("gear").is_none() && mark("gear").is_none() && mark("gear").is_none());
        let cat = current();
        assert!(std::ptr::eq(
            cat.read_def("ship.speed").unwrap(),
            cat.value_def("ship.speed").unwrap()
        ));
    }

    #[tokio::test]
    async fn an_overridden_state_is_marked_and_its_presses_keep_only_their_actions_holds() {
        let c = catalog(
            json!([]),
            json!([moved_toggle(
                "gear",
                "vehicle.state.flight.state.landing_gear"
            )]),
        );
        player::install_on_this_thread(c);
        assert!(mark("gear").unwrap().overridden);

        let (engine, game, state) = engine();
        // The shipped path says deployed, the moved one retracted.
        state
            .lock()
            .unwrap()
            .ingest(&json!({ "vehicle": { "state": { "flight": { "state": {
            "gear": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED",
            "landing_gear": "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED"
        } } } } }));
        assert_eq!(engine.view_toggle("gear").unwrap().on, Some(false));
        assert_eq!(
            engine.view_mode("gear").unwrap().position.as_deref(),
            Some("off")
        );
        assert!(!current().default_hold("v_deploy_landing_system"));
        // A plain press sends from the reading at the new path, as the action holds nowhere else.
        assert!(engine.set_position_held("gear", "on", false).await.is_ok());
        assert_eq!(*game.sent.lock().unwrap(), ["v_deploy_landing_system"]);
    }

    #[tokio::test]
    async fn an_overridden_flip_only_state_flips_from_its_new_reading_with_no_added_hold() {
        let esp = toggle_by_id("esp").unwrap();
        assert!(esp.on.is_none() && esp.off.is_none());
        let c = catalog(
            json!([]),
            json!([moved_toggle("esp", "vehicle.state.flight.settings.esp")]),
        );
        player::install_on_this_thread(c);
        assert!(mark("esp").unwrap().overridden);

        let (engine, game, state) = engine();
        state
            .lock()
            .unwrap()
            .ingest(&json!({ "vehicle": { "state": { "flight": { "settings": {
            "ifcs_esp": { "active": true }, "esp": { "active": false }
        } } } } }));
        let view = engine.view_toggle("esp").unwrap();
        assert_eq!((view.freshness, view.on), (Freshness::Fresh, Some(false)));
        assert!(engine.set_position_held("esp", "on", false).await.is_ok());
        assert_eq!(*game.sent.lock().unwrap(), ["v_ifcs_toggle_esp"]);
    }

    /// Decision E: a switch's or mode's actions may be mended after a game patch; push-to-talk
    /// never, and a position keeps its name.
    #[test]
    fn a_mended_action_is_read_and_push_to_talk_or_a_renamed_position_is_refused() {
        let shipped_mode = |f: &dyn Fn(&mut Value)| {
            let mut m = serde_json::to_value(mode_by_id("operator_mode").unwrap()).unwrap();
            f(&mut m);
            m
        };
        let mut off = moved_toggle("lights", "vehicle.state.lights.enabled");
        off["off"] = json!("v_lights_off_new");
        let mut toggle = moved_toggle("gear", "vehicle.state.flight.state.landing_gear");
        toggle["toggle"] = json!("foip_pushtotalk");
        let states = json!({
            "format": 1,
            "toggles": [off, toggle],
            "modes": [
                shipped_mode(&|m| m["positions"][0]["set"] = json!("v_set_mining_mode")),
            ]
        })
        .to_string();
        let c = player::from_texts(None, None, Some(&states));
        let all: Vec<_> = c
            .errors
            .iter()
            .map(|e| format!("{}: {}", e.key, e.reason))
            .collect();
        assert_eq!(
            all,
            ["toggles[1]: push-to-talk is the game's own; it is never offered"]
        );
        let lights = c.overrides.iter().find(|o| o.id == "lights").unwrap();
        assert!(lights.changed.contains(&"off"), "{:?}", lights.changed);
        let operator = c
            .overrides
            .iter()
            .find(|o| o.id == "operator_mode")
            .unwrap();
        assert_eq!(operator.changed, ["positions"]);
        player::install_on_this_thread(c);
        assert_eq!(
            current()
                .find_mode("lights")
                .unwrap()
                .position("off")
                .unwrap()
                .set
                .as_deref(),
            Some("v_lights_off_new")
        );
        let renamed = shipped_mode(&|m| m["positions"][0]["name"] = json!("quantum"));
        let states = json!({ "format": 1, "modes": [renamed] }).to_string();
        let c = player::from_texts(None, None, Some(&states));
        assert!(
            c.errors[0]
                .reason
                .contains("positions' names cannot change")
        );
    }

    #[test]
    fn a_moved_mode_reads_its_new_path_and_is_marked_but_master_mode_never_moves() {
        let mut m = serde_json::to_value(mode_by_id("operator_mode").unwrap()).unwrap();
        m["path"] = json!("actor.state.operator.mode");
        let states = json!({ "format": 1, "modes": [m] }).to_string();
        let c = player::from_texts(None, None, Some(&states));
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        player::install_on_this_thread(c);
        let mut state = StateModel::default();
        state.ingest(&json!({ "vehicle": { "state": { "name": "Ship" } }, "actor": { "state": { "operator": { "mode": "ACTOR_OPERATOR_MODE_SCANNING" } } } }));
        let view = current().view_mode(&state, "operator_mode").unwrap();
        assert_eq!(view.position.as_deref(), Some("scan"));
        assert!(mark("operator_mode").unwrap().overridden);
        assert_eq!(
            current().find_mode("operator_mode").unwrap().path,
            "actor.state.operator.mode"
        );
    }
}
