//! Dashboard themes. A theme is colour tokens, its font faces and sizes, plus a few fixed choices
//! (bar style, leading zeros) on a base: the built-in it comes from, whose shapes, title style,
//! chevrons and widget skins the page draws from its own CSS and SVG. Skins ship with the app only.
//!
//! The fonts are the theme's JSON: `faces` names font families (each a list of family names),
//! `fonts` gives each font role (`text`, `ui`, and any a look's text box names) one of those
//! faces, and `sizes` the default text sizes per role at each cell size. A theme that leaves any
//! out takes its base's built-in ones.
//!
//! Users make a theme by duplicating one and editing its colours and choices. Those are kept in
//! themes.json in the settings folder, never in the dashboard file, so an imported dashboard can
//! name a theme but never define one. Every colour is a plain hex colour, every choice a name
//! from a fixed set, every family name plain letters, digits, spaces, `-` and `_`, and every size
//! a whole number, so no value can become CSS of its own.
//!
//! The built-ins are JSON files (pages/themes, shipped beside the exe as `shipped/themes/`), and a
//! player may add a theme as a file of their own (`themes/<id>.json` in the settings folder). Both
//! are read with the catalog, so Reload files shows an edit on every open page.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};
use serde_json::{Value, json};
use tokio::sync::watch;

use sc_core::catalog;
use sc_core::js;
use sc_core::shipped::{self, Fallback, Files, StoodIn};

use crate::json::{js_keys, js_string, to_pretty_text};
use crate::pages::PUBLIC;
use crate::widgets::LoadError;

pub const THEME_SCHEMA_VERSION: u32 = 1;
pub const MAX_USER_THEMES: usize = 20;
/// In UTF-16 code units, as the page counts `length`.
pub const MAX_THEME_NAME: usize = 40;
pub const DEFAULT_THEME: &str = "rsi";

/// The colour tokens every theme sets, as CSS custom properties (`--bg` and so on).
#[rustfmt::skip]
pub const COLOR_TOKENS: &[&str] = &[
    "bg", "panel", "panel-2", "line", "fg", "dim", "faint", "value", "accent", "select", "select-fg",
    "title-bg", "title-fg", "bar", "ok", "warn", "bad", "off",
    "lamp-off-bg", "lamp-off-fg", "lamp-nominal-bg", "lamp-nominal-fg", "lamp-on-bg", "lamp-on-fg",
    "lamp-minor-bg", "lamp-minor-fg", "lamp-major-bg", "lamp-major-fg",
    "input-bg", "input-fg", "input-border", "input-placeholder", "input-focus",
];
/// Text fields, lists and their option lists. A theme saved before these existed takes them
/// from its own colours, so it still loads.
pub const INPUT_FALLBACKS: &[(&str, &str)] = &[
    ("input-bg", "bg"),
    ("input-fg", "fg"),
    ("input-border", "line"),
    ("input-placeholder", "dim"),
    ("input-focus", "accent"),
];
/// What a key, tile, lamp or mode shows for each state, as a fixed pair of colour tokens
/// (background, text) and the least contrast the built-ins keep between them. The maker theme sets
/// the hues; it never moves a meaning to another pair. The page names each pair `--m-<meaning>-bg`
/// and `--m-<meaning>-fg`, and adds a second sign besides colour (edge bar, hatch, glyph, pulse,
/// dashed border). No data is meant to recede: its strip carries the words.
#[rustfmt::skip]
pub const MEANINGS: &[(&str, &str, &str, f64)] = &[
    ("on", "lamp-on-bg", "lamp-on-fg", 4.5),
    // Off must read at a glance (7:1); no fill and no edge bar keep it apart from On.
    ("off", "lamp-off-bg", "lamp-off-fg", 7.0),
    ("sel", "select", "select-fg", 4.5),
    ("arm", "lamp-minor-bg", "lamp-minor-fg", 4.5),
    ("warn", "lamp-minor-bg", "warn", 4.5),
    ("bad", "lamp-major-bg", "lamp-major-fg", 4.5),
    ("nd", "panel", "faint", 3.0),
];
/// The bases: each fixes the shapes, title style, chevrons and widget skins.
pub const BASES: &[&str] = &["rsi", "drake"];
pub const BAR_STYLES: &[&str] = &["segmented", "solid"];
/// The roles every theme gives a face: the page's drawn text, and its panes and controls.
pub const FONT_ROLES: &[&str] = &["text", "ui"];
/// The cell sizes the page draws at, and the text sizes a theme gives at each.
pub const SIZE_STEPS: &[&str] = &["48", "64", "72"];
pub const SIZE_ROLES: &[&str] = &["label", "small", "value", "big"];
/// Font stacks by face id.
pub type Faces = BTreeMap<String, Vec<String>>;
/// Face ids by font role.
pub type Fonts = BTreeMap<String, String>;
/// Text sizes in px by cell size, then by size role.
pub type Sizes = BTreeMap<String, BTreeMap<String, u32>>;

const MAX_FACES: usize = 8;
const MAX_FAMILIES: usize = 8;
const MAX_ROLES: usize = 16;
const TEXT_SIZE: (u64, u64) = (6, 96);
/// CSS's generic families, written bare; every other family name is quoted.
const GENERIC_FAMILIES: &[&str] = &[
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "ui-serif",
    "ui-sans-serif",
    "ui-monospace",
];

const FIELDS: &[&str] = &[
    "id",
    "name",
    "base",
    "colors",
    "bars",
    "leadingZeros",
    "faces",
    "fonts",
    "sizes",
    // Before faces: one of condensed, mono or sans, the base's face of that name.
    "font",
];

/// Colours in [`COLOR_TOKENS`] order, each a lower-case hex colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colors(Vec<String>);

impl Colors {
    pub fn get(&self, token: &str) -> Option<&str> {
        let i = COLOR_TOKENS.iter().position(|t| *t == token)?;
        self.0.get(i).map(String::as_str)
    }
}

impl Serialize for Colors {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.0.len()))?;
        for (token, color) in COLOR_TOKENS.iter().zip(&self.0) {
            map.serialize_entry(token, color)?;
        }
        map.end()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    pub id: String,
    pub name: String,
    /// One of [`BASES`].
    pub base: &'static str,
    pub colors: Colors,
    /// One of [`BAR_STYLES`].
    pub bars: &'static str,
    /// Numbers padded with dimmed zeros (`0042`), as on the RSI screens.
    pub leading_zeros: bool,
    /// Font families by face id, each a list of family names in order.
    pub faces: Faces,
    /// The face of each font role.
    pub fonts: Fonts,
    /// Text sizes in px by cell size, then by role.
    pub sizes: Sizes,
}

impl Theme {
    /// A role's families as CSS; a role the theme does not name is drawn in its text face.
    pub fn family_css(&self, role: &str) -> String {
        let face = self.fonts.get(role).or_else(|| self.fonts.get("text"));
        face.and_then(|f| self.faces.get(f))
            .map(|families| {
                families
                    .iter()
                    .map(|f| {
                        if GENERIC_FAMILIES.contains(&f.as_str()) {
                            f.clone()
                        } else {
                            format!("\"{f}\"")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
    }
}

/// The folder of theme files, under `shipped/` beside the exe and in the settings folder.
pub const THEMES_DIR: &str = "themes";
pub const MAX_THEME_FILE_BYTES: u64 = 64 * 1024;
/// The format a theme file says it is, when it says.
pub const THEME_FILE_FORMAT: u64 = 1;
/// The ids the app gives the themes made in it; a file theme takes another.
const MADE_PREFIX: &str = "theme-";

/// The themes read from files with the catalog, so one Reload swaps them with everything else:
/// the shipped ones (RSI and Drake, each from `shipped/themes/` beside the exe, else the copy
/// built in) and the player's own `themes/<id>.json`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThemeFiles {
    /// By file name: the default theme first, then in name order.
    pub shipped: Vec<(String, Theme)>,
    /// By file, as "themes/<id>.json".
    pub player: Vec<(String, Theme)>,
    /// The ids of the player's files that do not read and have no last good version: a
    /// dashboard naming one keeps the name until the file is fixed.
    pub unread: Vec<String>,
    shipped_files: Arc<Files>,
}

impl ThemeFiles {
    pub fn player_theme(&self, id: &str) -> Option<(&str, &Theme)> {
        self.player
            .iter()
            .find(|(_, t)| t.id == id)
            .map(|(f, t)| (f.as_str(), t))
    }
}

/// The theme files built into the exe, as (name, bytes).
fn embedded_files() -> Vec<(String, &'static [u8])> {
    PUBLIC
        .get_dir(THEMES_DIR)
        .into_iter()
        .flat_map(|d| d.files())
        .filter_map(|f| {
            let name = f.path().file_name()?.to_str()?;
            name.ends_with(".json")
                .then(|| (name.to_owned(), f.contents()))
        })
        .collect()
}

/// A theme file: a theme as themes.json keeps one, with an optional `"format": 1`. `refused`
/// names the ids it may not take.
fn theme_of(
    bytes: &[u8],
    refused: &dyn Fn(&str) -> Option<String>,
    base_of: &dyn Fn(&str) -> Option<Theme>,
) -> Result<Theme, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "is not UTF-8 text".to_owned())?;
    let mut raw: Value = serde_json::from_str(text).map_err(|e| format!("is not JSON: {e}"))?;
    if let Some(obj) = raw.as_object_mut()
        && let Some(format) = obj.remove("format")
        && format.as_u64() != Some(THEME_FILE_FORMAT)
    {
        return Err(format!("format must be {THEME_FILE_FORMAT}"));
    }
    checked(&raw, refused, base_of).map_err(|problems| problems.join("; "))
}

/// The shipped theme files in `shipped_dir` and the player's in `settings`, checked; a shipped
/// file that does not read keeps the version it had in `last`, else its built-in copy, and is
/// listed in `fallbacks`. A player's file that does not read keeps its last good version where it
/// had one; either way it is listed in `errors`.
pub fn read_files(
    shipped_dir: Option<&Path>,
    settings: Option<&Path>,
    last: Option<&ThemeFiles>,
    fallbacks: &mut Vec<Fallback>,
    errors: &mut Vec<LoadError>,
) -> ThemeFiles {
    let embedded = embedded_files();
    let files = shipped::json_files(
        shipped_dir,
        THEMES_DIR,
        embedded.clone(),
        last.map(|l| &*l.shipped_files),
        fallbacks,
    );
    let mut shipped: Vec<(String, Theme)> = Vec::new();
    let taken = |shipped: &[(String, Theme)], id: &str| {
        shipped.iter().find(|(_, t)| t.id == id).map(|(f, _)| {
            format!(
                "{} is also the id of shipped/{THEMES_DIR}/{f}",
                quote_str(id)
            )
        })
    };
    for (name, bytes) in files.iter() {
        let base_of = |id: &str| {
            shipped
                .iter()
                .find(|(_, t)| t.id == id)
                .map(|(_, t)| t.clone())
        };
        let read = theme_of(bytes, &|id| taken(&shipped, id), &base_of).or_else(|reason| {
            let last_good = last
                .and_then(|l| l.shipped.iter().find(|(n, _)| n == name))
                .map(|(_, t)| (t.clone(), StoodIn::LastGood));
            let built_in = || {
                let (_, bytes) = embedded.iter().find(|(n, _)| n == name)?;
                let theme = theme_of(bytes, &|id| taken(&shipped, id), &base_of).ok()?;
                Some((theme, StoodIn::BuiltIn))
            };
            let kept = last_good.or_else(built_in);
            fallbacks.push(Fallback {
                file: format!("shipped/{THEMES_DIR}/{name}"),
                place: String::new(),
                reason: format!("does not read: {reason}"),
                stood_in: kept.as_ref().map_or(StoodIn::BuiltIn, |(_, s)| *s),
            });
            kept.map(|(t, _)| t).ok_or(())
        });
        if let Ok(theme) = read {
            shipped.push((name.clone(), theme));
        }
    }
    shipped.sort_by_key(|(name, t)| (t.id != DEFAULT_THEME, name.clone()));
    assert!(
        shipped.iter().any(|(_, t)| t.id == DEFAULT_THEME),
        "the built-in {DEFAULT_THEME} theme reads"
    );
    let mut out = ThemeFiles {
        shipped,
        player: Vec::new(),
        unread: Vec::new(),
        shipped_files: Arc::new(files),
    };
    if let Some(dir) = settings.map(|s| s.join(THEMES_DIR)) {
        read_player(&dir, last, &mut out, errors);
    }
    out
}

/// The player's format 3 themes.json, as the format 3 load merged it: each of the player's
/// themes, with the faces its fonts name taken from the shared font list (the shipped list and
/// the player's own). A shipped id was refused by that load; one taken by a theme file here is
/// refused too. A font a role names that is not in the list is left to the theme's base, and
/// named.
pub fn add_format3(
    out: &mut ThemeFiles,
    layers: &crate::widgets::format3::Layers,
    errors: &mut Vec<LoadError>,
) {
    use crate::widgets::Source;
    use crate::widgets::format3::THEMES_FILE;

    let families = |id: &str| -> Option<Vec<String>> {
        let stack = layers.fonts.get(id)?.json.get("family")?.as_str()?;
        let names: Vec<String> = stack
            .split(',')
            .map(|f| f.trim().trim_matches(|c| c == '\'' || c == '"').to_owned())
            .filter(|f| !f.is_empty())
            .collect();
        (!names.is_empty()).then_some(names)
    };
    let mut refuse = |key: &str, reason: String| {
        errors.push(LoadError {
            file: THEMES_FILE.to_owned(),
            key: key.to_owned(),
            reason,
        });
    };
    let player = layers
        .themes
        .values()
        .filter(|t| t.source == Source::Player);
    for t in player {
        let key = format!("themes.{}", t.id);
        let Some(obj) = t.json.as_object() else {
            refuse(&key, "a theme is an object".into());
            continue;
        };
        let mut raw = serde_json::Map::new();
        raw.insert("id".into(), Value::from(t.id.clone()));
        for k in ["name", "base", "bars", "leadingZeros", "sizes"] {
            if let Some(v) = obj.get(k) {
                raw.insert(k.into(), v.clone());
            }
        }
        if let Some(c) = obj.get("colours") {
            raw.insert("colors".into(), c.clone());
        }
        let mut faces = serde_json::Map::new();
        let mut fonts = serde_json::Map::new();
        for (role, font) in obj
            .get("fonts")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let Some(id) = font.as_str() else { continue };
            match families(id) {
                Some(f) => {
                    faces.insert(id.to_owned(), json!(f));
                    fonts.insert(role.clone(), Value::from(id));
                }
                None => refuse(
                    &format!("{key}.fonts.{role}"),
                    format!(
                        "{} is not in the font list; the base theme's font is used",
                        quote_str(id)
                    ),
                ),
            }
        }
        if !fonts.is_empty() {
            raw.insert("faces".into(), Value::Object(faces));
            raw.insert("fonts".into(), Value::Object(fonts));
        }
        let shipped = &out.shipped;
        let taken = |id: &str| {
            shipped
                .iter()
                .find(|(_, s)| s.id == id)
                .map(|_| {
                    format!(
                        "{} is a built-in theme; give yours its own id",
                        quote_str(id)
                    )
                })
                .or_else(|| {
                    out.player
                        .iter()
                        .find(|(_, p)| p.id == id)
                        .map(|(f, _)| format!("{} is also the id of {f}", quote_str(id)))
                })
        };
        let base_of = |id: &str| {
            shipped
                .iter()
                .find(|(_, s)| s.id == id)
                .map(|(_, s)| s.clone())
        };
        match checked(&Value::Object(raw), &taken, &base_of) {
            Ok(theme) if out.player.len() < MAX_USER_THEMES => {
                out.player.push((THEMES_FILE.to_owned(), theme));
            }
            Ok(_) => refuse(
                &key,
                format!("more than {MAX_USER_THEMES} theme files; this one is left out"),
            ),
            Err(problems) => refuse(&key, problems.join("; ")),
        }
    }
}

fn read_player(
    dir: &Path,
    last: Option<&ThemeFiles>,
    out: &mut ThemeFiles,
    errors: &mut Vec<LoadError>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    for name in names {
        let file = format!("{THEMES_DIR}/{name}");
        let mut refuse = |reason: String| {
            errors.push(LoadError {
                file: file.clone(),
                key: String::new(),
                reason,
            })
        };
        let id = name.trim_end_matches(".json");
        if !is_theme_id(id) || id.starts_with(MADE_PREFIX) {
            refuse(format!(
                "a theme file is named for its id: 1 to 40 lower-case letters, digits, - or _, not starting {MADE_PREFIX:?} (the themes made in Hardpoint)"
            ));
            continue;
        }
        if out.player.len() == MAX_USER_THEMES {
            refuse(format!(
                "more than {MAX_USER_THEMES} theme files; this one is left out"
            ));
            continue;
        }
        let shipped = &out.shipped;
        let refused = |theme_id: &str| {
            if theme_id != id {
                Some(format!("the id must be the file's name, {}", quote_str(id)))
            } else if shipped.iter().any(|(_, t)| t.id == theme_id) {
                Some(format!(
                    "{} is a built-in theme; give yours its own id",
                    quote_str(id)
                ))
            } else {
                None
            }
        };
        let base_of = |id: &str| {
            shipped
                .iter()
                .find(|(_, t)| t.id == id)
                .map(|(_, t)| t.clone())
        };
        let read =
            read_plain(&dir.join(&name)).and_then(|bytes| theme_of(&bytes, &refused, &base_of));
        match read {
            Ok(theme) => out.player.push((file, theme)),
            Err(reason) => match last.and_then(|l| l.player.iter().find(|(f, _)| *f == file)) {
                Some(kept) => {
                    refuse(format!("{reason}; {}", StoodIn::LastGood.words()));
                    out.player.push(kept.clone());
                }
                None => {
                    refuse(reason);
                    if !out.shipped.iter().any(|(_, t)| t.id == id) {
                        out.unread.push(id.to_owned());
                    }
                }
            },
        }
    }
}

/// A plain file (not a link) under [`MAX_THEME_FILE_BYTES`].
fn read_plain(path: &Path) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("cannot be read: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("is not a plain file; links are not followed".into());
    }
    match shipped::read(path)? {
        Some(bytes) if bytes.len() as u64 <= MAX_THEME_FILE_BYTES => Ok(bytes),
        Some(_) => Err(format!(
            "is larger than {} KiB",
            MAX_THEME_FILE_BYTES / 1024
        )),
        None => Err("is not there".into()),
    }
}

/// Until a library has read the files.
static FIRST: LazyLock<Arc<ThemeFiles>> = LazyLock::new(|| {
    Arc::new(read_files(
        shipped::folder(),
        None,
        None,
        &mut Vec::new(),
        &mut Vec::new(),
    ))
});

/// The theme files read with the catalog in use.
pub fn theme_files() -> Arc<ThemeFiles> {
    match crate::widgets::loaded_of(&catalog::current()) {
        Some(loaded) => Arc::clone(&loaded.themes),
        None => Arc::clone(&FIRST),
    }
}

/// RSI (Galaxy MFDs): dark slate panels, white condensed capitals, orange for selected, yellow
/// edge accents, white segmented bars, dimmed leading zeros, a teal On so a lit key reads as lit,
/// not as safe. Drake (Corsair): a monochrome amber CRT, monospaced wide capitals, a pale-yellow
/// title bar with dark text, orange values. The On, Off and no data colours of both are tuned
/// for contrast only (see [`MEANINGS`]). The default first.
pub fn built_in_themes() -> Vec<Theme> {
    theme_files()
        .shipped
        .iter()
        .map(|(_, t)| t.clone())
        .collect()
}

pub fn built_in_theme(id: &str) -> Option<Theme> {
    theme_files()
        .shipped
        .iter()
        .find(|(_, t)| t.id == id)
        .map(|(_, t)| t.clone())
}

pub fn is_built_in(id: &str) -> bool {
    theme_files().shipped.iter().any(|(_, t)| t.id == id)
}

/// The CSS for one theme's colours. Only ever called on a built-in or a theme that passed
/// [`check_theme`]: the id is `[a-z0-9_-]` and every colour plain hex.
pub fn theme_css(t: &Theme) -> String {
    let mut tokens: Vec<String> = COLOR_TOKENS
        .iter()
        .zip(&t.colors.0)
        .map(|(k, v)| format!("--{k}: {v};"))
        .collect();
    tokens.push(format!("--font: {};", t.family_css("text")));
    for role in t.fonts.keys() {
        tokens.push(format!("--font-{role}: {};", t.family_css(role)));
    }
    for (step, sizes) in &t.sizes {
        for (role, px) in sizes {
            tokens.push(format!("--fs-{role}-{step}: {px}px;"));
        }
    }
    format!("[data-theme=\"{}\"] {{ {} }}", t.id, tokens.join(" "))
}

/// Every built-in's CSS, one rule a line, as the dashboard page gets it.
pub fn built_in_css() -> String {
    built_in_themes()
        .iter()
        .map(theme_css)
        .collect::<Vec<_>>()
        .join("\n    ")
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`, and nothing else: no names, functions, `url()` or `;`.
pub fn is_hex_color(s: &str) -> bool {
    s.strip_prefix('#').is_some_and(|hex| {
        matches!(hex.len(), 3 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// `/^[a-z0-9_-]{1,40}$/`, as tab and widget ids.
pub fn is_theme_id(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn quote(v: Option<&Value>) -> String {
    quote_str(&js_string(v))
}

fn quote_str(s: &str) -> String {
    serde_json::to_string(&js::utf16_prefix(s, 60)).expect("a string serializes")
}

fn is_plain(s: &str) -> bool {
    !s.chars().any(|c| c == '<' || c == '>' || c.is_control())
}

fn one_of(v: Option<&Value>, set: &'static [&'static str]) -> Option<&'static str> {
    let s = v?.as_str()?;
    set.iter().find(|x| **x == s).copied()
}

pub fn check_theme_name(name: Option<&Value>) -> Vec<String> {
    match name.and_then(Value::as_str) {
        Some(s) if !js::trim(s).is_empty() && js::utf16_len(s) <= MAX_THEME_NAME => {
            if is_plain(s) {
                vec![]
            } else {
                vec!["the theme name must be plain text (no < or >)".to_owned()]
            }
        }
        _ => vec![format!(
            "the theme name must be 1 to {MAX_THEME_NAME} characters"
        )],
    }
}

/// Rebuild a user theme from known fields only; any problem refuses it.
pub fn check_theme(raw: &Value) -> Result<Theme, Vec<String>> {
    checked(
        raw,
        &|id| {
            is_built_in(id).then(|| {
                format!(
                    "{} is a built-in theme and cannot be changed",
                    quote_str(id)
                )
            })
        },
        &built_in_theme,
    )
}

/// A face id or font role: lower-case letters, digits or `-`, starting with a letter.
fn is_font_name(s: &str) -> bool {
    crate::widgets::text_boxes::is_font_role(s)
}

/// A font family's name: 1 to 60 letters, digits, spaces, `-` or `_`.
fn is_family(s: &str) -> bool {
    (1..=60).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-' || b == b'_')
        && !s.trim().is_empty()
}

/// The theme's faces, roles and sizes: its own over its base's built-in ones. `legacy` is the
/// `font` a theme saved before faces names: every role on the base's text face takes it.
fn fonts_of(
    obj: &serde_json::Map<String, Value>,
    inherited: Option<&Theme>,
    problems: &mut Vec<String>,
) -> Option<(Faces, Fonts, Sizes)> {
    let mut faces = inherited.map(|t| t.faces.clone()).unwrap_or_default();
    let mut fonts = inherited.map(|t| t.fonts.clone()).unwrap_or_default();
    let mut sizes = inherited.map(|t| t.sizes.clone()).unwrap_or_default();
    let before = problems.len();
    match obj.get("faces") {
        None => {}
        Some(Value::Object(map)) if map.len() <= MAX_FACES => {
            for (id, list) in map {
                let families: Option<Vec<String>> = list.as_array().and_then(|a| {
                    (1..=MAX_FAMILIES).contains(&a.len()).then_some(())?;
                    a.iter()
                        .map(|f| f.as_str().filter(|f| is_family(f)).map(str::to_owned))
                        .collect()
                });
                match families {
                    Some(f) if is_font_name(id) => {
                        faces.insert(id.clone(), f);
                    }
                    _ => problems.push(format!(
                        "face {} must be a list of 1 to {MAX_FAMILIES} font family names (letters, digits, spaces, - or _), under a name of lower-case letters, digits or -",
                        quote_str(id)
                    )),
                }
            }
        }
        Some(_) => problems.push(format!(
            "faces must be an object of at most {MAX_FACES} faces"
        )),
    }
    if faces.len() > MAX_FACES {
        problems.push(format!("a theme has at most {MAX_FACES} faces"));
    }
    match (obj.get("fonts"), obj.get("font").and_then(Value::as_str)) {
        (Some(Value::Object(map)), _) => {
            for (role, face) in map {
                match face.as_str() {
                    Some(f) if is_font_name(role) => {
                        fonts.insert(role.clone(), f.to_owned());
                    }
                    _ => problems.push(format!("font role {} must name a face", quote_str(role))),
                }
            }
        }
        (Some(_), _) => problems.push("fonts must be an object of role: face".to_owned()),
        (None, Some(legacy)) => {
            let old = fonts.get("text").cloned();
            for face in fonts.values_mut() {
                if Some(&*face) == old.as_ref() {
                    *face = legacy.to_owned();
                }
            }
            fonts
                .entry("text".into())
                .or_insert_with(|| legacy.to_owned());
        }
        (None, None) => {}
    }
    if fonts.len() > MAX_ROLES {
        problems.push(format!("a theme has at most {MAX_ROLES} font roles"));
    }
    for role in FONT_ROLES {
        if !fonts.contains_key(*role) {
            problems.push(format!("font role {role} is missing"));
        }
    }
    for (role, face) in &fonts {
        if !faces.contains_key(face) {
            problems.push(format!(
                "font role {role} names {}, which is not one of its faces",
                quote_str(face)
            ));
        }
    }
    match obj.get("sizes") {
        None => {}
        Some(Value::Object(map)) => {
            for (step, table) in map {
                if !SIZE_STEPS.contains(&step.as_str()) {
                    problems.push(format!(
                        "sizes {} is not a cell size; they are {}",
                        quote_str(step),
                        SIZE_STEPS.join(", ")
                    ));
                    continue;
                }
                let got: Option<BTreeMap<String, u32>> = table.as_object().and_then(|t| {
                    (t.len() == SIZE_ROLES.len()).then_some(())?;
                    SIZE_ROLES
                        .iter()
                        .map(|r| {
                            let px = t
                                .get(*r)?
                                .as_u64()
                                .filter(|px| (TEXT_SIZE.0..=TEXT_SIZE.1).contains(px))?;
                            Some(((*r).to_owned(), u32::try_from(px).ok()?))
                        })
                        .collect()
                });
                match got {
                    Some(t) => {
                        sizes.insert(step.clone(), t);
                    }
                    None => problems.push(format!(
                        "sizes {step} must give {} each a whole number of px, {} to {}",
                        SIZE_ROLES.join(", "),
                        TEXT_SIZE.0,
                        TEXT_SIZE.1
                    )),
                }
            }
        }
        Some(_) => problems.push("sizes must be an object of cell size: sizes".to_owned()),
    }
    for step in SIZE_STEPS {
        if !sizes.contains_key(*step) {
            problems.push(format!("sizes {step} is missing"));
        }
    }
    (problems.len() == before).then_some((faces, fonts, sizes))
}

/// A theme from known fields only; `refused` says why an id may not be used, and `base_of`
/// gives the built-in a theme on that base takes what it leaves out from (none for a built-in
/// itself, which gives all).
fn checked(
    raw: &Value,
    refused: &dyn Fn(&str) -> Option<String>,
    base_of: &dyn Fn(&str) -> Option<Theme>,
) -> Result<Theme, Vec<String>> {
    let Some(obj) = raw.as_object() else {
        return Err(vec!["it is not a theme".to_owned()]);
    };
    let mut problems: Vec<String> = js_keys(obj)
        .into_iter()
        .filter(|k| !FIELDS.contains(k))
        .map(|k| format!("field {} is not allowed", quote_str(k)))
        .collect();
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| is_theme_id(id));
    match id {
        None => problems
            .push("the theme id must be 1 to 40 lower-case letters, digits, - or _".to_owned()),
        Some(id) => problems.extend(refused(id)),
    }
    problems.extend(check_theme_name(obj.get("name")));
    let base = one_of(obj.get("base"), BASES);
    if base.is_none() {
        problems.push(format!("the base must be one of {}", BASES.join(", ")));
    }
    let bars = one_of(obj.get("bars"), BAR_STYLES);
    if bars.is_none() {
        problems.push(format!("bars must be one of {}", BAR_STYLES.join(", ")));
    }
    let inherited = base.filter(|b| id != Some(*b)).and_then(base_of);
    let fonts = fonts_of(obj, inherited.as_ref(), &mut problems);
    let leading_zeros = obj.get("leadingZeros").and_then(Value::as_bool);
    if leading_zeros.is_none() {
        problems.push("leading zeros must be true or false".to_owned());
    }
    let mut colors = Vec::with_capacity(COLOR_TOKENS.len());
    match obj.get("colors").and_then(Value::as_object) {
        None => problems.push("it has no colours".to_owned()),
        Some(map) => {
            problems.extend(
                js_keys(map)
                    .into_iter()
                    .filter(|k| !COLOR_TOKENS.contains(k))
                    .map(|k| format!("colour {} is not a theme colour", quote_str(k))),
            );
            for token in COLOR_TOKENS {
                let fallback = INPUT_FALLBACKS
                    .iter()
                    .find(|(t, _)| t == token)
                    .and_then(|(_, from)| COLOR_TOKENS.iter().position(|t| t == from))
                    .and_then(|i| colors.get(i).cloned());
                match map.get(*token) {
                    None if fallback.is_some() => colors.extend(fallback),
                    None => problems.push(format!("colour {token} is missing")),
                    Some(Value::String(c)) if is_hex_color(c) => {
                        colors.push(c.to_ascii_lowercase())
                    }
                    Some(v) => problems.push(format!(
                        "colour {token} must be #rgb, #rrggbb or #rrggbbaa, not {}",
                        quote(Some(v))
                    )),
                }
            }
        }
    }
    match (id, base, bars, fonts, leading_zeros) {
        (Some(id), Some(base), Some(bars), Some((faces, fonts, sizes)), Some(leading_zeros))
            if problems.is_empty() =>
        {
            Ok(Theme {
                id: id.to_owned(),
                name: js::trim(obj.get("name").and_then(Value::as_str).unwrap_or_default())
                    .to_owned(),
                base,
                colors: Colors(colors),
                bars,
                leading_zeros,
                faces,
                fonts,
                sizes,
            })
        }
        _ => Err(problems),
    }
}

/// What a theme change answers: the reasons it was refused, and the theme it made or changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThemeChange {
    pub problems: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
}

impl ThemeChange {
    fn refused(problem: impl Into<String>) -> Self {
        Self {
            problems: vec![problem.into()],
            theme: None,
        }
    }

    fn done(theme: Option<Theme>) -> Self {
        Self {
            problems: vec![],
            theme,
        }
    }
}

/// The user's own themes, kept as themes.json in the settings folder. Changes are made in memory
/// first; an `Err` means only the file write failed.
#[derive(Debug)]
pub struct ThemeStore {
    themes: Mutex<Vec<Theme>>,
    file: Option<PathBuf>,
    changes: watch::Sender<u64>,
}

impl Default for ThemeStore {
    fn default() -> Self {
        Self::new(None)
    }
}

impl ThemeStore {
    /// Kept in `file` when given, in memory only otherwise.
    pub fn new(file: Option<PathBuf>) -> Self {
        let themes = file.as_deref().map(load).unwrap_or_default();
        Self {
            themes: Mutex::new(themes),
            file,
            changes: watch::Sender::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Theme>> {
        self.themes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes after every commit.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    pub fn user(&self) -> Vec<Theme> {
        self.lock().clone()
    }

    /// Every theme name a dashboard may use: the built-ins, the user's and the theme files',
    /// those that do not read too.
    pub fn ids(&self) -> HashSet<String> {
        let files = theme_files();
        files
            .shipped
            .iter()
            .chain(&files.player)
            .map(|(_, t)| t.id.clone())
            .chain(files.unread.iter().cloned())
            .chain(self.lock().iter().map(|t| t.id.clone()))
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<Theme> {
        built_in_theme(id)
            .or_else(|| self.lock().iter().find(|t| t.id == id).cloned())
            .or_else(|| theme_files().player_theme(id).map(|(_, t)| t.clone()))
    }

    /// The theme a tab is drawn in: its own, else the dashboard's, else RSI. A name that is not
    /// known (a removed theme) is passed over. The page draws by the same rule.
    pub fn resolve(&self, tab: Option<&str>, dashboard: Option<&str>) -> Theme {
        tab.and_then(|id| self.get(id))
            .or_else(|| dashboard.and_then(|id| self.get(id)))
            .or_else(|| built_in_theme(DEFAULT_THEME))
            .expect("the default theme is always read")
    }

    /// What the dashboard page needs to list, draw and edit themes.
    pub fn model(&self) -> Value {
        let files = theme_files();
        let from_files: Vec<Value> = files
            .player
            .iter()
            .map(|(file, t)| {
                let mut v = crate::json::to_js_value(t);
                v["file"] = Value::from(file.clone());
                v
            })
            .collect();
        json!({
            "builtIn": built_in_themes(),
            "user": self.user(),
            "files": from_files,
            "unread": files.unread,
            "defaultTheme": DEFAULT_THEME,
            "colorTokens": COLOR_TOKENS,
            "bases": BASES,
            "fontRoles": FONT_ROLES,
            "bars": BAR_STYLES,
            "limits": { "themes": MAX_USER_THEMES, "name": MAX_THEME_NAME },
        })
    }

    /// Change an existing user theme: its colours, choices or name. The base stays the one it
    /// was made from.
    pub fn save(&self, raw: &Value) -> io::Result<ThemeChange> {
        let theme = match check_theme(raw) {
            Ok(theme) => theme,
            Err(problems) => {
                return Ok(ThemeChange {
                    problems,
                    theme: None,
                });
            }
        };
        if let Some(refused) = from_file(&theme.id) {
            return Ok(ThemeChange::refused(refused));
        }
        let mut themes = self.lock();
        let Some(i) = themes.iter().position(|t| t.id == theme.id) else {
            return Ok(ThemeChange::refused(format!(
                "No theme {}; duplicate one to make a new theme",
                quote_str(&theme.id)
            )));
        };
        if themes[i].base != theme.base {
            return Ok(ThemeChange::refused(
                "The base cannot be changed; duplicate the other built-in instead",
            ));
        }
        if let Some(clash) = name_taken(&themes, &theme.name, Some(&theme.id)) {
            return Ok(ThemeChange::refused(clash));
        }
        themes[i] = theme.clone();
        self.commit(themes)?;
        Ok(ThemeChange::done(Some(theme)))
    }

    /// A new user theme copied from any theme, named "<name> copy" (then "copy 2" and up) unless
    /// a name is given.
    pub fn duplicate(&self, id: &str, name: Option<&Value>) -> io::Result<ThemeChange> {
        let Some(src) = self.get(id) else {
            return Ok(ThemeChange::refused(format!("No theme {}", quote_str(id))));
        };
        let mut themes = self.lock();
        if themes.len() >= MAX_USER_THEMES {
            return Ok(ThemeChange::refused(format!(
                "At most {MAX_USER_THEMES} themes of your own"
            )));
        }
        let given = name
            .and_then(Value::as_str)
            .map(js::trim)
            .filter(|s| !s.is_empty());
        let wanted = match given {
            Some(given) => {
                let problems = check_theme_name(Some(&Value::String(given.to_owned())));
                if !problems.is_empty() {
                    return Ok(ThemeChange {
                        problems,
                        theme: None,
                    });
                }
                if let Some(clash) = name_taken(&themes, given, None) {
                    return Ok(ThemeChange::refused(clash));
                }
                given.to_owned()
            }
            None => {
                let stem = js::utf16_prefix(&src.name, MAX_THEME_NAME - 8);
                let mut wanted = format!("{stem} copy");
                let mut n = 2;
                while name_taken(&themes, &wanted, None).is_some() {
                    wanted = format!("{stem} copy {n}");
                    n += 1;
                }
                wanted
            }
        };
        let mut n = 1;
        while is_built_in(&format!("theme-{n}"))
            || themes.iter().any(|t| t.id == format!("theme-{n}"))
        {
            n += 1;
        }
        let theme = Theme {
            id: format!("theme-{n}"),
            name: wanted,
            ..src
        };
        themes.push(theme.clone());
        self.commit(themes)?;
        Ok(ThemeChange::done(Some(theme)))
    }

    /// Remove a user theme. The caller drops the dashboard's references to it.
    pub fn remove(&self, id: &str) -> io::Result<ThemeChange> {
        if is_built_in(id) {
            return Ok(ThemeChange::refused(format!(
                "{} is a built-in theme and cannot be removed",
                quote_str(id)
            )));
        }
        if let Some(refused) = from_file(id) {
            return Ok(ThemeChange::refused(refused));
        }
        let mut themes = self.lock();
        let Some(i) = themes.iter().position(|t| t.id == id) else {
            return Ok(ThemeChange::refused(format!("No theme {}", quote_str(id))));
        };
        themes.remove(i);
        self.commit(themes)?;
        Ok(ThemeChange::done(None))
    }

    fn commit(&self, themes: MutexGuard<'_, Vec<Theme>>) -> io::Result<()> {
        if let Some(file) = &self.file {
            save(file, &themes)?;
        }
        drop(themes);
        self.changes.send_modify(|n| *n += 1);
        Ok(())
    }
}

/// Why a theme read from a file is not changed here, when `id` is one.
fn from_file(id: &str) -> Option<String> {
    let files = theme_files();
    let (file, theme) = files.player_theme(id)?;
    Some(format!(
        "{} is read from {file}: change the file and press Reload files, or duplicate it",
        quote_str(&theme.name)
    ))
}

/// The clash message when `name` (case-insensitive) is another theme's: built-in, the user's or a
/// file's.
fn name_taken(user: &[Theme], name: &str, except: Option<&str>) -> Option<String> {
    let lower = js::trim(name).to_lowercase();
    let files = theme_files();
    files
        .shipped
        .iter()
        .chain(&files.player)
        .map(|(_, t)| t)
        .chain(user)
        .find(|t| Some(t.id.as_str()) != except && t.name.to_lowercase() == lower)
        .map(|t| format!("A theme is already named {}", quote_str(&t.name)))
}

fn load(file: &Path) -> Vec<Theme> {
    // An unreadable file means no user themes; the next change rewrites it.
    let Some(value) = fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
        return vec![];
    };
    let list = value.get("themes").and_then(Value::as_array);
    let mut out: Vec<Theme> = Vec::new();
    for raw in list.into_iter().flatten().take(MAX_USER_THEMES) {
        match check_theme(raw) {
            Ok(t) if !out.iter().any(|o| o.id == t.id) => out.push(t),
            Ok(_) => tracing::warn!(
                "[themes] {}: left out a theme, its id is used twice",
                file.display()
            ),
            Err(problems) => tracing::warn!(
                "[themes] {}: left out a theme, {}",
                file.display(),
                problems.join("; ")
            ),
        }
    }
    out
}

fn save(file: &Path, themes: &[Theme]) -> io::Result<()> {
    // The same name as the player's format 3 themes.json, which is theirs to write.
    let format3 = fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .is_some_and(|v| v.get("format").and_then(Value::as_u64) == Some(3));
    if format3 {
        return Err(io::Error::other(
            "themes.json is your format 3 themes file; edit it there",
        ));
    }
    if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = OsString::from(file.as_os_str());
    tmp.push(".tmp");
    let doc = json!({ "schemaVersion": THEME_SCHEMA_VERSION, "themes": themes });
    fs::write(&tmp, to_pretty_text(&doc))?;
    fs::rename(&tmp, file)
}

/// WCAG 2 relative luminance of `#rgb` or `#rrggbb` (alpha ignored).
pub fn luminance(hex: &str) -> Option<f64> {
    let h = hex.strip_prefix('#')?;
    let full: String = match h.len() {
        3 | 4 => h.chars().take(3).flat_map(|c| [c, c]).collect(),
        6 | 8 => h[..6].to_owned(),
        _ => return None,
    };
    let channel = |i: usize| -> Option<f64> {
        let v = f64::from(u8::from_str_radix(&full[i..i + 2], 16).ok()?) / 255.0;
        Some(if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        })
    };
    Some(0.2126 * channel(0)? + 0.7152 * channel(2)? + 0.0722 * channel(4)?)
}

/// WCAG 2 contrast ratio of two colours, 1 to 21.
pub fn contrast(a: &str, b: &str) -> Option<f64> {
    let (x, y) = (luminance(a)?, luminance(b)?);
    let (hi, lo) = if x > y { (x, y) } else { (y, x) };
    Some((hi + 0.05) / (lo + 0.05))
}
