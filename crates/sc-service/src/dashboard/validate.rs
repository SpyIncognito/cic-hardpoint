//! Reading dashboards from JSON a page or a file sent. An imported file is someone else's content
//! reaching this screen, so every tab and widget is rebuilt from known fields only, every bind is
//! checked against the lists the service knows, and looks are names from the kind table. The
//! reasons are the TypeScript service's own strings, in the same order.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;
use serde_json::{Map, Number, Value};

use sc_core::catalog;
use sc_core::js;

use super::migrate;
use super::model::{
    Bezel, BezelBind, BezelButton, Bind, BindKind, BoxChoice, CELLS, COLUMNS, Dashboard, FILE_KIND,
    IconColours, KEYBIND_REMOVED, KindDef, MAX_BEZEL_BUTTONS, MAX_BUTTON_INDEX, MAX_COLUMNS,
    MAX_DISPLAY_LABEL, MAX_GAMEPAD_ID, MAX_LABEL, MAX_ROWS, MAX_TABS, MAX_WIDGETS, Mode, OnOff,
    Orientation, Placement, REMOVED_KIND, REMOVED_LOOKS, Tab, WIDGET_KIND, WIDGET_SCHEMA_VERSION,
    Widget, WidgetOptions, fitted_rows, is_lamp_value, kind_def, look_actions, look_only_for,
    look_values,
};
use crate::build_info::Build;
use crate::json::{int_in, is_integer, js_keys, js_string, to_js_value};
use crate::widgets::text_boxes;

const WIDGET_FIELDS: &[&str] = &[
    "id",
    "kind",
    "widget",
    "x",
    "y",
    "w",
    "h",
    "bind",
    "look",
    "label",
    "hideUnsupported",
    "options",
    "reads",
];
/// A widget and look's text box choices, beside the fields every widget has.
const BOXES: &str = "boxes";
const OPTION_FIELDS: &[&str] = &["orientation", "iconColours"];
/// A hold this branch once saved on a board widget or bezel button, before hold moved to the JSON
/// alone (decision J); it never shipped, so it is dropped unread.
const RETIRED_HOLD: &str = "hold";
const TAB_FIELDS: &[&str] = &[
    "id",
    "name",
    "columns",
    "rows",
    "widgets",
    "placement",
    "bezel",
    "theme",
];
const PLACEMENT_FIELDS: &[&str] = &["displayLabel", "fullscreen"];
const BEZEL_FIELDS: &[&str] = &["gamepadId", "buttons"];
const BUTTON_FIELDS: &[&str] = &["button", "bind", "label", RETIRED_HOLD];
const BEZEL_BIND_FIELDS: &[&str] = &["kind", "id", "to"];
const BIND_FIELDS: &[&str] = &["kind", "id", "invert"];

/// Number options a widget file declares, by name: (min, max).
pub type NumberOptions = HashMap<String, (f64, f64)>;

/// The board keeps numbers this far either side, as the widget engine reads them.
const MAX_OPTION_NUMBER: f64 = 1e6;

/// A formula name, `/^[A-Za-z][A-Za-z0-9_]{0,31}$/`, not one of the `app_` names the engine keeps.
fn is_option_name(s: &str) -> bool {
    s.len() <= 32
        && s.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !s.starts_with("app_")
}

/// A file widget's `options`; `None` when there are none to keep. `declared` is the widget's
/// number options when its file is loaded: a name it does not declare is refused and a number
/// outside its range is clamped. Without it only the form is checked, as a board keeps a widget
/// whose file is gone.
fn check_options(
    raw: Option<&Value>,
    file_widget: bool,
    declared: Option<&NumberOptions>,
    problems: &mut Vec<String>,
) -> Option<WidgetOptions> {
    let raw = raw?;
    let obj = match raw.as_object() {
        Some(obj) if file_widget || obj.keys().all(|k| k == RETIRED_HOLD) => obj,
        _ if !file_widget => {
            problems.push("options are for widgets drawn from files".to_owned());
            return None;
        }
        _ => {
            problems.push(format!(
                "options may hold only {} and the widget's number options",
                OPTION_FIELDS.join(", ")
            ));
            return None;
        }
    };
    let mut options = WidgetOptions::default();
    for (name, v) in obj
        .iter()
        .filter(|(k, _)| *k != RETIRED_HOLD && !OPTION_FIELDS.contains(&k.as_str()))
    {
        let range = declared.map(|d| d.get(name));
        if !is_option_name(name) || range == Some(None) {
            problems.push(format!(
                "option {} is not one of the widget's number options",
                quote_str(name)
            ));
            continue;
        }
        let Some(x) = v.as_f64().filter(|x| x.abs() <= MAX_OPTION_NUMBER) else {
            problems.push(format!(
                "option {} must be a number, at most 1e6 either side",
                quote_str(name)
            ));
            continue;
        };
        let number = match range.flatten() {
            Some(&(min, max)) if x < min || x > max => Number::from_f64(x.clamp(min, max)),
            _ => v.as_number().cloned(),
        };
        options.numbers.extend(number.map(|n| (name.clone(), n)));
    }
    match obj.get("orientation").map(Value::as_str) {
        None => {}
        Some(Some("horizontal")) => options.orientation = Some(Orientation::Horizontal),
        Some(Some("vertical")) => options.orientation = Some(Orientation::Vertical),
        Some(_) => problems.push("orientation must be horizontal or vertical".to_owned()),
    }
    match obj.get("iconColours").map(Value::as_str) {
        None => {}
        Some(Some("theme")) => options.icon_colours = Some(IconColours::Theme),
        Some(Some("file")) => options.icon_colours = Some(IconColours::File),
        Some(_) => problems.push("iconColours must be theme or file".to_owned()),
    }
    (options != WidgetOptions::default()).then_some(options)
}

/// Why a keybind part of an older dashboard is refused, or left out when read leniently.
fn removed(what: &str) -> String {
    format!("the {what} was removed, {KEYBIND_REMOVED}")
}

/// The lists a bind is checked against. `None` checks the form but not membership: the service's
/// own file is read before the game lists its actions.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub actions: Option<HashSet<String>>,
    pub sequences: Option<HashSet<String>>,
    /// The built-in and user theme names.
    pub themes: Option<HashSet<String>>,
    /// The number options of each loaded file widget, by widget id.
    pub widget_numbers: Option<HashMap<String, NumberOptions>>,
    /// The loaded format 2 widgets whose data is a switch, mode, action, list or sequence, or a
    /// panel with any such slot, each with its looks that draw one value slot: only those looks
    /// can read a crewmate's card.
    pub widget_not_values: Option<HashMap<String, HashSet<String>>>,
}

/// `JSON.stringify(String(v).slice(0, 60))`.
fn quote(v: Option<&Value>) -> String {
    quote_str(&js_string(v))
}

pub(super) fn quote_str(s: &str) -> String {
    serde_json::to_string(&js::utf16_prefix(s, 60)).expect("a string serializes")
}

/// `/^[a-z0-9_-]{1,40}$/`
pub(super) fn is_id(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// `/^[a-z0-9_]{1,80}$/`
fn is_action(s: &str) -> bool {
    (1..=80).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Plain text only: no markup, no control characters.
pub fn is_plain(s: &str) -> bool {
    !s.chars().any(|c| c == '<' || c == '>' || c.is_control())
}

fn text(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
}

pub(super) fn extra_keys<'a>(map: &'a Map<String, Value>, known: &[&str]) -> Vec<&'a str> {
    js_keys(map)
        .into_iter()
        .filter(|k| !known.contains(k))
        .collect()
}

/// A theme reference: a name from the known themes, never a definition.
pub fn check_theme_ref(raw: &Value, known: &Known) -> Vec<String> {
    match raw.as_str().filter(|s| is_id(s)) {
        None => vec![
            "the theme must be a theme name (1 to 40 lower-case letters, digits, - or _)"
                .to_owned(),
        ],
        Some(id) if known.themes.as_ref().is_some_and(|t| !t.contains(id)) => {
            vec![format!("unknown theme {}", quote_str(id))]
        }
        Some(_) => vec![],
    }
}

/// A cell size: one of [`CELLS`] px.
pub fn check_cell(raw: &Value) -> Result<u32, String> {
    raw.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| CELLS.contains(n))
        .ok_or_else(|| "the cell size is 48, 64, 72, 80 or 96 px".to_owned())
}

pub fn check_name(name: Option<&Value>, what: &str) -> Vec<String> {
    match text(name) {
        Some(s) if !js::trim(s).is_empty() && js::utf16_len(s) <= MAX_LABEL => {
            if is_plain(s) {
                vec![]
            } else {
                vec![format!("{what} must be plain text (no < or >)")]
            }
        }
        _ => vec![format!("{what} must be 1 to {MAX_LABEL} characters")],
    }
}

fn check_bind(def: &KindDef, raw: Option<&Value>, known: &Known) -> Result<Bind, Vec<String>> {
    let Some(raw) = raw.and_then(Value::as_object) else {
        return Err(vec!["it has no bind".to_owned()]);
    };
    let mut problems: Vec<String> = extra_keys(raw, BIND_FIELDS)
        .into_iter()
        .map(|k| format!("bind field {} is not allowed", quote_str(k)))
        .collect();
    let bk = raw.get("kind");
    let Some(kind) = text(bk)
        .and_then(BindKind::from_name)
        .filter(|k| def.binds.contains(k))
    else {
        return Err(vec![format!(
            "a {} cannot bind to {}",
            def.name.to_lowercase(),
            quote(bk)
        )]);
    };
    if let Some(fixed) = kind.fixed() {
        return if problems.is_empty() {
            Ok(fixed)
        } else {
            Err(problems)
        };
    }

    let Some(id) = text(raw.get("id")) else {
        problems.push("the bind has no id".to_owned());
        return Err(problems);
    };
    let on_off = matches!(kind, BindKind::Value | BindKind::Toggle);
    match kind {
        BindKind::Value if catalog::current().value_def(id).is_none() => {
            problems.push(format!("unknown value {}", quote_str(id)))
        }
        BindKind::Value if def.kind == "lamp" && !is_lamp_value(id) => {
            problems.push(format!(
                "a lamp shows a caution or an on/off value, not {}",
                quote_str(id)
            ));
        }
        BindKind::Toggle if catalog::current().toggle_by_id(id).is_none() => {
            problems.push(format!("unknown toggle {}", quote_str(id)))
        }
        // An action the game does not list loads and is sent as written (spec decision C).
        BindKind::Action if !is_action(id) => {
            problems.push(format!("unknown game action {}", quote_str(id)));
        }
        BindKind::Sequence
            if !is_id(id) || known.sequences.as_ref().is_some_and(|s| !s.contains(id)) =>
        {
            problems.push(format!("unknown sequence {}", quote_str(id)));
        }
        // Only the form: a board keeps a widget whose file is gone, and shows why on its tile.
        BindKind::File if !crate::widgets::is_plain_id(id) => {
            problems.push(format!(
                "widget file id {} is not a plain id",
                quote_str(id)
            ));
        }
        _ => {}
    }
    let invert = raw.get("invert");
    if invert.is_some_and(|v| !v.is_boolean() || !on_off) {
        problems.push("invert must be true or false, on a value or toggle".to_owned());
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let id = id.to_owned();
    let invert = invert == Some(&Value::Bool(true));
    Ok(match kind {
        BindKind::Value => Bind::Value { id, invert },
        BindKind::Toggle => Bind::Toggle { id, invert },
        BindKind::Action => Bind::Action { id },
        BindKind::Sequence => Bind::Sequence { id },
        BindKind::File => Bind::File { id },
        _ => unreachable!("fixed binds are handled above"),
    })
}

#[derive(Debug, Default)]
pub struct WidgetCheck {
    pub widget: Option<Widget>,
    /// What stops the widget.
    pub problems: Vec<String>,
    pub unknown_kind: Option<String>,
    /// Fields left out.
    pub ignored: Vec<String>,
}

/// Rebuild one widget from known fields; it must fit the tab's `columns` x `rows` grid.
pub fn check_widget(raw: &Value, columns: u32, rows: u32, known: &Known) -> WidgetCheck {
    let Some(obj) = raw.as_object() else {
        return WidgetCheck {
            problems: vec!["it is not a widget".to_owned()],
            ..WidgetCheck::default()
        };
    };
    if let Some(migrated) = migrate::migrate(obj) {
        let boxed = migrate::text_into_boxes(&migrated);
        return check_widget_look(boxed.as_ref().unwrap_or(&migrated), columns, rows, known);
    }
    if text(obj.get("kind")) == Some(WIDGET_KIND) {
        let boxed = migrate::text_into_boxes(obj);
        return check_widget_look(boxed.as_ref().unwrap_or(obj), columns, rows, known);
    }
    let ignored: Vec<String> = extra_keys(obj, WIDGET_FIELDS)
        .into_iter()
        .map(str::to_owned)
        .collect();
    if text(obj.get("kind")) == Some(REMOVED_KIND) {
        return WidgetCheck {
            problems: vec![removed("keybind button")],
            ignored,
            ..WidgetCheck::default()
        };
    }
    let Some(def) = text(obj.get("kind")).and_then(kind_def) else {
        let kind = obj.get("kind");
        return WidgetCheck {
            problems: vec![format!("unknown widget kind {}", quote(kind))],
            unknown_kind: Some(js::utf16_prefix(&js_string(kind), 40)),
            ignored,
            ..WidgetCheck::default()
        };
    };
    let mut problems = Vec::new();
    let id = text(obj.get("id")).filter(|id| is_id(id));
    if id.is_none() {
        problems.push("its id must be 1 to 40 lower-case letters, digits, - or _".to_owned());
    }
    let rows_i = i64::from(rows);
    let cols = i64::from(columns);
    let x = int_in(obj.get("x"), 0, cols - 1);
    let y = int_in(obj.get("y"), 0, rows_i - 1);
    let w = int_in(obj.get("w"), 1, cols);
    let h = int_in(obj.get("h"), 1, rows_i);
    let rect = match (x, y, w, h) {
        (Some(x), Some(y), Some(w), Some(h)) if x + w <= cols && y + h <= rows_i => {
            Some((x, y, w, h))
        }
        _ => None,
    };
    match rect {
        None => problems.push(format!("it does not fit the {columns} x {rows} grid")),
        Some((_, _, w, h)) if w < def.min.w.into() || h < def.min.h.into() => {
            problems.push(format!(
                "the {} widget is at least {} x {} cells",
                def.name.to_lowercase(),
                def.min.w,
                def.min.h
            ));
        }
        Some(_) => {}
    }
    let look = text(obj.get("look")).and_then(|l| def.looks.iter().copied().find(|k| *k == l));
    if let Some(gone) = text(obj.get("look")).filter(|l| REMOVED_LOOKS.contains(&(def.kind, l))) {
        problems.push(removed(&format!("{gone} look")));
    } else if look.is_none() {
        problems.push(format!(
            "look {} is not one of {}",
            quote(obj.get("look")),
            def.looks.join(", ")
        ));
    }
    let label = obj.get("label");
    match label {
        None => {}
        Some(Value::String(s)) if js::utf16_len(s) <= MAX_LABEL => {
            if !is_plain(s) {
                problems.push("its label must be plain text (no < or >)".to_owned());
            }
        }
        Some(_) => problems.push(format!("its label must be at most {MAX_LABEL} characters")),
    }
    let hide = obj.get("hideUnsupported");
    if hide.is_some_and(|h| !h.is_boolean()) {
        problems.push("hideUnsupported must be true or false".to_owned());
    }
    let file_id = obj.get("bind").and_then(|b| text(b.get("id")));
    let declared = known
        .widget_numbers
        .as_ref()
        .and_then(|w| w.get(file_id.unwrap_or_default()));
    let options = check_options(
        obj.get("options"),
        def.kind == FILE_KIND.kind,
        declared,
        &mut problems,
    );
    let bind = check_bind(def, obj.get("bind"), known);
    let bind = match bind {
        Ok(bind) => Some(bind),
        Err(reasons) => {
            problems.extend(reasons);
            None
        }
    };
    let shows_value = matches!(bind, Some(Bind::Value { .. }));
    let reads = check_reads(obj.get("reads"), shows_value, &mut problems);
    if let (Some(raw_look), Some(bind)) = (text(obj.get("look")), &bind)
        && let Some(only) = look_only_for(raw_look)
        && !matches!(bind, Bind::Toggle { id, .. } if id == only)
    {
        problems.push(format!("the {raw_look} look is for the {only} toggle only"));
    }
    if def.kind == "readout"
        && let (Some(raw_look), Some(Bind::Value { id, .. })) = (text(obj.get("look")), &bind)
        && let Some(values) = look_values(raw_look)
        && !values.contains(&id.as_str())
    {
        problems.push(format!(
            "the {raw_look} look is for {} only",
            values.join(", ")
        ));
    }
    if def.kind == "action"
        && let (Some(raw_look), Some(Bind::Action { id })) = (text(obj.get("look")), &bind)
        && let Some(actions) = look_actions(raw_look)
        && !actions.contains(&id.as_str())
    {
        problems.push(format!(
            "the {raw_look} look is for {} only",
            actions.join(", ")
        ));
    }
    let (Some(id), Some((x, y, w, h)), Some(look), Some(bind), true) =
        (id, rect, look, bind, problems.is_empty())
    else {
        return WidgetCheck {
            problems,
            ignored,
            ..WidgetCheck::default()
        };
    };
    let label = text(label)
        .map(js::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned);
    let cell = |n: i64| u32::try_from(n).expect("checked to be on the grid");
    WidgetCheck {
        widget: Some(Widget {
            id: id.to_owned(),
            kind: def.kind,
            widget: None,
            x: cell(x),
            y: cell(y),
            w: cell(w),
            h: cell(h),
            bind,
            look: look.to_owned(),
            label,
            hide_unsupported: hide == Some(&Value::Bool(true)),
            options,
            boxes: BTreeMap::new(),
            reads,
        }),
        problems,
        unknown_kind: None,
        ignored,
    }
}

/// A widget stored as widget and look. Only its form is checked: a board keeps a widget whose
/// file is gone or refused, and the page shows why on its tile.
fn check_widget_look(
    obj: &Map<String, Value>,
    columns: u32,
    rows: u32,
    known: &Known,
) -> WidgetCheck {
    // A page may send back the bind it names the widget by; the widget id is what is kept.
    let ignored: Vec<String> = extra_keys(obj, WIDGET_FIELDS)
        .into_iter()
        .filter(|k| *k != BOXES)
        .map(str::to_owned)
        .collect();
    let mut problems = Vec::new();
    let id = text(obj.get("id")).filter(|id| is_id(id));
    if id.is_none() {
        problems.push("its id must be 1 to 40 lower-case letters, digits, - or _".to_owned());
    }
    let widget = text(obj.get("widget")).filter(|w| crate::widgets::is_widget_id(w));
    if widget.is_none() {
        problems.push("its widget must be a widget id".to_owned());
    }
    // A hand-written board may leave the look out: the widget opens in the look it starts with.
    let look = match obj.get("look") {
        None => widget.and_then(crate::widgets::default_look_of),
        raw => text(raw)
            .filter(|l| crate::widgets::is_look_name(l))
            .map(str::to_owned),
    };
    if look.is_none() {
        problems.push(if obj.contains_key("look") {
            "its look must be one of the widget's look names".to_owned()
        } else {
            "it has no look, and its widget has none to start with".to_owned()
        });
    }
    let (rows_i, cols) = (i64::from(rows), i64::from(columns));
    let rect = match (
        int_in(obj.get("x"), 0, cols - 1),
        int_in(obj.get("y"), 0, rows_i - 1),
        int_in(obj.get("w"), 1, cols),
        int_in(obj.get("h"), 1, rows_i),
    ) {
        (Some(x), Some(y), Some(w), Some(h)) if x + w <= cols && y + h <= rows_i => {
            Some((x, y, w, h))
        }
        _ => {
            problems.push(format!("it does not fit the {columns} x {rows} grid"));
            None
        }
    };
    let label = obj.get("label");
    match label {
        None => {}
        Some(Value::String(s)) if js::utf16_len(s) <= MAX_LABEL && is_plain(s) => {}
        Some(_) => problems.push(format!(
            "its label must be plain text of at most {MAX_LABEL} characters"
        )),
    }
    let hide = obj.get("hideUnsupported");
    if hide.is_some_and(|h| !h.is_boolean()) {
        problems.push("hideUnsupported must be true or false".to_owned());
    }
    let options = look_options(obj.get("options"), &mut problems);
    let boxes = box_choices(obj.get("boxes"), &mut problems);
    let reads = check_reads(
        obj.get("reads"),
        widget.is_some_and(|w| {
            shows_values(w)
                && known
                    .widget_not_values
                    .as_ref()
                    .and_then(|n| n.get(w))
                    .is_none_or(|looks| look.as_ref().is_some_and(|l| looks.contains(l)))
        }),
        &mut problems,
    );
    let (Some(id), Some(widget), Some(look), Some((x, y, w, h)), true) =
        (id, widget, look, rect, problems.is_empty())
    else {
        return WidgetCheck {
            problems,
            ignored,
            ..WidgetCheck::default()
        };
    };
    let cell = |n: i64| u32::try_from(n).expect("checked to be on the grid");
    WidgetCheck {
        widget: Some(Widget {
            id: id.to_owned(),
            kind: WIDGET_KIND,
            widget: Some(widget.to_owned()),
            x: cell(x),
            y: cell(y),
            w: cell(w),
            h: cell(h),
            bind: Bind::Widget,
            look,
            label: text(label)
                .map(js::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned),
            hide_unsupported: hide == Some(&Value::Bool(true)),
            options,
            boxes,
            reads,
        }),
        problems,
        unknown_kind: None,
        ignored,
    }
}

/// A text box a board's choices name: a format 3 type's box number (1 to 999), or a format 2
/// look's box name, which a saved board keeps until the page writes the number in its place.
fn is_choice_box_id(id: &str) -> bool {
    let number = (1..=3).contains(&id.len())
        && !id.starts_with('0')
        && id.bytes().all(|b| b.is_ascii_digit());
    number || text_boxes::is_box_id(id)
}

/// A widget and look's text box choices: box ids, each with plain text, a font size and an
/// offset held to the bounds any look's `edit` may give. Which boxes the look has, and its own
/// ranges, are the page's: a board keeps the choices of a look whose file is gone.
fn box_choices(raw: Option<&Value>, problems: &mut Vec<String>) -> BTreeMap<String, BoxChoice> {
    let mut out = BTreeMap::new();
    let obj = match raw {
        None => return out,
        Some(Value::Object(obj)) if obj.len() <= text_boxes::MAX_BOXES => obj,
        Some(_) => {
            problems.push(format!(
                "boxes hold the choices of at most {} text boxes",
                text_boxes::MAX_BOXES
            ));
            return out;
        }
    };
    for (id, c) in obj {
        let why = format!(
            "box {} must be a box id with plain text of at most {} characters, a font size of {} to {} and an offset [x, y] within {} px",
            quote_str(id),
            text_boxes::MAX_TEXT,
            text_boxes::SIZE.0,
            text_boxes::SIZE.1,
            text_boxes::MAX_MOVE
        );
        let Some(c) = c.as_object().filter(|_| is_choice_box_id(id)) else {
            problems.push(why);
            continue;
        };
        let text = c.get("text").map(|t| {
            t.as_str()
                .filter(|t| js::utf16_len(t) <= text_boxes::MAX_TEXT && is_plain(t))
                .map(str::to_owned)
        });
        let number = |v: &Value, ok: &dyn Fn(f64) -> bool| match v {
            Value::Number(n) if n.as_f64().is_some_and(ok) => Some(n.clone()),
            _ => None,
        };
        let size = c.get("size").map(|s| number(s, &text_boxes::is_font_size));
        let within = |x: f64| x.abs() <= text_boxes::MAX_MOVE;
        let offset = c
            .get("offset")
            .map(|o| match o.as_array().map(Vec::as_slice) {
                Some([x, y]) => Some([number(x, &within)?, number(y, &within)?]),
                _ => None,
            });
        let known = c
            .keys()
            .all(|k| matches!(k.as_str(), "text" | "size" | "offset"));
        let refused = text.as_ref().is_some_and(Option::is_none)
            || size.as_ref().is_some_and(Option::is_none)
            || offset.as_ref().is_some_and(Option::is_none);
        if !known || refused {
            problems.push(why);
            continue;
        }
        let choice = BoxChoice {
            text: text.flatten(),
            size: size.flatten(),
            offset: offset.flatten(),
        };
        if choice != BoxChoice::default() {
            out.insert(id.clone(), choice);
        }
    }
    out
}

/// Whether a widget shows values only, so that reading a crewmate's card shows theirs: never a
/// switch, mode, action, list or sequence, which would draw this player's own under their name.
pub(super) fn shows_values(widget: &str) -> bool {
    use crate::widgets::{LIST_PREFIX, SEQUENCE_PREFIX};
    if widget.starts_with(LIST_PREFIX) || widget.starts_with(SEQUENCE_PREFIX) {
        return false;
    }
    let cat = sc_core::catalog::current();
    let (s, p) = (&cat.shipped, &cat.player);
    !(s.toggles.iter().any(|t| &*t.id == widget)
        || s.modes.iter().any(|m| m.id == widget)
        || s.actions.iter().any(|a| a.name == widget)
        || p.toggles.iter().any(|t| &*t.id == widget)
        || p.modes.iter().any(|m| m.id == widget)
        || p.actions.iter().any(|a| a.name == widget))
}

/// Whose card a widget reads: a fleet member id, on a widget that shows values.
fn check_reads(
    raw: Option<&Value>,
    shows_value: bool,
    problems: &mut Vec<String>,
) -> Option<String> {
    let raw = raw?;
    match raw.as_str() {
        Some(id) if fleet_proto::card::is_member_id(id) && shows_value => Some(id.to_owned()),
        Some(id) if fleet_proto::card::is_member_id(id) => {
            problems.push("reads is for a widget that shows a value".to_owned());
            None
        }
        _ => {
            problems.push("reads must be a fleet member's id".to_owned());
            None
        }
    }
}

const MAX_LOOK_OPTIONS: usize = 16;

/// A widget and look's options: plain names, each plain text, a number, true or false, or a
/// short list of them. Which the look reads is the look's own business.
fn look_options(raw: Option<&Value>, problems: &mut Vec<String>) -> Option<WidgetOptions> {
    let obj = match raw {
        None => return None,
        Some(Value::Object(obj)) if obj.len() <= MAX_LOOK_OPTIONS => obj,
        Some(_) => {
            problems.push(format!("options hold at most {MAX_LOOK_OPTIONS} settings"));
            return None;
        }
    };
    let plain = |v: &Value| match v {
        Value::String(s) => js::utf16_len(s) <= MAX_LABEL && is_plain(s),
        Value::Number(n) => n.as_f64().is_some_and(|x| x.abs() <= MAX_OPTION_NUMBER),
        Value::Bool(_) => true,
        _ => false,
    };
    let mut options = WidgetOptions::default();
    for (name, v) in obj.iter().filter(|(k, _)| *k != RETIRED_HOLD) {
        let fine = match v {
            Value::Array(list) => list.len() <= 8 && list.iter().all(plain),
            v => plain(v),
        };
        if !is_option_name(name) || !fine {
            problems.push(format!(
                "option {} must be a plain name with plain text, a number or a short list",
                quote_str(name)
            ));
            continue;
        }
        options.look.insert(name.clone(), v.clone());
    }
    (options != WidgetOptions::default()).then_some(options)
}

#[derive(Debug, Default)]
pub struct PlacementCheck {
    pub placement: Option<Placement>,
    pub problems: Vec<String>,
    pub ignored: Vec<String>,
}

pub fn check_placement(raw: Option<&Value>) -> PlacementCheck {
    let Some(obj) = raw.and_then(Value::as_object) else {
        return PlacementCheck {
            problems: vec!["the placement is not a display placement".to_owned()],
            ..PlacementCheck::default()
        };
    };
    let ignored: Vec<String> = extra_keys(obj, PLACEMENT_FIELDS)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut problems = Vec::new();
    let label = text(obj.get("displayLabel"));
    match label {
        Some(l) if !js::trim(l).is_empty() && js::utf16_len(l) <= MAX_DISPLAY_LABEL => {
            if !is_plain(l) {
                problems.push("the display name must be plain text (no < or >)".to_owned());
            }
        }
        _ => problems.push(format!(
            "the display name must be 1 to {MAX_DISPLAY_LABEL} characters"
        )),
    }
    let fullscreen = obj.get("fullscreen").and_then(Value::as_bool);
    if fullscreen.is_none() {
        problems.push("full screen must be true or false".to_owned());
    }
    let (Some(label), Some(fullscreen), true) = (label, fullscreen, problems.is_empty()) else {
        return PlacementCheck {
            placement: None,
            problems,
            ignored,
        };
    };
    PlacementCheck {
        placement: Some(Placement {
            display_label: js::trim(label).to_owned(),
            fullscreen,
        }),
        problems,
        ignored,
    }
}

fn check_bezel_bind(raw: Option<&Value>, known: &Known) -> Result<BezelBind, Vec<String>> {
    let Some(raw) = raw.and_then(Value::as_object) else {
        return Err(vec!["it has no bind".to_owned()]);
    };
    let mut problems: Vec<String> = extra_keys(raw, BEZEL_BIND_FIELDS)
        .into_iter()
        .map(|k| format!("bind field {} is not allowed", quote_str(k)))
        .collect();
    let kind = raw.get("kind");
    let id = raw.get("id");
    let to = raw.get("to");
    match text(kind) {
        Some("keybind") => return Err(vec![removed("keybind bind")]),
        Some("mode") => {
            let mode = match text(to) {
                Some("NAV") => Some(Mode::Nav),
                Some("SCM") => Some(Mode::Scm),
                _ => None,
            };
            if mode.is_none() {
                problems.push("master mode must be set to NAV or SCM".to_owned());
            }
            if id.is_some() {
                problems.push("a master mode bind has no id".to_owned());
            }
            return match mode {
                Some(to) if problems.is_empty() => Ok(BezelBind::Mode { to }),
                _ => Err(problems),
            };
        }
        Some("action" | "sequence" | "toggle") => {}
        _ => {
            return Err(vec![format!(
                "a bezel button cannot bind to {}",
                quote(kind)
            )]);
        }
    }
    let kind = text(kind).unwrap_or_default();
    let Some(id) = text(id) else {
        problems.push("the bind has no id".to_owned());
        return Err(problems);
    };
    match kind {
        "action" if !is_action(id) => {
            problems.push(format!("unknown game action {}", quote_str(id)));
        }
        "sequence" if !is_id(id) || known.sequences.as_ref().is_some_and(|s| !s.contains(id)) => {
            problems.push(format!("unknown sequence {}", quote_str(id)));
        }
        "toggle" if catalog::current().toggle_by_id(id).is_none() => {
            problems.push(format!("unknown toggle {}", quote_str(id)));
        }
        _ => {}
    }
    let to = match (kind, to.map(|v| text(Some(v)))) {
        (_, None) => None,
        ("toggle", Some(Some("on"))) => Some(OnOff::On),
        ("toggle", Some(Some("off"))) => Some(OnOff::Off),
        _ => {
            problems.push("to must be on or off, on a toggle".to_owned());
            None
        }
    };
    if !problems.is_empty() {
        return Err(problems);
    }
    let id = id.to_owned();
    Ok(match kind {
        "action" => BezelBind::Action { id },
        "sequence" => BezelBind::Sequence { id },
        _ => BezelBind::Toggle { id, to },
    })
}

#[derive(Debug, Default)]
pub struct BezelCheck {
    pub bezel: Option<Bezel>,
    pub problems: Vec<String>,
    pub skipped: Vec<String>,
}

/// Rebuild a tab's bezel mapping. Strict: any problem refuses it. Lenient: a bad button is left
/// out and reported; a mapping with no usable controller id is left out whole.
pub fn check_bezel(raw: Option<&Value>, known: &Known, strict: bool) -> BezelCheck {
    let refused = |problems| BezelCheck {
        problems,
        ..BezelCheck::default()
    };
    let Some(obj) = raw.and_then(Value::as_object) else {
        return refused(vec!["the bezel mapping is not a mapping".to_owned()]);
    };
    let mut problems = Vec::new();
    let pad = text(obj.get("gamepadId"));
    match pad {
        Some(p) if !js::trim(p).is_empty() && js::utf16_len(p) <= MAX_GAMEPAD_ID => {
            if !is_plain(p) {
                problems.push("the controller id must be plain text (no < or >)".to_owned());
            }
        }
        _ => problems.push(format!(
            "the controller id must be 1 to {MAX_GAMEPAD_ID} characters"
        )),
    }
    let list = obj.get("buttons").and_then(Value::as_array);
    if list.is_none() {
        problems.push("it has no button list".to_owned());
    }
    let (Some(pad), Some(list), true) = (pad, list, problems.is_empty()) else {
        return refused(problems);
    };
    let extra = extra_keys(obj, BEZEL_FIELDS);
    let mut issues = Vec::new();
    let mut left = Vec::new();
    if strict {
        issues.extend(
            extra
                .iter()
                .map(|k| format!("field {} is not allowed", quote_str(k))),
        );
    } else {
        left.extend(
            extra
                .iter()
                .map(|k| format!("ignored field {}", quote_str(k))),
        );
    }
    if list.len() > MAX_BEZEL_BUTTONS {
        if strict {
            issues.push(format!("at most {MAX_BEZEL_BUTTONS} bezel buttons"));
        } else {
            left.push(format!(
                "{} buttons over the cap of {MAX_BEZEL_BUTTONS} left out",
                list.len() - MAX_BEZEL_BUTTONS
            ));
        }
    }
    let mut buttons: Vec<BezelButton> = Vec::new();
    for (i, b) in list.iter().take(MAX_BEZEL_BUTTONS).enumerate() {
        let index = b
            .get("button")
            .filter(|v| b.is_object() && is_integer(v))
            .map(|v| format!(" (index {})", js_string(Some(v))))
            .unwrap_or_default();
        let at = format!("button {}{index}", i + 1);
        let mut reasons = Vec::new();
        let mut made = None;
        if let Some(obj) = b.as_object() {
            let button = int_in(obj.get("button"), 0, MAX_BUTTON_INDEX.into())
                .map(|n| u32::try_from(n).expect("in range"));
            match button {
                None => reasons.push(format!(
                    "the button index must be a whole number from 0 to {MAX_BUTTON_INDEX}"
                )),
                Some(n) if buttons.iter().any(|o| o.button == n) => {
                    reasons.push("its index is mapped twice".to_owned());
                }
                Some(_) => {}
            }
            let label = obj.get("label");
            match label {
                None => {}
                Some(Value::String(s)) if js::utf16_len(s) <= MAX_LABEL => {
                    if !is_plain(s) {
                        reasons.push("its label must be plain text (no < or >)".to_owned());
                    }
                }
                Some(_) => {
                    reasons.push(format!("its label must be at most {MAX_LABEL} characters"))
                }
            }
            let ignored = extra_keys(obj, BUTTON_FIELDS);
            if strict {
                reasons.extend(
                    ignored
                        .iter()
                        .map(|k| format!("field {} is not allowed", quote_str(k))),
                );
            } else if !ignored.is_empty() {
                let names: Vec<String> = ignored.iter().map(|k| quote_str(k)).collect();
                left.push(format!("{at}: ignored {}", names.join(", ")));
            }
            match check_bezel_bind(obj.get("bind"), known) {
                Ok(bind) => made = button.map(|button| (button, bind, label)),
                Err(bind_problems) => reasons.extend(bind_problems),
            }
        } else {
            reasons.push("it is not a button".to_owned());
        }
        if let (Some((button, bind, label)), true) = (made, reasons.is_empty()) {
            let label = text(label)
                .map(js::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned);
            buttons.push(BezelButton {
                button,
                bind,
                label,
            });
            continue;
        }
        if strict {
            issues.extend(reasons.iter().map(|r| format!("{at}: {r}")));
        } else {
            left.push(format!("{at}: skipped, {}", reasons.join("; ")));
        }
    }
    if !issues.is_empty() {
        return refused(issues);
    }
    BezelCheck {
        bezel: Some(Bezel {
            gamepad_id: js::trim(pad).to_owned(),
            buttons,
        }),
        problems: vec![],
        skipped: left,
    }
}

fn overlaps(a: &Widget, b: &Widget) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[derive(Debug, Default)]
pub struct TabCheck {
    pub tab: Option<Tab>,
    pub problems: Vec<String>,
    pub skipped: Vec<String>,
    pub unknown_kinds: Vec<String>,
}

/// Rebuild one tab. Strict (a save from a page): any problem refuses the tab. Lenient (an import
/// or the service's own file): a bad widget is skipped and reported, the rest is kept.
pub fn check_tab(raw: &Value, known: &Known, strict: bool) -> TabCheck {
    let mut out = TabCheck::default();
    let Some(obj) = raw.as_object() else {
        out.problems.push("It is not a tab".to_owned());
        return out;
    };
    let name = text(obj.get("name")).unwrap_or_default();
    let place = if name.is_empty() {
        format!("Tab {}", quote(obj.get("id")))
    } else {
        format!("Tab {}", quote_str(name))
    };
    let mut problems = Vec::new();
    let id = text(obj.get("id")).filter(|id| is_id(id));
    if id.is_none() {
        problems.push(format!(
            "{place}: the id must be 1 to 40 lower-case letters, digits, - or _"
        ));
    }
    problems.extend(check_name(obj.get("name"), &format!("{place}: the name")));
    let columns = match obj.get("columns") {
        None => Some(COLUMNS),
        columns => int_in(columns, COLUMNS.into(), MAX_COLUMNS.into())
            .map(|c| u32::try_from(c).expect("in range")),
    };
    if columns.is_none() {
        problems.push(format!(
            "{place}: columns must be a whole number from {COLUMNS} to {MAX_COLUMNS}"
        ));
    }
    let list = obj.get("widgets").and_then(Value::as_array);
    if list.is_none() {
        problems.push(format!("{place}: it has no widget list"));
    }
    let (Some(id), Some(columns), Some(list), true) = (id, columns, list, problems.is_empty())
    else {
        out.problems = problems;
        return out;
    };
    let extra = extra_keys(obj, TAB_FIELDS);
    if strict {
        problems.extend(
            extra
                .iter()
                .map(|k| format!("{place}: field {} is not allowed", quote_str(k))),
        );
    } else {
        out.skipped.extend(
            extra
                .iter()
                .map(|k| format!("{place}: ignored field {}", quote_str(k))),
        );
    }

    if list.len() > MAX_WIDGETS {
        if strict {
            problems.push(format!("{place}: at most {MAX_WIDGETS} widgets per tab"));
        } else {
            out.skipped.push(format!(
                "{place}: {} widgets over the cap of {MAX_WIDGETS} left out",
                list.len() - MAX_WIDGETS
            ));
        }
    }
    let mut widgets: Vec<Widget> = Vec::new();
    for (i, w) in list.iter().take(MAX_WIDGETS).enumerate() {
        let named = text(w.get("id"))
            .filter(|_| w.is_object())
            .map(|id| format!(" ({})", quote_str(id)))
            .unwrap_or_default();
        let at = format!("{place}, widget {}{named}", i + 1);
        let c = check_widget(w, columns, MAX_ROWS, known);
        out.unknown_kinds.extend(c.unknown_kind);
        let mut reasons = c.problems;
        if let Some(widget) = &c.widget {
            if widgets.iter().any(|o| o.id == widget.id) {
                reasons.push("its id is used twice".to_owned());
            } else if widgets.iter().any(|o| overlaps(o, widget)) {
                reasons.push("it overlaps another widget".to_owned());
            }
        }
        if strict {
            problems.extend(reasons.iter().map(|r| format!("{at}: {r}")));
            problems.extend(
                c.ignored
                    .iter()
                    .map(|k| format!("{at}: field {} is not allowed", quote_str(k))),
            );
            if reasons.is_empty() {
                widgets.extend(c.widget);
            }
            continue;
        }
        match c.widget {
            Some(widget) if reasons.is_empty() => {
                widgets.push(widget);
                if !c.ignored.is_empty() {
                    let names: Vec<String> = c.ignored.iter().map(|k| quote_str(k)).collect();
                    out.skipped
                        .push(format!("{at}: ignored {}", names.join(", ")));
                }
            }
            _ => out
                .skipped
                .push(format!("{at}: skipped, {}", reasons.join("; "))),
        }
    }
    let mut placement = None;
    if obj.contains_key("placement") {
        let p = check_placement(obj.get("placement"));
        if strict {
            problems.extend(p.problems.iter().map(|r| format!("{place}: {r}")));
            problems.extend(
                p.ignored
                    .iter()
                    .map(|k| format!("{place}: placement field {} is not allowed", quote_str(k))),
            );
        } else if p.placement.is_none() {
            out.skipped.push(format!(
                "{place}: display placement left out, {}",
                p.problems.join("; ")
            ));
        } else if !p.ignored.is_empty() {
            let names: Vec<String> = p.ignored.iter().map(|k| quote_str(k)).collect();
            out.skipped
                .push(format!("{place}: placement ignored {}", names.join(", ")));
        }
        placement = p.placement;
    }
    let mut bezel = None;
    if obj.contains_key("bezel") {
        let b = check_bezel(obj.get("bezel"), known, strict);
        if strict {
            problems.extend(b.problems.iter().map(|r| format!("{place}, bezel: {r}")));
        } else if b.bezel.is_none() {
            out.skipped.push(format!(
                "{place}: bezel mapping left out, {}",
                b.problems.join("; ")
            ));
        } else {
            out.skipped
                .extend(b.skipped.iter().map(|r| format!("{place}, bezel {r}")));
        }
        bezel = b.bezel;
    }
    let mut theme = None;
    if let Some(raw) = obj.get("theme") {
        let t = check_theme_ref(raw, known);
        if strict {
            problems.extend(t.iter().map(|r| format!("{place}: {r}")));
        } else if !t.is_empty() {
            out.skipped
                .push(format!("{place}: theme left out, {}", t.join("; ")));
        }
        if t.is_empty() {
            theme = raw.as_str().map(str::to_owned);
        }
    }
    if !problems.is_empty() {
        out.problems = problems;
        return out;
    }
    out.tab = Some(Tab {
        id: id.to_owned(),
        name: js::trim(name).to_owned(),
        columns,
        rows: fitted_rows(&widgets),
        widgets,
        placement,
        bezel,
        theme,
        placement_after_bezel: false,
    });
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub ok: bool,
    pub tabs: usize,
    pub widgets: usize,
    /// Every tab, widget or field left out, with the reason.
    pub skipped: Vec<String>,
    pub unknown_kinds: Vec<String>,
    /// Action buttons whose action holds by its JSON (decision J); each such press is timed by the
    /// service.
    pub hold_buttons: usize,
    /// Mapped bezel buttons across all tabs, and those whose action holds, held 1.5 s too.
    pub bezel_buttons: usize,
    pub hold_bezel_buttons: usize,
    /// The file's schema version is newer than this app's: only what this version knows was read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer_version: Option<Number>,
    /// The build that exported the file, when it is newer than this one: `0.3.1 (a1b2c3d
    /// 2026-12-21 08:00 UTC)`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer_build: Option<String>,
    /// Why nothing could be read, when `ok` is false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

impl ImportSummary {
    pub fn refused(problem: impl Into<String>) -> Self {
        Self {
            ok: false,
            tabs: 0,
            widgets: 0,
            skipped: vec![],
            unknown_kinds: vec![],
            hold_buttons: 0,
            bezel_buttons: 0,
            hold_bezel_buttons: 0,
            newer_version: None,
            newer_build: None,
            problem: Some(problem.into()),
        }
    }
}

/// Read a dashboard file leniently: what is understood is kept, the rest is listed in the summary.
pub fn read_dashboard(input: Option<&Value>, known: &Known) -> (Option<Dashboard>, ImportSummary) {
    read_dashboard_as(input, known, &Build::current())
}

/// [`read_dashboard`] as the build `this` reads it, which says whether the file is from a newer one.
pub fn read_dashboard_as(
    input: Option<&Value>,
    known: &Known,
    this: &Build,
) -> (Option<Dashboard>, ImportSummary) {
    let Some(obj) = input.and_then(Value::as_object) else {
        return (
            None,
            ImportSummary::refused("This is not a dashboard file (no schema version)"),
        );
    };
    let version = obj
        .get("schemaVersion")
        .filter(|v| is_integer(v) && v.as_f64().is_some_and(|f| f >= 1.0));
    let Some(version) = version else {
        return (
            None,
            ImportSummary::refused("This is not a dashboard file (no schema version)"),
        );
    };
    let Some(list) = obj.get("tabs").and_then(Value::as_array) else {
        return (
            None,
            ImportSummary::refused("This dashboard file has no tabs"),
        );
    };
    let mut summary = ImportSummary {
        problem: None,
        ..ImportSummary::refused("")
    };
    if version
        .as_f64()
        .is_some_and(|v| v > f64::from(WIDGET_SCHEMA_VERSION))
    {
        summary.newer_version = version.as_number().cloned();
    }
    summary.newer_build = this
        .newer_stamp(obj.get("build"))
        .map(|b| format!("{} ({})", b.version, b.id()));
    summary.skipped.extend(
        js_keys(obj)
            .into_iter()
            .filter(|k| !["schemaVersion", "build", "tabs", "theme", "cell"].contains(k))
            .map(|k| format!("Ignored field {}", quote_str(k))),
    );
    let mut theme = None;
    if let Some(raw) = obj.get("theme") {
        let t = check_theme_ref(raw, known);
        if t.is_empty() {
            theme = raw.as_str().map(str::to_owned);
        } else {
            summary
                .skipped
                .push(format!("Dashboard theme left out, {}", t.join("; ")));
        }
    }
    let cell = match obj.get("cell") {
        None | Some(Value::Null) => None,
        Some(raw) => match check_cell(raw) {
            Ok(c) => Some(c),
            Err(p) => {
                summary.skipped.push(format!("Cell size left out, {p}"));
                None
            }
        },
    };
    if list.len() > MAX_TABS {
        summary.skipped.push(format!(
            "{} tabs over the cap of {MAX_TABS} left out",
            list.len() - MAX_TABS
        ));
    }

    let mut tabs: Vec<Tab> = Vec::new();
    for raw in list.iter().take(MAX_TABS) {
        let c = check_tab(raw, known, false);
        summary.skipped.extend(c.skipped);
        summary.unknown_kinds.extend(c.unknown_kinds);
        match c.tab {
            None => summary
                .skipped
                .extend(c.problems.iter().map(|p| format!("{p}; tab skipped"))),
            Some(tab) if tabs.iter().any(|t| t.id == tab.id) => {
                summary.skipped.push(format!(
                    "Tab {}: its id is used twice; tab skipped",
                    quote_str(&tab.name)
                ));
            }
            Some(tab) => tabs.push(tab),
        }
    }
    if tabs.is_empty() {
        summary.problem = Some("No tab in this file could be read".to_owned());
        return (None, summary);
    }
    let mut seen = HashSet::new();
    summary.unknown_kinds.retain(|k| seen.insert(k.clone()));
    summary.ok = true;
    summary.tabs = tabs.len();
    summary.widgets = tabs.iter().map(|t| t.widgets.len()).sum();
    let cat = catalog::current();
    let default_hold = |id: &str| cat.default_hold(id);
    summary.hold_buttons = tabs
        .iter()
        .flat_map(|t| &t.widgets)
        .filter(|w| match (&w.bind, w.widget.as_deref()) {
            (Bind::Action { id }, _) => default_hold(id),
            // A button migrated from an old board is the action's own widget.
            (_, Some(widget)) => default_hold(widget),
            _ => false,
        })
        .count();
    let bezel_buttons = || {
        tabs.iter()
            .flat_map(|t| t.bezel.iter().flat_map(|b| &b.buttons))
    };
    summary.bezel_buttons = bezel_buttons().count();
    summary.hold_bezel_buttons = bezel_buttons()
        .filter(|b| matches!(&b.bind, BezelBind::Action { id } if default_hold(id)))
        .count();
    (Some(Dashboard { theme, cell, tabs }), summary)
}

/// Characters Windows does not allow in a file name.
const NOT_IN_FILE_NAMES: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const MAX_FILE_NAME_PART: usize = 60;

/// An export: its file name, with the dashboard's name in it, and the file, which records the
/// build that wrote it (`build`, after `schemaVersion`) so a reader can tell it is newer.
pub fn export_file(board_name: &str, dashboard: &Dashboard, build: &Build) -> (String, Value) {
    let cleaned: String = board_name
        .chars()
        .map(|c| {
            if c.is_control() || NOT_IN_FILE_NAMES.contains(&c) {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let cleaned: String = cleaned.chars().take(MAX_FILE_NAME_PART).collect();
    let cleaned = cleaned.trim_end_matches(['.', ' ']);
    let name = if cleaned.is_empty() {
        "Hardpoint dashboard.json".to_owned()
    } else {
        format!("Hardpoint dashboard - {cleaned}.json")
    };
    let mut file = serde_json::Map::new();
    let Value::Object(body) = to_js_value(dashboard) else {
        unreachable!("a dashboard is an object");
    };
    for (k, v) in body {
        let stamp = k == "schemaVersion";
        file.insert(k, v);
        if stamp {
            file.insert("build".to_owned(), build.stamp());
        }
    }
    (name, Value::Object(file))
}
