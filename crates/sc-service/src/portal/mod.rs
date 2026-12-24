//! The portal and dashboard pages' WebSocket: the status model, the catalog, and the session
//! that runs every page message through one place.

pub mod policy;
pub mod session;
pub mod status;

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use sc_core::engine::{DEFAULT_SEQUENCES, Sequence};
use sc_core::{ControlCore, catalog};
use sc_game::GameAction;

use crate::dashboard::{BezelBind, Bind, DashboardStore, Known, NumberOptions, ThemeStore};
use crate::widgets::{Loaded, WidgetLibrary};

/// Game actions offered when the game is not running to list its own: the 5.0 list, then any
/// toggle action it lacks.
pub fn known_actions() -> Vec<GameAction> {
    let cat = catalog::current();
    let extra = cat
        .toggles()
        .iter()
        .flat_map(|t| t.actions())
        .filter(|name| cat.game_action(name).is_none())
        .map(|name| GameAction {
            name: name.to_owned(),
            category: "known".to_owned(),
            holdable: false,
        });
    cat.game_actions().iter().cloned().chain(extra).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogAction {
    pub name: String,
    /// The default label on a button: the game's own name, else the name made readable.
    pub label: String,
    pub category: String,
    pub toggle: Option<String>,
    pub confirm: bool,
    /// A press holds by default (decision J): its actions file says `"hold": true`, as the
    /// shipped one does for the confirm group.
    #[serde(rename = "needsHold")]
    pub needs_hold: bool,
    /// A hold may be sent (`hold_ms`), as the game lists it.
    pub holdable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub id: String,
    pub label: String,
}

/// An action as a picker lists it: an entry of actions.json, the player's own file included
/// (spec section 4), never only the game's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickerAction {
    pub name: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short: Option<String>,
    /// Its add-list heading, as actions.json names it.
    pub heading: String,
    /// The game's category, for the pickers' filter.
    pub game_category: String,
    /// The switch it is an action of, by label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toggle: Option<String>,
    pub needs_hold: bool,
    pub in_seat: bool,
    /// The running game lists it; false while the game gives no list.
    pub listed: bool,
    pub holdable: bool,
    /// From the player's own actions.json, or a shipped entry they changed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub player: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    /// What a picker offers: actions.json's actions, the player's included.
    pub actions: Vec<PickerAction>,
    /// The same actions in the shape the pages read before `actions`; kept until they move.
    pub game_actions: Vec<CatalogAction>,
    /// The running game listed its actions (`listed` says which).
    pub from_game: bool,
    pub toggles: Vec<Named>,
    pub values: Vec<Named>,
    pub sequences: Vec<Sequence>,
    pub defaults: Vec<Sequence>,
}

/// What a page offers to bind and edit: the game's actions (the known ones while it is closed),
/// toggles, values and sequences.
pub async fn catalog(core: &ControlCore, cat: &catalog::Catalog) -> Catalog {
    let from_game = core.actions().await;
    let listed = !from_game.is_empty();
    let game: HashMap<String, GameAction> =
        from_game.into_iter().map(|a| (a.name.clone(), a)).collect();
    let actions = match crate::widgets::loaded_of(cat) {
        Some(l) => picker_actions(&l.v3.layers, &game),
        None => Vec::new(),
    };
    Catalog {
        game_actions: actions
            .iter()
            .map(|a| CatalogAction {
                name: a.name.clone(),
                label: a.label.clone(),
                category: a.game_category.clone(),
                toggle: a.toggle.clone(),
                confirm: a.needs_hold,
                needs_hold: a.needs_hold,
                holdable: a.holdable,
            })
            .collect(),
        actions,
        from_game: listed,
        toggles: cat
            .toggles()
            .iter()
            .map(|t| Named {
                id: t.id.clone(),
                label: t.label.clone(),
            })
            .collect(),
        values: cat
            .values()
            .iter()
            .map(|v| Named {
                id: v.id.clone(),
                label: v.label.clone(),
            })
            .collect(),
        sequences: core.sequences().list(),
        defaults: DEFAULT_SEQUENCES.clone(),
    }
}

/// actions.json's actions as the pickers list them, in id order, never one that is never sent.
pub fn picker_actions(
    layers: &crate::widgets::format3::Layers,
    game: &HashMap<String, GameAction>,
) -> Vec<PickerAction> {
    let toggle_of = |name: &str| {
        layers.data.values().find_map(|e| {
            let of = ["on", "off", "toggle"]
                .iter()
                .any(|k| e.str(k) == Some(name));
            (of && e.str("dataKind") == Some("switch"))
                .then(|| e.str("label").unwrap_or_default().to_owned())
        })
    };
    layers
        .actions
        .iter()
        .filter(|(name, _)| !sc_core::engine::actions::is_excluded(name))
        .map(|(name, e)| PickerAction {
            label: layers.action_label(name),
            short: e.str("short").map(str::to_owned),
            heading: e.str("category").unwrap_or("Actions").to_owned(),
            game_category: e.str("gameCategory").unwrap_or("known").to_owned(),
            toggle: toggle_of(name),
            needs_hold: e.flag("hold"),
            in_seat: e.flag("inSeat"),
            listed: game.contains_key(name),
            holdable: game.get(name).is_some_and(|a| a.holdable),
            player: e.source == crate::widgets::Source::Player || e.overridden,
            name: name.clone(),
        })
        .collect()
}

/// The lists a dashboard bind and theme name are checked against; actions already on the
/// dashboard, on a widget or a bezel button, stay valid while the game is closed.
pub async fn known(
    core: &ControlCore,
    dashboards: &DashboardStore,
    themes: &ThemeStore,
    widgets: &WidgetLibrary,
) -> Known {
    let bound: Vec<String> = dashboards
        .all_tabs()
        .into_iter()
        .flat_map(|t| {
            let widgets = t.widgets.into_iter().filter_map(|w| match w.bind {
                Bind::Action { id } => Some(id),
                _ => None,
            });
            let buttons = t.bezel.into_iter().flat_map(|b| b.buttons);
            let buttons = buttons.filter_map(|b| match b.bind {
                BezelBind::Action { id } => Some(id),
                _ => None,
            });
            widgets.chain(buttons).collect::<Vec<_>>()
        })
        .collect();
    let mut actions: HashSet<String> = core.actions().await.into_iter().map(|a| a.name).collect();
    actions.extend(known_actions().into_iter().map(|a| a.name));
    actions.extend(catalog::current().hold_actions());
    actions.extend(bound);
    let loaded = widgets.snapshot();
    Known {
        actions: Some(actions),
        sequences: Some(core.sequences().list().into_iter().map(|s| s.id).collect()),
        themes: Some(themes.ids()),
        widget_numbers: Some(number_options(&loaded)),
        widget_not_values: Some(not_values(&loaded)),
    }
}

/// The loaded widgets that show more than values, each with its type choices that draw one
/// value.
fn not_values(loaded: &Loaded) -> HashMap<String, HashSet<String>> {
    loaded
        .v3
        .widgets
        .iter()
        .filter(|w| loaded.values_shown(&w.id).is_none())
        .map(|w| {
            (
                w.id.clone(),
                loaded.value_looks(&w.id).into_iter().collect(),
            )
        })
        .collect()
}

/// Each loaded widget's number options: the objects in its type choices' `options`, with
/// their range.
fn number_options(loaded: &Loaded) -> HashMap<String, NumberOptions> {
    loaded
        .v3
        .widgets
        .iter()
        .map(|w| {
            let declared = w
                .choices
                .iter()
                .flat_map(|c| &c.options)
                .filter_map(|(name, o)| {
                    let bound = |k| o.get(k).and_then(Value::as_f64);
                    Some((name.clone(), (bound("min")?, bound("max")?)))
                })
                .collect();
            (w.id.clone(), declared)
        })
        .collect()
}
