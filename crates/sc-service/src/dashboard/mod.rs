//! Dashboards: tabs of widgets on a grid of at least 24 columns, the store that keeps them, and the
//! values model the dashboard page draws from.

mod boards;
pub mod migrate;
mod model;
mod store;
pub mod themes;
mod validate;
mod values;

pub use boards::{FileRead, check_ship, free_id, read_file, slug};
pub use model::{
    ATC_ACTIONS, Bezel, BezelBind, BezelButton, Bind, BindKind, Board, CELLS, COLUMNS,
    DEFAULT_CELL, DEFAULT_LAYOUT_SOURCE, DashFile, Dashboard, FILE_KIND,
    FILE_LOOK_FILE_SCHEMA_VERSION, FILE_LOOK_SCHEMA_VERSION, FILE_SCHEMA_VERSION, GENERIC_ID,
    KindDef, KindTable, LEVER_SIZE, LOOK_ACTIONS, LOOK_ONLY_FOR, LOOK_VALUES, LookActions,
    LookOnlyFor, LookValues, MANUFACTURER_THEMES, MAX_BEZEL_BUTTONS, MAX_BOARDS, MAX_BUTTON_INDEX,
    MAX_CLASS_NAME, MAX_COLUMNS, MAX_DISPLAY_LABEL, MAX_GAMEPAD_ID, MAX_LABEL, MAX_ROWS,
    MAX_SHIP_TEXT, MAX_TABS, MAX_WIDGETS, MIN_ROWS, Mode, OnOff, Placement, SCHEMA_VERSION,
    ShipRef, Size, Tab, WIDE_FILE_SCHEMA_VERSION, WIDE_SCHEMA_VERSION, WIDGET_FILE_SCHEMA_VERSION,
    WIDGET_KIND, WIDGET_KINDS, WIDGET_SCHEMA_VERSION, Widget, fitted_rows, kind_def, lamp_values,
    look_actions, look_only_for, look_values, manufacturer_theme, schema_version, starter,
    starter_file, starter_tab,
};
pub use store::{
    BoardChange, BoardInfo, BoardList, Change, DashboardStore, bak_path, versioned_bak_path,
};
pub use themes::{
    BAR_STYLES, BASES, COLOR_TOKENS, Colors, DEFAULT_THEME, FONT_ROLES, INPUT_FALLBACKS,
    MAX_THEME_NAME, MAX_USER_THEMES, MEANINGS, THEME_SCHEMA_VERSION, Theme, ThemeChange,
    ThemeFiles, ThemeStore, built_in_css, built_in_theme, built_in_themes, check_theme,
    check_theme_name, contrast, is_built_in, is_hex_color, theme_css,
};
pub use validate::{
    BezelCheck, ImportSummary, Known, NumberOptions, PlacementCheck, TabCheck, WidgetCheck,
    check_bezel, check_cell, check_name, check_placement, check_tab, check_theme_ref, check_widget,
    export_file, is_plain, read_dashboard, read_dashboard_as,
};
pub use values::{LampState, build_values, build_values_with};

#[cfg(test)]
mod boards_tests;
#[cfg(test)]
mod file_look_tests;
#[cfg(test)]
mod grid_tests;
#[cfg(test)]
mod migrate_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod theme_tests;
