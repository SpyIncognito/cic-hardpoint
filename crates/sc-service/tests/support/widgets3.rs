//! The shipped format 3 widgets as the convert tests read them: each widget's type choices (the
//! format 2 look names they kept) and what each control's states send.

#![allow(dead_code)]

use std::sync::Arc;

use sc_service::widgets::format3::{Assigned, Control};
use sc_service::widgets::{Loaded, WidgetLibrary};

pub fn shipped() -> Arc<Loaded> {
    WidgetLibrary::new(None).snapshot()
}

/// The widget's type choices, in order.
pub fn look_names(l: &Loaded, id: &str) -> Vec<String> {
    let w = l.v3.widget(id).unwrap_or_else(|| panic!("no widget {id}"));
    w.choices.iter().map(|c| c.id.clone()).collect()
}

pub fn default_of(l: &Loaded, id: &str) -> Option<String> {
    l.v3.widget(id)?.default.clone()
}

pub fn control<'a>(l: &'a Loaded, id: &str, look: &str, control: &str) -> &'a Control {
    let w = l.v3.widget(id).unwrap_or_else(|| panic!("no widget {id}"));
    let c = w
        .choice(look)
        .unwrap_or_else(|| panic!("{id} has no {look}"));
    c.controls
        .iter()
        .find(|x| x.name == control)
        .unwrap_or_else(|| panic!("{id} {look} has no control {control}"))
}

/// What a state sends: its assignment and whether it holds.
pub fn send(l: &Loaded, id: &str, look: &str, ctl: &str, state: &str) -> (Assigned, bool) {
    let c = control(l, id, look, ctl);
    let s = c
        .states
        .iter()
        .find(|s| s.name == state)
        .unwrap_or_else(|| panic!("{id} {look} {ctl} has no state {state}"));
    (s.send.clone(), s.hold)
}

/// The action a state sends as written, or the one its position's set action is; a flip's the
/// switch's own toggle, which format 2 timed its hold by.
pub fn action_of(a: &Assigned) -> Option<String> {
    match a {
        Assigned::Action { action } => Some(action.clone()),
        Assigned::Set { action, .. } => action.clone(),
        Assigned::Flip { data } => Some(
            sc_core::catalog::current()
                .toggle_by_id(data)?
                .toggle
                .to_string(),
        ),
        _ => None,
    }
}

/// Every action a widget's type choice sends from any state, with the state's hold.
pub fn actions(l: &Loaded, id: &str, look: &str) -> Vec<(String, bool, bool)> {
    let w = l.v3.widget(id).unwrap_or_else(|| panic!("no widget {id}"));
    let Some(c) = w.choice(look) else {
        return Vec::new();
    };
    c.controls
        .iter()
        .flat_map(|ctl| &ctl.states)
        .filter_map(|s| Some((action_of(&s.send)?, s.hold, s.hold_follows)))
        .collect()
}
