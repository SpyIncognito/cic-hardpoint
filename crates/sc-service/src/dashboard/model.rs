//! The dashboard file's types, the widget kind table and the starter tab. A new widget kind or
//! look is a row in [`WIDGET_KINDS`]; validation and the page's kind list read the table.

use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};

use sc_core::catalog;
use sc_core::state::{ValueKind, maker_short, ship_name};

/// The version a dashboard with every tab within [`COLUMNS`] writes, as 0.1.1 does.
pub const SCHEMA_VERSION: u32 = 1;
/// The version a dashboard with a tab wider than [`COLUMNS`] writes, so a reader that knows only
/// 24 columns sees it is newer.
pub const WIDE_SCHEMA_VERSION: u32 = 2;
/// The version an export holding a widget drawn from a file has; the newest this build reads.
/// 0.3.0 (which knows up to [`WIDE_SCHEMA_VERSION`]) does not refuse it: its import says the
/// export is newer and, if the player confirms, takes it without the file widgets.
pub const FILE_LOOK_SCHEMA_VERSION: u32 = 3;
/// The version an export holding a widget stored as widget and look (0.4.2) has; the newest this
/// build reads.
pub const WIDGET_SCHEMA_VERSION: u32 = 5;
/// The board kind of a widget stored as `{ widget, look, options }`.
pub const WIDGET_KIND: &str = "widget";
/// The columns every tab has at least, and all a tab had before 0.2.
pub const COLUMNS: u32 = 24;
pub const MAX_COLUMNS: u32 = 96;
pub const MIN_ROWS: u32 = 4;
pub const MAX_ROWS: u32 = 48;
pub const MAX_TABS: usize = 20;
/// The square cell sizes in px a dashboard may use; one without a size uses [`DEFAULT_CELL`].
pub const CELLS: [u32; 5] = [48, 64, 72, 80, 96];
pub const DEFAULT_CELL: u32 = 72;
pub const MAX_WIDGETS: usize = 200;
/// In UTF-16 code units, as the TS counts `length`.
pub const MAX_LABEL: usize = 40;
/// A display's name as the browser or Windows reports it, e.g. "DELL U2720Q".
pub const MAX_DISPLAY_LABEL: usize = 100;
pub const MAX_GAMEPAD_ID: usize = 200;
pub const MAX_BEZEL_BUTTONS: usize = 64;
/// Button indices a game controller may report; the MIP settings take the same range.
pub const MAX_BUTTON_INDEX: u32 = 127;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BindKind {
    Value,
    Toggle,
    Action,
    Sequence,
    Mode,
    Status,
    Shields,
    Power,
    Weapons,
    Fuel,
    Config,
    Quantum,
    Contract,
    Ports,
    /// A widget drawn from a file, by the file's id.
    File,
}

impl BindKind {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "value" => Self::Value,
            "toggle" => Self::Toggle,
            "action" => Self::Action,
            "sequence" => Self::Sequence,
            "mode" => Self::Mode,
            "status" => Self::Status,
            "shields" => Self::Shields,
            "power" => Self::Power,
            "weapons" => Self::Weapons,
            "fuel" => Self::Fuel,
            "config" => Self::Config,
            "quantum" => Self::Quantum,
            "contract" => Self::Contract,
            "ports" => Self::Ports,
            "file" => Self::File,
            _ => return None,
        })
    }

    /// The bind for a kind with no id: the widget shows one fixed part of the ship.
    pub fn fixed(self) -> Option<Bind> {
        Some(match self {
            Self::Mode => Bind::Mode,
            Self::Status => Bind::Status,
            Self::Shields => Bind::Shields,
            Self::Power => Bind::Power,
            Self::Weapons => Bind::Weapons,
            Self::Fuel => Bind::Fuel,
            Self::Config => Bind::Config,
            Self::Quantum => Bind::Quantum,
            Self::Contract => Bind::Contract,
            Self::Ports => Bind::Ports,
            Self::Value | Self::Toggle | Self::Action | Self::Sequence | Self::File => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Bind {
    /// `invert`: a lamp or toggle that shows the opposite state, e.g. CPLD lit while not decoupled.
    Value {
        id: String,
        #[serde(skip_serializing_if = "is_false")]
        invert: bool,
    },
    Toggle {
        id: String,
        #[serde(skip_serializing_if = "is_false")]
        invert: bool,
    },
    Action {
        id: String,
    },
    Sequence {
        id: String,
    },
    Mode,
    Status,
    Shields,
    Power,
    Weapons,
    Fuel,
    Config,
    Quantum,
    Contract,
    Ports,
    /// The widget file's id; the widget draws and presses as that file says.
    File {
        id: String,
    },
    /// Not written: a widget and look names its data by the widget's id.
    Widget,
}

impl Bind {
    fn is_widget(&self) -> bool {
        matches!(self, Self::Widget)
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(b: &bool) -> bool {
    !b
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Widget {
    pub id: String,
    /// A kind from [`WIDGET_KINDS`].
    pub kind: &'static str,
    /// The widget's id, for a widget stored as widget and look.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widget: Option<String>,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    #[serde(skip_serializing_if = "Bind::is_widget")]
    pub bind: Bind,
    /// One of the kind's looks, or the name of one of the widget's looks.
    pub look: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Hidden in use while the ship lacks the function it shows; greyed otherwise.
    #[serde(rename = "hideUnsupported", skip_serializing_if = "is_false")]
    pub hide_unsupported: bool,
    /// The player's settings for a widget drawn from a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<WidgetOptions>,
    /// Whose values a widget that shows values draws: a fleet member by id, for the extras their
    /// card carries; unset for this player's own game. A display choice only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reads: Option<String>,
    /// The player's choices for a widget and look's text boxes, by box id (plan 2a).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub boxes: std::collections::BTreeMap<String, BoxChoice>,
}

/// One text box's choices: its text, font size and offset from its anchor, in the look's pixels.
/// The page holds each to the range the look's `edit` gives.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BoxChoice {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<serde_json::Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<[serde_json::Number; 2]>,
}

/// A board widget's options, a widget file's (widget format 1, section 5a). An unset orientation
/// keeps the file's default; unset icon colours are the theme's, whatever the file says. `numbers`
/// are the player's values for the file's number options, by name. A board saves no hold: hold is
/// the JSON's alone (decision J).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Orientation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_colours: Option<IconColours>,
    #[serde(flatten)]
    pub numbers: std::collections::BTreeMap<String, serde_json::Number>,
    /// A widget and look's board options: its look's own and the app's (`word`).
    #[serde(flatten)]
    pub look: std::collections::BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IconColours {
    Theme,
    File,
}

impl Widget {
    pub fn is_file_look(&self) -> bool {
        matches!(self.bind, Bind::File { .. })
    }

    pub fn is_widget(&self) -> bool {
        self.widget.is_some()
    }
}

/// Where a detached tab goes: the display by its name, never its number, since Windows
/// renumbers displays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub display_label: String,
    pub fullscreen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OnOff {
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Mode {
    #[serde(rename = "NAV")]
    Nav,
    #[serde(rename = "SCM")]
    Scm,
}

/// What a bezel button sends: a toggle with `to` sets that state, without it acts as a widget
/// click.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum BezelBind {
    Action {
        id: String,
    },
    Sequence {
        id: String,
    },
    Toggle {
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<OnOff>,
    },
    Mode {
        to: Mode,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BezelButton {
    pub button: u32,
    pub bind: BezelBind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// One game controller (the browser's gamepad id) and what each of its buttons does on this tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bezel {
    pub gamepad_id: String,
    pub buttons: Vec<BezelButton>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: String,
    pub name: String,
    /// [`COLUMNS`] unless a widget was placed past them; written only when wider.
    pub columns: u32,
    pub rows: u32,
    pub widgets: Vec<Widget>,
    pub placement: Option<Placement>,
    pub bezel: Option<Bezel>,
    /// This tab's own theme, by name, over the dashboard's.
    pub theme: Option<String>,
    /// The TS store keeps a tab as a JS object: a placement set after the bezel is written after
    /// it, until the tab is next rebuilt. Kept so both services write the same bytes.
    pub placement_after_bezel: bool,
}

impl Default for Tab {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            columns: COLUMNS,
            rows: MIN_ROWS,
            widgets: Vec::new(),
            placement: None,
            bezel: None,
            theme: None,
            placement_after_bezel: false,
        }
    }
}

/// Rows follow the widgets, as columns do. A saved `rows` (0.2's Min rows) is not read.
pub fn fitted_rows(widgets: &[Widget]) -> u32 {
    widgets
        .iter()
        .map(|w| w.y + w.h)
        .max()
        .unwrap_or(0)
        .clamp(MIN_ROWS, MAX_ROWS)
}

impl Tab {
    pub fn is_wide(&self) -> bool {
        self.columns > COLUMNS
    }

    pub fn has_file_look(&self) -> bool {
        self.widgets.iter().any(Widget::is_file_look)
    }

    pub fn has_widget(&self) -> bool {
        self.widgets.iter().any(Widget::is_widget)
    }
}

impl Serialize for Tab {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("id", &self.id)?;
        map.serialize_entry("name", &self.name)?;
        if self.is_wide() {
            map.serialize_entry("columns", &self.columns)?;
        }
        map.serialize_entry("rows", &self.rows)?;
        map.serialize_entry("widgets", &self.widgets)?;
        let placement = self.placement.as_ref();
        if let Some(p) = placement.filter(|_| !self.placement_after_bezel) {
            map.serialize_entry("placement", p)?;
        }
        if let Some(b) = &self.bezel {
            map.serialize_entry("bezel", b)?;
        }
        if let Some(p) = placement.filter(|_| self.placement_after_bezel) {
            map.serialize_entry("placement", p)?;
        }
        if let Some(t) = &self.theme {
            map.serialize_entry("theme", t)?;
        }
        map.end()
    }
}

/// One dashboard as the page draws it and the export writes it. Its schema version is not kept
/// but follows from its tabs ([`schema_version`]), so a layout within 24 columns writes exactly
/// what 0.1.1 wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dashboard {
    /// The dashboard's theme by name (built-in or the user's); RSI when left out. A theme is
    /// only ever named here, never defined.
    pub theme: Option<String>,
    /// The square cells' size in px, one of [`CELLS`]; [`DEFAULT_CELL`] when left out.
    pub cell: Option<u32>,
    pub tabs: Vec<Tab>,
}

/// [`FILE_LOOK_SCHEMA_VERSION`] with a widget drawn from a file, [`WIDE_SCHEMA_VERSION`] when a
/// tab is wider than [`COLUMNS`], else [`SCHEMA_VERSION`].
pub fn schema_version(tabs: &[Tab]) -> u32 {
    if tabs.iter().any(Tab::has_widget) {
        WIDGET_SCHEMA_VERSION
    } else if tabs.iter().any(Tab::has_file_look) {
        FILE_LOOK_SCHEMA_VERSION
    } else if tabs.iter().any(Tab::is_wide) {
        WIDE_SCHEMA_VERSION
    } else {
        SCHEMA_VERSION
    }
}

impl Serialize for Dashboard {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("schemaVersion", &schema_version(&self.tabs))?;
        if let Some(t) = &self.theme {
            map.serialize_entry("theme", t)?;
        }
        if let Some(c) = &self.cell {
            map.serialize_entry("cell", c)?;
        }
        map.serialize_entry("tabs", &self.tabs)?;
        map.end()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Size {
    pub w: u32,
    pub h: u32,
}

/// What a widget kind may bind to, its looks (the first is the default), its starting and
/// smallest size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct KindDef {
    #[serde(skip)]
    pub kind: &'static str,
    pub name: &'static str,
    pub looks: &'static [&'static str],
    pub binds: &'static [BindKind],
    pub size: Size,
    pub min: Size,
}

const ONE: Size = Size { w: 1, h: 1 };

const fn kind(
    kind: &'static str,
    name: &'static str,
    looks: &'static [&'static str],
    binds: &'static [BindKind],
    size: (u32, u32),
    min: Size,
) -> KindDef {
    KindDef {
        kind,
        name,
        looks,
        binds,
        size: Size {
            w: size.0,
            h: size.1,
        },
        min,
    }
}

#[rustfmt::skip]
pub const WIDGET_KINDS: &[KindDef] = &[
    kind("lamp", "Lamp", &["square", "round"], &[BindKind::Value, BindKind::Toggle], (2, 1), ONE),
    kind("readout", "Readout", &["number", "bar", "arc", "dial", "compass", "column", "trace", "sweep", "tape", "state-tile", "boost-meter", "silhouette", "zone-chips"], &[BindKind::Value], (3, 2), ONE),
    kind("toggle", "Toggle", &["button", "switch", "lever", "gear-tile", "doors"], &[BindKind::Toggle], (3, 3), ONE),
    kind("action", "Action button", &["square", "round", "atc-framed", "atc-teal", "atc-line"], &[BindKind::Action], (3, 3), ONE),
    kind("sequence", "Sequence button", &["push", "square", "round"], &[BindKind::Sequence], (3, 3), ONE),
    kind("mode", "Master mode", &["selector"], &[BindKind::Mode], (4, 2), ONE),
    kind("status", "Status strip", &["strip", "session"], &[BindKind::Status], (24, 1), ONE),
    kind("shields", "Shield faces", &["outline", "combat", "ring", "facebars"], &[BindKind::Shields], (6, 6), Size { w: 6, h: 6 }),
    kind("power", "Power", &["columns", "pip-stack"], &[BindKind::Power], (9, 5), Size { w: 6, h: 4 }),
    kind("weapons", "Weapons", &["list"], &[BindKind::Weapons], (7, 5), Size { w: 6, h: 4 }),
    kind("fuel", "Fuel", &["bars"], &[BindKind::Fuel], (4, 6), Size { w: 2, h: 3 }),
    kind("config", "Configuration", &["list", "tiles"], &[BindKind::Config], (6, 9), Size { w: 4, h: 4 }),
    kind("quantum", "Quantum", &["card"], &[BindKind::Quantum], (5, 2), Size { w: 4, h: 2 }),
    kind("contract", "Contract", &["card"], &[BindKind::Contract], (5, 3), Size { w: 4, h: 3 }),
    kind("ports", "Port locks", &["switch"], &[BindKind::Ports], (5, 2), Size { w: 3, h: 2 }),
];

/// Why a stored keybind kind, look or bezel bind is left out: the app is API only, and the
/// Stream Deck plugin keeps its own keybinds.
pub const KEYBIND_REMOVED: &str = "the app is API only (keybinds stay on the Stream Deck plugin)";
/// The keybind widget kind, and the keybind looks of kinds that stay, as (kind, look).
pub const REMOVED_KIND: &str = "keybind";
pub const REMOVED_LOOKS: &[(&str, &str)] = &[("shields", "controls"), ("power", "pips")];

/// Looks drawn for one toggle only: the gear lever and tile are the landing gear's, the doors
/// selector the door locks'.
pub const LOOK_ONLY_FOR: &[(&str, &str)] = &[
    ("lever", "gear"),
    ("gear-tile", "gear"),
    ("doors", "door_locks"),
];
/// The lever's own starting size, taller than a button.
pub const LEVER_SIZE: Size = Size { w: 2, h: 4 };

pub fn look_only_for(look: &str) -> Option<&'static str> {
    LOOK_ONLY_FOR
        .iter()
        .find(|(l, _)| *l == look)
        .map(|(_, toggle)| *toggle)
}

/// Readout looks drawn for some values only: a gauge's scale and bands are made for its value.
/// Each look's starting size goes with it.
pub const LOOK_VALUES: &[(&str, Size, &[&str])] = &[
    (
        "arc",
        Size { w: 3, h: 3 },
        &[
            "actor.health",
            "actor.oxygen",
            "actor.hunger",
            "actor.thirst",
            "ship.hull",
            "ship.shields",
        ],
    ),
    (
        "dial",
        Size { w: 3, h: 3 },
        &[
            "ship.g_force",
            "actor.pressure",
            "actor.external_temperature",
        ],
    ),
    ("compass", Size { w: 4, h: 4 }, &["ship.heading"]),
    ("column", Size { w: 2, h: 4 }, &["actor.body_temperature"]),
    ("trace", Size { w: 4, h: 3 }, &["actor.heart_rate"]),
    ("sweep", Size { w: 4, h: 3 }, &["actor.heart_rate"]),
    ("tape", Size { w: 8, h: 2 }, &["ship.heading"]),
    (
        "state-tile",
        Size { w: 3, h: 2 },
        &["actor.breathable", "actor.gravity"],
    ),
    ("boost-meter", Size { w: 6, h: 3 }, &["ship.boost_reserves"]),
    ("silhouette", Size { w: 6, h: 8 }, &["actor.health"]),
    ("zone-chips", Size { w: 6, h: 2 }, &["location.armistice"]),
];

pub fn look_values(look: &str) -> Option<&'static [&'static str]> {
    LOOK_VALUES
        .iter()
        .find(|(l, _, _)| *l == look)
        .map(|(_, _, values)| *values)
}

/// Action button looks drawn for some actions only: the ATC family's request buttons.
pub const LOOK_ACTIONS: &[(&str, Size, &[&str])] = &[
    ("atc-framed", Size { w: 3, h: 3 }, ATC_ACTIONS),
    ("atc-teal", Size { w: 3, h: 3 }, ATC_ACTIONS),
    ("atc-line", Size { w: 3, h: 3 }, ATC_ACTIONS),
];
/// The requests to a station's or city's traffic control. The game does not report the answer.
pub const ATC_ACTIONS: &[&str] = &[
    "v_atc_request",
    "v_atc_loading_area_request",
    "v_toggle_docking_request",
];

pub fn look_actions(look: &str) -> Option<&'static [&'static str]> {
    LOOK_ACTIONS
        .iter()
        .find(|(l, _, _)| *l == look)
        .map(|(_, _, actions)| *actions)
}

/// A look table as the page gets it: an object keyed by look, each with its size and its ids
/// under `key`.
fn serialize_looks<S: Serializer>(
    s: S,
    table: &[(&'static str, Size, &'static [&'static str])],
    key: &'static str,
) -> Result<S::Ok, S::Error> {
    struct Entry(Size, &'static str, &'static [&'static str]);
    impl Serialize for Entry {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let mut map = s.serialize_map(Some(2))?;
            map.serialize_entry("size", &self.0)?;
            map.serialize_entry(self.1, self.2)?;
            map.end()
        }
    }
    let mut map = s.serialize_map(Some(table.len()))?;
    for &(look, size, ids) in table {
        map.serialize_entry(look, &Entry(size, key, ids))?;
    }
    map.end()
}

/// [`LOOK_VALUES`] as the page gets it, each look with its size and `values`.
pub struct LookValues;

impl Serialize for LookValues {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serialize_looks(s, LOOK_VALUES, "values")
    }
}

/// [`LOOK_ACTIONS`] as the page gets it, each look with its size and `actions`.
pub struct LookActions;

impl Serialize for LookActions {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serialize_looks(s, LOOK_ACTIONS, "actions")
    }
}

/// [`LOOK_ONLY_FOR`] as the page gets it: an object keyed by look.
pub struct LookOnlyFor;

impl Serialize for LookOnlyFor {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(LOOK_ONLY_FOR.len()))?;
        for (look, toggle) in LOOK_ONLY_FOR {
            map.serialize_entry(look, toggle)?;
        }
        map.end()
    }
}

/// A widget drawn from a file: its look and binds are the file's. Not in [`WIDGET_KINDS`], so the
/// page's kind list (the library) is unchanged; the page offers files from GET /api/widgets.
pub const FILE_KIND: KindDef = kind(
    "file",
    "From a file",
    &["file"],
    &[BindKind::File],
    (3, 3),
    ONE,
);

pub fn kind_def(kind: &str) -> Option<&'static KindDef> {
    WIDGET_KINDS
        .iter()
        .find(|k| k.kind == kind)
        .or((kind == FILE_KIND.kind).then_some(&FILE_KIND))
}

/// The kind table as the page gets it: an object keyed by kind, in table order.
pub struct KindTable;

impl Serialize for KindTable {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(WIDGET_KINDS.len()))?;
        for def in WIDGET_KINDS {
            map.serialize_entry(def.kind, def)?;
        }
        map.end()
    }
}

/// Value ids a lamp can show: the cautions and the on/off values.
pub fn lamp_values() -> Vec<String> {
    catalog::current()
        .values()
        .iter()
        .filter(|v| lamps(v))
        .map(|v| v.id.clone())
        .collect()
}

pub fn is_lamp_value(id: &str) -> bool {
    catalog::current().value_def(id).is_some_and(lamps)
}

fn lamps(v: &sc_core::state::ValueDef) -> bool {
    v.kind == ValueKind::Bool || v.id.starts_with("caution.")
}

/// The starter tab: the first tab of the layout that ships, [`super::boards::default_layout`].
pub fn starter_tab() -> Tab {
    super::boards::default_layout().dashboards[0].tabs[0].clone()
}

/// The generic dashboard of the layout that ships.
pub fn starter() -> Dashboard {
    super::boards::default_layout().dashboards[0].dashboard()
}

/// The dashboards file's own version: a list of dashboards. Version 1 files (one dashboard) are
/// read and migrated; the page and the export still see one dashboard in the version 1 shape.
pub const FILE_SCHEMA_VERSION: u32 = 2;
/// The file's version when a tab on any dashboard is wider than [`COLUMNS`]: 0.1.1 then refuses
/// the file and leaves it as it is, where it would otherwise drop the wide widgets on its next
/// save.
pub const WIDE_FILE_SCHEMA_VERSION: u32 = 3;
/// The file's version when any dashboard holds a widget drawn from a file: 0.3.0 reads up to
/// [`WIDE_FILE_SCHEMA_VERSION`], so it refuses the file and never writes over it. The newest this
/// build reads.
pub const FILE_LOOK_FILE_SCHEMA_VERSION: u32 = 4;
/// The file's version with a widget stored as widget and look; the newest this build reads. The
/// first write keeps a dated copy of the version 4 file (store.rs).
pub const WIDGET_FILE_SCHEMA_VERSION: u32 = 5;
/// The generic dashboard's id: the one for any ship without its own.
pub const GENERIC_ID: &str = "generic";
pub const MAX_BOARDS: usize = 40;
/// A ship's manufacturer and model as the stream gives them, in UTF-16 code units.
pub const MAX_SHIP_TEXT: usize = 60;
/// The stream's raw class name, e.g. "DRAK_Corsair".
pub const MAX_CLASS_NAME: usize = 100;

/// The ship a dashboard is for: manufacturer and model (from `ship.manufacturer` and
/// `ship.model`), and the stream's raw class name when it was made in the ship.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShipRef {
    pub manufacturer: String,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_name: Option<String>,
}

impl ShipRef {
    /// The ship's name as `ship.name` derives it, before any name the user gave it.
    pub fn derived_name(&self) -> String {
        if let Some(class_name) = self.class_name.as_deref().filter(|c| !c.is_empty()) {
            return ship_name("", class_name);
        }
        let maker = maker_short(&self.manufacturer).unwrap_or(&self.manufacturer);
        if maker.is_empty() {
            self.model.clone()
        } else {
            format!("{maker} {}", self.model)
        }
    }
}

/// One dashboard: its tabs and theme, and the ship it is for (none for the generic one).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Board {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ship: Option<ShipRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// The square cells' size in px; [`DEFAULT_CELL`] when left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<u32>,
    pub tabs: Vec<Tab>,
}

impl Board {
    pub fn is_generic(&self) -> bool {
        self.id == GENERIC_ID
    }

    /// The version 1 shape the page draws and the export writes.
    pub fn dashboard(&self) -> Dashboard {
        Dashboard {
            theme: self.theme.clone(),
            cell: self.cell,
            tabs: self.tabs.clone(),
        }
    }
}

/// dashboards.json, version 2, 3 with a wide tab, or 4 with a widget drawn from a file
/// ([`DashFile::schema_version`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashFile {
    /// The dashboard on screen.
    pub active: String,
    /// "Switch dashboard when I change ship"; off by default.
    pub switch_on_ship_change: bool,
    /// The generic dashboard first.
    pub dashboards: Vec<Board>,
}

impl DashFile {
    pub fn schema_version(&self) -> u32 {
        let tabs = || self.dashboards.iter().flat_map(|b| &b.tabs);
        if tabs().any(Tab::has_widget) {
            WIDGET_FILE_SCHEMA_VERSION
        } else if tabs().any(Tab::has_file_look) {
            FILE_LOOK_FILE_SCHEMA_VERSION
        } else if tabs().any(Tab::is_wide) {
            WIDE_FILE_SCHEMA_VERSION
        } else {
            FILE_SCHEMA_VERSION
        }
    }
}

impl Serialize for DashFile {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("schemaVersion", &self.schema_version())?;
        map.serialize_entry("active", &self.active)?;
        map.serialize_entry("switchOnShipChange", &self.switch_on_ship_change)?;
        map.serialize_entry("dashboards", &self.dashboards)?;
        map.end()
    }
}

pub fn generic_board(dash: Dashboard) -> Board {
    Board {
        id: GENERIC_ID.into(),
        name: "Generic".into(),
        ship: None,
        theme: dash.theme,
        cell: dash.cell,
        tabs: dash.tabs,
    }
}

/// The `from` a new dashboard names to start from the layout that ships, not a saved dashboard.
pub const DEFAULT_LAYOUT_SOURCE: &str = "default-layout";

pub fn starter_file() -> DashFile {
    super::boards::default_layout().clone()
}

/// Built-in themes that stand for a manufacturer: a new ship dashboard starts in its maker's.
pub const MANUFACTURER_THEMES: &[(&str, &str, &str)] = &[
    ("DRAK", "Drake Interplanetary", "drake"),
    ("RSI", "Roberts Space Industries", "rsi"),
];

/// The manufacturer's theme, by its name or the class name's code.
pub fn manufacturer_theme(ship: &ShipRef) -> Option<&'static str> {
    let code = ship
        .class_name
        .as_deref()
        .and_then(|c| c.split_once('_'))
        .map(|(code, _)| code);
    MANUFACTURER_THEMES
        .iter()
        .find(|(c, name, _)| {
            ship.manufacturer.eq_ignore_ascii_case(name) || code.is_some_and(|k| k == *c)
        })
        .map(|(_, _, theme)| *theme)
}
