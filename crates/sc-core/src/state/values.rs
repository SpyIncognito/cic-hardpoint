use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::model::{Freshness, StateModel};
use crate::js;

/// Values a surface can show. Units are as the game sends them and are not verified against the
/// HUD yet, so none is shown; add one only after a recording and the HUD agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueKind {
    Bool,
    Number,
    Percent,
    Enum,
    Text,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValueDef {
    pub id: String,
    pub label: String,
    /// Short label for a key (about 8 characters).
    pub short: String,
    pub kind: ValueKind,
    /// Where it is in the frame.
    pub path: String,
    /// For gauges `{current, max}`: the path holds the gauge and the value is current / max.
    pub gauge: bool,
    /// Proto3 default when the field is missing inside a present section.
    pub fallback: Option<Value>,
    /// Display text per enum name.
    pub enum_text: Option<Vec<(String, String)>>,
    /// Shown only while in a ship's seat (`"inSeat"`, read from `"vehicle"` too): outside, absent.
    pub in_seat: bool,
    /// The unit to print after a number. The game does not state units: radar altitude is checked
    /// against the HUD (metres); the others assume the HUD's own metric units.
    pub unit: Option<String>,
    /// A 0..1 fraction is shown as a percentage (with a bar); a larger value is shown as it is.
    pub fraction_as_percent: bool,
    /// Shown instead of the number when the game sends its "nothing below" sentinel (float max).
    pub sentinel_text: Option<String>,
    /// For a bool: the words for true and false, when YES and NO would read oddly.
    pub words: Option<(String, String)>,
    /// A whole number, shown without decimals.
    pub integer: bool,
    /// For text: shown through a derivation of the raw field rather than as it is.
    pub derive: Option<Derive>,
    /// Offered for sharing with the fleet (decision K); the player still chooses what is sent.
    pub shareable: bool,
    /// A number's scale, where it has one (heading: 0 to 360): its range, bands and marks.
    pub scale: Option<Scale>,
    /// The add list's heading for its widget; by its id's first part when the file gives none.
    pub group: Option<String>,
}

/// A number's scale as the catalog gives it: the whole range, the warning and danger bands in it
/// (each `[from, to)` in the value's unit; danger wins where they overlap), the step between a
/// dial's marks, and the decimals a dial reads. A percentage's scale is in percent, 0 to 100.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scale {
    pub min: f64,
    pub max: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warning: Vec<(f64, f64)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub danger: Vec<(f64, f64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u32>,
}

/// The most bands of one kind a scale may list.
pub const MAX_BANDS: usize = 8;
/// The most marks a scale's step may give.
pub const MAX_MARKS: f64 = 100.0;
/// The most decimals a dial may read.
pub const MAX_DECIMALS: u64 = 6;

const SCALE_KEYS: [&str; 6] = ["min", "max", "warning", "danger", "step", "decimals"];

fn scale_number(v: Option<&Value>, key: &str) -> Result<f64, String> {
    v.and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("scale.{key} must be a number"))
}

fn scale_bands(
    v: Option<&Value>,
    key: &str,
    min: f64,
    max: f64,
) -> Result<Vec<(f64, f64)>, String> {
    let Some(v) = v else {
        return Ok(Vec::new());
    };
    let list = v
        .as_array()
        .ok_or_else(|| format!("scale.{key} must be a list of [from, to] bands"))?;
    if list.len() > MAX_BANDS {
        return Err(format!("scale.{key} may list at most {MAX_BANDS} bands"));
    }
    list.iter()
        .enumerate()
        .map(|(i, band)| {
            let pair = band
                .as_array()
                .filter(|p| p.len() == 2)
                .and_then(|p| Some((p[0].as_f64()?, p[1].as_f64()?)));
            let Some((from, to)) = pair.filter(|(from, to)| from < to) else {
                return Err(format!(
                    "scale.{key}[{i}] must be [from, to], two numbers with from below to"
                ));
            };
            if from < min || to > max {
                return Err(format!(
                    "scale.{key}[{i}] [{from}, {to}] is outside the scale, {min} to {max}"
                ));
            }
            Ok((from, to))
        })
        .collect()
}

/// A catalog `scale`: `[min, max]`, or an object with `min` and `max` and any of `warning`,
/// `danger`, `step` and `decimals`.
pub fn parse_scale(v: &Value) -> Result<Scale, String> {
    if let Some(pair) = v.as_array() {
        return match pair.as_slice() {
            [min, max] => match (min.as_f64(), max.as_f64()) {
                (Some(min), Some(max)) if min.is_finite() && max.is_finite() && min < max => {
                    Ok(Scale {
                        min,
                        max,
                        warning: Vec::new(),
                        danger: Vec::new(),
                        step: None,
                        decimals: None,
                    })
                }
                _ => Err(RANGE_REFUSED.into()),
            },
            _ => Err(RANGE_REFUSED.into()),
        };
    }
    let Some(obj) = v.as_object() else {
        return Err("scale is [min, max] or an object with min and max".into());
    };
    if let Some(key) = obj.keys().find(|k| !SCALE_KEYS.contains(&k.as_str())) {
        return Err(format!(
            "scale.{key} is not a scale key ({})",
            SCALE_KEYS.join(", ")
        ));
    }
    let min = scale_number(obj.get("min"), "min")?;
    let max = scale_number(obj.get("max"), "max")?;
    if min >= max {
        return Err("scale.min must be below scale.max".into());
    }
    let warning = scale_bands(obj.get("warning"), "warning", min, max)?;
    let danger = scale_bands(obj.get("danger"), "danger", min, max)?;
    let step = match obj.get("step") {
        None => None,
        Some(v) => Some(
            v.as_f64()
                .filter(|s| s.is_finite() && *s > 0.0 && (max - min) / s <= MAX_MARKS)
                .ok_or_else(|| {
                    format!(
                        "scale.step must be a number above 0 that gives at most {MAX_MARKS} marks"
                    )
                })?,
        ),
    };
    let decimals = match obj.get("decimals") {
        None => None,
        Some(v) => Some(
            v.as_u64()
                .filter(|d| *d <= MAX_DECIMALS)
                .and_then(|d| u32::try_from(d).ok())
                .ok_or_else(|| {
                    format!("scale.decimals must be a whole number, 0 to {MAX_DECIMALS}")
                })?,
        ),
    };
    Ok(Scale {
        min,
        max,
        warning,
        danger,
        step,
        decimals,
    })
}

const RANGE_REFUSED: &str = "scale is [min, max], two numbers with min below max";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Derive {
    Manufacturer,
    Model,
    Name,
    /// The deepest place of a location hierarchy.
    Place,
    /// A location hierarchy as "Stanton > Crusader > Orison".
    Path,
    /// A contract's objectives as "done/total".
    Progress,
    /// The time left until a Unix-millisecond end, by the model's clock.
    EndsIn,
    /// A distance in metres, shown in km, Mm or Gm.
    Distance,
}

/// A value as a surface shows it, borrowing its names from the value's definition.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ValueViewOf<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub short: &'a str,
    pub freshness: Freshness,
    /// Text for the surface; [`DASH`] when absent or not applicable.
    pub text: String,
    /// 0..1 for percent values, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f64>,
    /// The unit after the number, when there is one. After the fraction, where the TS object has
    /// it, so the JSON matches key for key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<&'a str>,
    /// For bool values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
}

/// A manufacturer code that prefixes a ship's class name (DRAK in DRAK_Corsair), the maker's
/// full name, and the short one a ship's name starts with ("Drake Corsair").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Maker {
    pub code: &'static str,
    pub name: &'static str,
    pub short: &'static str,
}

const fn maker(code: &'static str, name: &'static str, short: &'static str) -> Maker {
    Maker { code, name, short }
}

/// Best effort: the game does not publish this list, so a code missing here leaves the class
/// name whole.
pub const MANUFACTURERS: &[Maker] = &[
    maker("AEGS", "Aegis Dynamics", "Aegis"),
    maker("ANVL", "Anvil Aerospace", "Anvil"),
    maker("AOPO", "Aopoa", "Aopoa"),
    maker("ARGO", "Argo Astronautics", "Argo"),
    maker("BANU", "Banu", "Banu"),
    maker("CNOU", "Consolidated Outland", "C.O."),
    maker("CRUS", "Crusader Industries", "Crusader"),
    maker("DRAK", "Drake Interplanetary", "Drake"),
    maker("ESPR", "Esperia", "Esperia"),
    maker("GAMA", "Gatac Manufacture", "Gatac"),
    maker("GRIN", "Greycat Industrial", "Greycat"),
    maker("KRIG", "Kruger Intergalactic", "Kruger"),
    maker("MISC", "Musashi Industrial and Starflight Concern", "MISC"),
    maker("MRAI", "Mirai", "Mirai"),
    maker("ORIG", "Origin Jumpworks", "Origin"),
    maker("RSI", "Roberts Space Industries", "RSI"),
    maker("TMBL", "Tumbril Land Systems", "Tumbril"),
    maker("VNCL", "Vanduul", "Vanduul"),
    // Aopoa ships carry either code (XIAN on the older ones).
    maker("XIAN", "Aopoa", "Aopoa"),
    maker("XNAA", "Aopoa", "Aopoa"),
];

/// The class name's manufacturer and the rest, when its code is a known one.
fn split_class_name(class_name: &str) -> (Option<&'static Maker>, &str) {
    if let Some((code, model)) = class_name.split_once('_')
        && let Some(maker) = MANUFACTURERS.iter().find(|m| m.code == code)
    {
        return (Some(maker), model);
    }
    (None, class_name)
}

/// The manufacturer the game names, else the one the class name's code stands for.
pub fn ship_manufacturer(manufacturer: &str, class_name: &str) -> String {
    if manufacturer.is_empty() {
        split_class_name(class_name)
            .0
            .map_or("", |m| m.name)
            .to_owned()
    } else {
        manufacturer.to_owned()
    }
}

/// The class name without its manufacturer code, with spaces for underscores.
pub fn ship_model(class_name: &str) -> String {
    split_class_name(class_name).1.replace('_', " ")
}

/// An entity name is the class name with the entity id after it: DRAK_Corsair_877723283935.
fn without_entity_id(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((head, id)) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => name,
    }
}

/// The ship's name for people: the game's own name when it is already plain words, else the
/// short maker and the model from the class name (or the entity name), e.g. "Drake Corsair".
/// The game sends no display name, so this is derived.
pub fn ship_name(name: &str, class_name: &str) -> String {
    let name = name.trim();
    if !name.is_empty() && !name.contains('_') {
        return name.to_owned();
    }
    let class_name = class_name.trim();
    let base = without_entity_id(if class_name.is_empty() {
        name
    } else {
        class_name
    });
    match split_class_name(base) {
        (Some(maker), model) if !model.is_empty() => {
            format!("{} {}", maker.short, model.replace('_', " "))
        }
        _ => base.replace('_', " ").trim().to_owned(),
    }
}

/// The short maker for a full manufacturer name, e.g. "Drake" for "Drake Interplanetary".
pub fn maker_short(manufacturer: &str) -> Option<&'static str> {
    MANUFACTURERS
        .iter()
        .find(|m| m.name.eq_ignore_ascii_case(manufacturer))
        .map(|m| m.short)
}

/// The newest values file format this build reads.
pub const VALUES_FORMAT: u32 = 1;

/// A value as a catalog file writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ValueEntry {
    pub id: String,
    pub label: String,
    pub short: String,
    pub kind: ValueKind,
    pub path: String,
    /// `"vehicle"` is the older name, still read so a player's file keeps working. Left out,
    /// false; a player's entry for a shipped id keeps the shipped key.
    #[serde(default, alias = "vehicle")]
    pub in_seat: Option<bool>,
    #[serde(default)]
    pub gauge: bool,
    #[serde(default)]
    pub fallback: Option<Value>,
    /// The name of one of the file's `enumTexts`, or a table of its own.
    #[serde(default)]
    pub enum_text: Option<EnumText>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub fraction_as_percent: bool,
    #[serde(default)]
    pub sentinel_text: Option<String>,
    #[serde(default)]
    pub words: Option<(String, String)>,
    #[serde(default)]
    pub integer: bool,
    #[serde(default)]
    pub derive: Option<Derive>,
    /// Left out, false; a player's entry for a shipped id keeps the shipped key unless it reads
    /// the value another way.
    #[serde(default)]
    pub shareable: Option<bool>,
    /// The catalog id of a toggle or mode that reads the same game field: only one widget exists
    /// for the two, the other's.
    #[serde(default)]
    pub alias_of: Option<String>,
    /// `[min, max]` or a scale object; checked by [`parse_scale`].
    #[serde(default)]
    pub scale: Option<Value>,
    #[serde(default)]
    pub group: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum EnumText {
    Named(String),
    Table(Map<String, Value>),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ValuesFile {
    format: u32,
    #[serde(default)]
    enum_texts: Map<String, Value>,
    values: Vec<ValueEntry>,
}

fn table(map: &Map<String, Value>) -> Result<Vec<(String, String)>, String> {
    map.iter()
        .map(|(k, v)| match v.as_str() {
            Some(text) => Ok((k.clone(), text.to_owned())),
            None => Err(format!("the text for {k} must be text")),
        })
        .collect()
}

impl ValueEntry {
    /// The value, with its enum text looked up in `tables`.
    pub fn into_def(self, tables: &Map<String, Value>) -> Result<ValueDef, String> {
        let scale = self.scale.as_ref().map(parse_scale).transpose()?;
        let enum_text = match self.enum_text {
            None => None,
            Some(EnumText::Table(t)) => Some(table(&t)?),
            Some(EnumText::Named(name)) => {
                let t = tables
                    .get(&name)
                    .and_then(Value::as_object)
                    .ok_or_else(|| format!("enumText {name} is not one of the file's enumTexts"))?;
                Some(table(t)?)
            }
        };
        Ok(ValueDef {
            id: self.id,
            label: self.label,
            short: self.short,
            kind: self.kind,
            path: self.path,
            gauge: self.gauge,
            fallback: self.fallback,
            enum_text,
            in_seat: self.in_seat.unwrap_or(false),
            unit: self.unit,
            fraction_as_percent: self.fraction_as_percent,
            sentinel_text: self.sentinel_text,
            words: self.words,
            integer: self.integer,
            derive: self.derive,
            shareable: self.shareable.unwrap_or(false),
            scale,
            group: self.group,
        })
    }
}

/// A values file: each entry in file order, or why it cannot be read.
pub fn parse_values(text: &str) -> Result<Vec<Result<ValueDef, String>>, String> {
    let file: ValuesFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if file.format != VALUES_FORMAT {
        return Err(format!(
            "format {} is not one this version reads (format {VALUES_FORMAT})",
            file.format
        ));
    }
    Ok(file
        .values
        .into_iter()
        .map(|v| v.into_def(&file.enum_texts))
        .collect())
}

/// The values marked `aliasOf` a toggle or mode, as (value id, the other's id).
pub type Aliases = Vec<(String, String)>;

/// A shipped values file: every value, and its aliases. Refused whole if any entry does not read.
pub(crate) fn parse_shipped(text: &str) -> Result<(Vec<ValueDef>, Aliases), String> {
    let file: ValuesFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if file.format != VALUES_FORMAT {
        return Err(format!(
            "format {} is not one this version reads (format {VALUES_FORMAT})",
            file.format
        ));
    }
    let aliases = file
        .values
        .iter()
        .filter_map(|v| Some((v.id.clone(), v.alias_of.clone()?)))
        .collect();
    let values = file
        .values
        .into_iter()
        .map(|v| {
            let id = v.id.clone();
            v.into_def(&file.enum_texts)
                .and_then(|d| crate::telemetry::check_path(&d.path).map(|()| d))
                .map_err(|e| format!("{id}: {e}"))
        })
        .collect::<Result<_, _>>()?;
    Ok((values, aliases))
}

fn place_names(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|level| level.get("display_name").and_then(Value::as_str))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// "1h 05m", "12m 30s" or "45s"; "ENDED" once past.
fn time_left(ms: i64) -> String {
    if ms <= 0 {
        return "ENDED".to_owned();
    }
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}

fn distance_text(m: f64) -> String {
    let (n, unit) = match m.abs() {
        a if a >= 1e9 => (m / 1e9, "Gm"),
        a if a >= 1e6 => (m / 1e6, "Mm"),
        _ => (m / 1e3, "km"),
    };
    format!("{} {unit}", format_number(n, false))
}

/// The text of a value that is derived from structured data rather than a string.
fn derived_text(state: &StateModel, derive: Derive, value: &Value) -> Option<String> {
    Some(match derive {
        Derive::Place => place_names(value).pop()?,
        Derive::Path => {
            let names = place_names(value);
            if names.is_empty() {
                return None;
            }
            names.join(" > ")
        }
        Derive::Progress => {
            let count = |k| value.get(k).map_or(0.0, js::to_number);
            format!(
                "{}/{}",
                count("objectives_completed"),
                count("objectives_total")
            )
        }
        Derive::EndsIn => {
            let ends = js::to_number(value);
            if !ends.is_finite() {
                return None;
            }
            time_left(ends as i64 - state.now_ms())
        }
        Derive::Distance => {
            let m = js::to_number(value);
            if !m.is_finite() {
                return None;
            }
            distance_text(m)
        }
        Derive::Manufacturer | Derive::Model | Derive::Name => return None,
    })
}

impl crate::catalog::Catalog {
    /// Every shipped value a surface can show, in display order.
    pub fn values(&self) -> &[ValueDef] {
        &self.shipped.values
    }

    /// A shipped value by id.
    pub fn value_def(&self, id: &str) -> Option<&ValueDef> {
        self.shipped.value_def(id)
    }

    /// The shipped values marked `aliasOf` a toggle or mode, as (value id, the other's id).
    pub fn value_aliases(&self) -> &[(String, String)] {
        &self.shipped.aliases
    }

    /// The toggle or mode a shipped value is an alias of.
    pub fn alias_of(&self, id: &str) -> Option<&str> {
        self.shipped
            .aliases
            .iter()
            .find(|(v, _)| v == id)
            .map(|(_, of)| of.as_str())
    }
}

/// Shown when a value is absent or not applicable.
pub const DASH: &str = "\u{2014}";

const SENTINEL: f64 = 1e30;

fn format_number(n: f64, integer: bool) -> String {
    let abs = n.abs();
    if abs >= 10000.0 {
        format!("{}k", js::to_fixed(n / 1000.0, 0))
    } else if integer || abs >= 100.0 {
        js::to_fixed(n, 0)
    } else if abs >= 10.0 {
        js::to_fixed(n, 1)
    } else {
        js::to_fixed(n, 2)
    }
}

/// `Math.round(x * 100)` as text, for a fraction in 0..1 (where JS and Rust rounding agree).
fn percent_text(fraction: f64) -> String {
    format!("{}%", js::number_to_string((fraction * 100.0).round()))
}

/// A value as a surface shows it, borrowing from the catalog it was read in.
pub type ValueView<'a> = ValueViewOf<'a>;

fn base_view(def: &ValueDef, freshness: Freshness, text: String) -> ValueViewOf<'_> {
    ValueViewOf {
        id: &def.id,
        label: &def.label,
        short: &def.short,
        unit: None,
        freshness,
        text,
        fraction: None,
        on: None,
    }
}

fn percent_view(def: &ValueDef, fraction: f64) -> ValueViewOf<'_> {
    ValueViewOf {
        fraction: Some(fraction),
        ..base_view(def, Freshness::Fresh, percent_text(fraction))
    }
}

fn number_view(def: &ValueDef, n: f64) -> ValueViewOf<'_> {
    let fresh = |text| base_view(def, Freshness::Fresh, text);
    // The game sends float max (3.4e38) when there is no ground below, e.g. in space.
    if !n.is_finite() || n.abs() >= SENTINEL {
        return fresh(def.sentinel_text.as_deref().unwrap_or(DASH).to_owned());
    }
    if def.fraction_as_percent && (0.0..=1.0).contains(&n) {
        return ValueViewOf {
            fraction: Some(n),
            unit: Some("%"),
            ..fresh(percent_text(n))
        };
    }
    match def.unit.as_deref() {
        Some("m") if n.abs() >= 10_000.0 => ValueViewOf {
            unit: Some("km"),
            ..fresh(format!("{} km", format_number(n / 1000.0, false)))
        },
        Some(unit) => {
            let space = if unit == "°" { "" } else { " " };
            ValueViewOf {
                unit: Some(unit),
                ..fresh(format!("{}{space}{unit}", format_number(n, def.integer)))
            }
        }
        None => fresh(format_number(n, def.integer)),
    }
}

fn bool_view(def: &ValueDef, on: bool) -> ValueViewOf<'_> {
    let (yes, no) = def
        .words
        .as_ref()
        .map_or(("YES", "NO"), |(yes, no)| (yes.as_str(), no.as_str()));
    ValueViewOf {
        on: Some(on),
        ..base_view(def, Freshness::Fresh, if on { yes } else { no }.to_owned())
    }
}

fn enum_view<'a>(def: &'a ValueDef, name: Option<&str>) -> ValueViewOf<'a> {
    let text = name
        .and_then(|name| def.enum_text.as_ref()?.iter().find(|(k, _)| k == name))
        .map_or(DASH, |(_, text)| text.as_str());
    base_view(def, Freshness::Fresh, text.to_owned())
}

/// A value as it travels to the fleet: a number (a percentage as its 0..1 fraction), a flag, or
/// text (an enum's game name, or a text value as this app shows it). None while it is not
/// fresh, or has nothing to show.
pub fn sent_value(state: &StateModel, def: &ValueDef) -> Option<Value> {
    let view = read_value_of(state, def);
    if view.freshness != Freshness::Fresh {
        return None;
    }
    match def.kind {
        ValueKind::Percent => view.fraction.filter(|f| f.is_finite()).map(Value::from),
        ValueKind::Bool => view.on.map(Value::Bool),
        ValueKind::Number => {
            let r = state.read(&def.path, def.fallback.as_ref());
            let n = js::to_number(r.value?);
            (n.is_finite() && n.abs() < SENTINEL).then(|| Value::from(n))
        }
        ValueKind::Enum => {
            let r = state.read(&def.path, def.fallback.as_ref());
            r.value?.as_str().map(|s| Value::String(s.to_owned()))
        }
        ValueKind::Text => (view.text != DASH).then(|| Value::String(view.text)),
    }
}

/// A value another player sent, drawn through this app's own definition of the same id: its
/// name, unit, decimals and words. A value of another kind than the definition's is absent.
pub fn view_of_sent<'a>(def: &'a ValueDef, value: &Value) -> ValueViewOf<'a> {
    match (def.kind, value) {
        (ValueKind::Percent, Value::Number(n)) => match n.as_f64() {
            Some(f) if (0.0..=1.0).contains(&f) => percent_view(def, f),
            _ => base_view(def, Freshness::Absent, DASH.to_owned()),
        },
        (ValueKind::Number, Value::Number(n)) => number_view(def, n.as_f64().unwrap_or(f64::NAN)),
        (ValueKind::Bool, Value::Bool(on)) => bool_view(def, *on),
        (ValueKind::Enum, Value::String(name)) => enum_view(def, Some(name)),
        (ValueKind::Text, Value::String(text)) if !text.is_empty() => {
            base_view(def, Freshness::Fresh, text.clone())
        }
        _ => base_view(def, Freshness::Absent, DASH.to_owned()),
    }
}

/// Read a value for display. A ship value while not in a ship is absent, never a stale number.
pub fn read_value_of<'a>(state: &StateModel, def: &'a ValueDef) -> ValueViewOf<'a> {
    let view = |freshness, text| base_view(def, freshness, text);
    if def.in_seat && !state.in_vehicle() {
        return view(Freshness::Absent, DASH.to_owned());
    }

    let r = state.read(&def.path, def.fallback.as_ref());
    let value = match r.value {
        Some(value) if r.freshness == Freshness::Fresh => value,
        _ => return view(r.freshness, DASH.to_owned()),
    };
    let fresh = |text| base_view(def, Freshness::Fresh, text);

    match def.kind {
        ValueKind::Percent => {
            let field = |name| {
                value
                    .get(name)
                    .filter(|v| !v.is_null())
                    .map_or(0.0, js::to_number)
            };
            let max = field("max");
            if max.is_nan() || max <= 0.0 {
                return fresh(DASH.to_owned());
            }
            let ratio = field("current") / max;
            // NaN passes through, as JS Math.min/Math.max do.
            let fraction = if ratio.is_nan() {
                ratio
            } else {
                ratio.clamp(0.0, 1.0)
            };
            ValueViewOf {
                fraction: Some(fraction),
                ..fresh(percent_text(fraction))
            }
        }
        ValueKind::Number => number_view(def, js::to_number(value)),
        ValueKind::Bool => bool_view(def, js::truthy(value)),
        ValueKind::Enum => enum_view(def, value.as_str()),
        ValueKind::Text
            if matches!(
                def.derive,
                Some(
                    Derive::Place
                        | Derive::Path
                        | Derive::Progress
                        | Derive::EndsIn
                        | Derive::Distance
                )
            ) =>
        {
            let derive = def.derive.expect("matched a derive");
            fresh(derived_text(state, derive, value).unwrap_or_else(|| DASH.to_owned()))
        }
        ValueKind::Text => {
            let raw = js::to_display_string(value);
            let class_name = || {
                let empty = json!("");
                let r = state.read("vehicle.state.class_name", Some(&empty));
                r.value.map_or_else(String::new, js::to_display_string)
            };
            let text = match def.derive {
                Some(Derive::Manufacturer) => ship_manufacturer(&raw, &class_name()),
                Some(Derive::Model) => ship_model(&raw),
                Some(Derive::Name) => {
                    let class_name = class_name();
                    state
                        .ship_name_for(&class_name)
                        .map_or_else(|| ship_name(&raw, &class_name), str::to_owned)
                }
                _ => raw,
            };
            fresh(if text.is_empty() {
                DASH.to_owned()
            } else {
                text
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use std::collections::{HashMap, HashSet};
    use std::sync::LazyLock;

    static BUILT_IN: LazyLock<Catalog> = LazyLock::new(Catalog::built_in);
    static VALUES: LazyLock<&[ValueDef]> = LazyLock::new(|| BUILT_IN.values());

    fn read_value(state: &StateModel, id: &str) -> Option<ValueView<'static>> {
        BUILT_IN.value_def(id).map(|def| read_value_of(state, def))
    }

    #[test]
    fn a_scale_is_a_range_or_an_object_with_bands_a_step_and_decimals() {
        let range = parse_scale(&json!([0, 360])).unwrap();
        assert_eq!((range.min, range.max, range.step), (0.0, 360.0, None));
        assert!(range.warning.is_empty() && range.danger.is_empty());
        let g = parse_scale(&json!({ "min": -3, "max": 12, "decimals": 1, "step": 3,
            "warning": [[-3, -2], [7, 9]], "danger": [[9, 12]] }))
        .unwrap();
        assert_eq!(g.warning, [(-3.0, -2.0), (7.0, 9.0)]);
        assert_eq!(g.danger, [(9.0, 12.0)]);
        assert_eq!((g.step, g.decimals), (Some(3.0), Some(1)));
        let bare = parse_scale(&json!({ "min": 0, "max": 2 })).unwrap();
        assert_eq!(
            bare,
            Scale {
                min: 0.0,
                max: 2.0,
                ..range
            }
        );
    }

    #[test]
    fn a_bad_scale_is_refused_with_the_key_at_fault() {
        let refused = |v: Value| parse_scale(&v).unwrap_err();
        let band = "must be [from, to], two numbers with from below to";
        for (scale, reason) in [
            (
                json!([5, 5]),
                "scale is [min, max], two numbers with min below max".to_owned(),
            ),
            (
                json!([0, 1, 2]),
                "scale is [min, max], two numbers with min below max".to_owned(),
            ),
            (
                json!("0-10"),
                "scale is [min, max] or an object with min and max".to_owned(),
            ),
            (json!({ "max": 1 }), "scale.min must be a number".to_owned()),
            (
                json!({ "min": 2, "max": 1 }),
                "scale.min must be below scale.max".to_owned(),
            ),
            (
                json!({ "min": 0, "max": 1, "bands": [] }),
                "scale.bands is not a scale key (min, max, warning, danger, step, decimals)"
                    .to_owned(),
            ),
            (
                json!({ "min": 0, "max": 1, "danger": [0.5, 1] }),
                format!("scale.danger[0] {band}"),
            ),
            (
                json!({ "min": 0, "max": 1, "danger": [[1, 0.5]] }),
                format!("scale.danger[0] {band}"),
            ),
            (
                json!({ "min": 0, "max": 1, "warning": [[0, 0.2], [0.4, "x"]] }),
                format!("scale.warning[1] {band}"),
            ),
            (
                json!({ "min": 32, "max": 42, "danger": [[39, 45]] }),
                "scale.danger[0] [39, 45] is outside the scale, 32 to 42".to_owned(),
            ),
            (
                json!({ "min": 0, "max": 1, "warning": "low" }),
                "scale.warning must be a list of [from, to] bands".to_owned(),
            ),
            (
                json!({ "min": 0, "max": 1, "danger": vec![[0, 1]; 9] }),
                "scale.danger may list at most 8 bands".to_owned(),
            ),
            (
                json!({ "min": 0, "max": 1, "step": 0 }),
                "scale.step must be a number above 0 that gives at most 100 marks".to_owned(),
            ),
            (
                json!({ "min": 0, "max": 1000, "step": 1 }),
                "scale.step must be a number above 0 that gives at most 100 marks".to_owned(),
            ),
            (
                json!({ "min": 0, "max": 1, "decimals": 7 }),
                "scale.decimals must be a whole number, 0 to 6".to_owned(),
            ),
            (
                json!({ "min": 0, "max": 1, "decimals": 1.5 }),
                "scale.decimals must be a whole number, 0 to 6".to_owned(),
            ),
        ] {
            assert_eq!(refused(scale.clone()), reason, "{scale}");
        }
    }

    #[test]
    fn a_sent_value_is_drawn_through_the_receivers_own_definition() {
        let mut s = StateModel::default();
        s.ingest(&json!({ "actor": { "vitals": { "oxygen": { "current": 45, "max": 100 } } } }));
        s.ingest(&json!({ "vehicle": { "state": {
            "name": "C2",
            "master_mode": { "mode": "VEHICLE_MASTER_MODE_SCM" },
            "power": { "engines": true },
            "flight": { "instruments": { "speed": 212.4 } },
        } } }));
        let def = |id| BUILT_IN.value_def(id).unwrap();
        let sent = |id| sent_value(&s, def(id)).unwrap();
        assert_eq!(sent("actor.oxygen"), json!(0.45));
        assert_eq!(sent("ship.speed"), json!(212.4));
        assert_eq!(sent("power.engines"), json!(true));
        assert_eq!(sent("ship.master_mode"), json!("VEHICLE_MASTER_MODE_SCM"));
        assert_eq!(sent("ship.name"), json!("C2"));
        assert!(sent_value(&StateModel::default(), def("ship.speed")).is_none());

        for id in [
            "actor.oxygen",
            "ship.speed",
            "power.engines",
            "ship.master_mode",
        ] {
            assert_eq!(
                view_of_sent(def(id), &sent(id)),
                read_value(&s, id).unwrap(),
                "{id}"
            );
        }
        // The receiver's own unit and decimals, never the sender's.
        let mine = ValueDef {
            unit: Some("km/h".into()),
            integer: true,
            ..def("ship.speed").clone()
        };
        assert_eq!(view_of_sent(&mine, &json!(212.4)).text, "212 km/h");
        // Another kind than the definition's: no data.
        for (id, wrong) in [
            ("ship.speed", json!("fast")),
            ("power.engines", json!(1)),
            ("actor.oxygen", json!(1.5)),
            ("ship.master_mode", json!(true)),
        ] {
            let v = view_of_sent(def(id), &wrong);
            assert_eq!(
                (v.freshness, v.text.as_str()),
                (Freshness::Absent, DASH),
                "{id}"
            );
        }
    }

    #[test]
    fn formats_gauges_enums_and_numbers_and_never_shows_a_ship_value_outside_a_ship() {
        let mut s = StateModel::default();
        s.ingest(&json!({ "actor": { "vitals": { "oxygen": { "current": 45, "max": 100 } } } }));
        let oxygen = read_value(&s, "actor.oxygen").unwrap();
        assert_eq!((oxygen.text.as_str(), oxygen.fraction), ("45%", Some(0.45)));
        let speed = read_value(&s, "ship.speed").unwrap();
        assert_eq!(
            (speed.freshness, speed.text.as_str()),
            (Freshness::Absent, DASH)
        );

        s.ingest(&json!({ "vehicle": { "state": {
            "name": "C2",
            "master_mode": { "mode": "VEHICLE_MASTER_MODE_SCM" },
            "flight": { "instruments": { "speed": 212.4 } },
        } } }));
        assert_eq!(read_value(&s, "ship.master_mode").unwrap().text, "SCM");
        let speed = read_value(&s, "ship.speed").unwrap();
        assert_eq!((speed.text.as_str(), speed.unit), ("212 m/s", Some("m/s")));
        assert_eq!(read_value(&s, "ship.altitude").unwrap().text, "0.00 m");
        assert_eq!(read_value(&s, "caution.qdrv").unwrap().text, DASH);
        assert!(read_value(&s, "nope").is_none());
    }

    #[test]
    fn shows_space_for_the_no_ground_sentinel_km_above_10_km_and_on_off_for_power() {
        let mut s = StateModel::default();
        let flt_max = 3.4028234663852886e38;
        s.ingest(&json!({ "vehicle": { "state": {
            "name": "C2",
            "power": { "engines": true },
            "flight": { "instruments": { "altitude": flt_max, "radar_altitude": 25_400, "vertical_speed_indicator": flt_max } },
        } } }));
        assert_eq!(read_value(&s, "ship.altitude").unwrap().text, "SPACE");
        assert_eq!(
            read_value(&s, "ship.radar_altitude").unwrap().text,
            "25.4 km"
        );
        assert_eq!(read_value(&s, "ship.vertical_speed").unwrap().text, DASH);
        assert_eq!(read_value(&s, "power.engines").unwrap().text, "ON");
    }

    #[test]
    fn names_the_ship_from_its_manufacturer_field_else_from_the_class_name_code() {
        let mut s = StateModel::default();
        let text = |s: &StateModel, id| read_value(s, id).unwrap().text;
        s.ingest(
            &json!({ "vehicle": { "state": { "name": "Corsair", "class_name": "DRAK_Corsair" } } }),
        );
        assert_eq!(text(&s, "ship.manufacturer"), "Drake Interplanetary");
        assert_eq!(text(&s, "ship.model"), "Corsair");
        assert_eq!(text(&s, "ship.class_name"), "DRAK_Corsair");
        s.ingest(&json!({ "vehicle": { "state": { "name": "C", "class_name": "RSI_Constellation_Andromeda", "manufacturer": "RSI Corp" } } }));
        assert_eq!(text(&s, "ship.manufacturer"), "RSI Corp");
        assert_eq!(text(&s, "ship.model"), "Constellation Andromeda");
        s.ingest(&json!({ "vehicle": { "state": { "name": "X", "class_name": "SHIP_CLASS" } } }));
        assert_eq!(text(&s, "ship.manufacturer"), DASH);
        assert_eq!(text(&s, "ship.model"), "SHIP CLASS");
    }

    #[test]
    fn derives_a_friendly_ship_name() {
        assert_eq!(
            ship_name("DRAK_Corsair_877723283935", "DRAK_Corsair"),
            "Drake Corsair"
        );
        assert_eq!(ship_name("DRAK_Corsair_877723283935", ""), "Drake Corsair");
        assert_eq!(ship_name("", "ANVL_Carrack"), "Anvil Carrack");
        assert_eq!(ship_name("", "AEGS_Gladius"), "Aegis Gladius");
        assert_eq!(ship_name("", "DRAK_Cutlass_Black"), "Drake Cutlass Black");
        assert_eq!(ship_name("", "VNCL_Scythe"), "Vanduul Scythe");
        assert_eq!(ship_name("", "XNAA_SanTokYai"), "Aopoa SanTokYai");
        assert_eq!(ship_name("", "XIAN_Nox"), "Aopoa Nox");
        assert_eq!(ship_name("", "CNOU_Mustang_Alpha"), "C.O. Mustang Alpha");
        assert_eq!(ship_name("", "ORIG_600i"), "Origin 600i");
        assert_eq!(ship_name("", "ZZZZ_Mystery_Ship"), "ZZZZ Mystery Ship");
        assert_eq!(ship_name("ZZZZ_Mystery_42", ""), "ZZZZ Mystery");
        assert_eq!(ship_name("Corsair", "DRAK_Corsair"), "Corsair");
        assert_eq!(ship_name("  My Ship ", "DRAK_Corsair"), "My Ship");
        assert_eq!(ship_name("", ""), "");
        assert_eq!(ship_name("_123", ""), "");
        assert_eq!(maker_short("drake interplanetary"), Some("Drake"));
        assert_eq!(maker_short("Nobody"), None);
    }

    #[test]
    fn every_manufacturer_code_is_listed_once_with_a_short_name() {
        let codes: HashSet<_> = MANUFACTURERS.iter().map(|m| m.code).collect();
        assert_eq!(codes.len(), MANUFACTURERS.len());
        assert!(
            MANUFACTURERS
                .iter()
                .all(|m| !m.short.is_empty() && !m.code.contains('_'))
        );
    }

    #[test]
    fn the_ship_value_is_the_friendly_name_or_the_users_own() {
        let mut s = StateModel::default();
        s.ingest(&json!({ "vehicle": { "state": { "name": "DRAK_Corsair_877723283935", "class_name": "DRAK_Corsair" } } }));
        assert_eq!(read_value(&s, "ship.name").unwrap().text, "Drake Corsair");
        s.set_ship_names(HashMap::from([(
            "DRAK_Corsair".to_owned(),
            "Old Betsy".to_owned(),
        )]));
        assert_eq!(read_value(&s, "ship.name").unwrap().text, "Old Betsy");
        s.ingest(&json!({ "vehicle": { "state": { "name": "ANVL_Arrow_1", "class_name": "ANVL_Arrow" } } }));
        assert_eq!(read_value(&s, "ship.name").unwrap().text, "Anvil Arrow");
        s.ingest(&json!({ "vehicle": { "state": { "health": 1 } } }));
        assert_eq!(read_value(&s, "ship.name").unwrap().text, DASH);
    }

    #[test]
    fn shows_g_force_and_the_character_vitals_environment_and_seat() {
        let mut s = StateModel::default();
        s.ingest(&json!({
            "vehicle": { "state": { "name": "C2", "master_mode": { "spooled": true }, "flight": { "instruments": { "g_meter": { "current": 4.567, "max": 29.94 } } } } },
            "actor": {
                "vitals": { "body_temperature": { "current": 36.5, "max": 100 }, "heart_rate": 72.4, "intoxication_level": 2 },
                "environment": { "breathable_atmosphere": false },
                "state": { "locomotion": "ACTOR_LOCOMOTION_STATE_EVA", "crew_role": "ACTOR_CREW_ROLE_GUNNER", "seat_name": "Turret" },
            },
        }));
        let text = |id| read_value(&s, id).unwrap().text;
        assert_eq!(text("ship.g_force"), "4.57 g");
        assert_eq!(text("ship.g_force_max"), "29.9 g");
        assert_eq!(text("ship.master_mode_spooled"), "YES");
        assert_eq!(text("actor.body_temperature"), "36.5 °C");
        assert_eq!(text("actor.heart_rate"), "72 bpm");
        assert_eq!(text("actor.intoxication"), "2");
        assert_eq!(text("actor.breathable"), "NOT BREATHABLE");
        assert_eq!(text("actor.locomotion"), "EVA");
        assert_eq!(text("actor.crew_role"), "GUNNER");
        assert_eq!(text("actor.seat"), "Turret");
    }

    #[test]
    fn shows_location_quantum_contract_and_game_state() {
        let mut s = StateModel::default();
        let now = s.now_ms();
        s.ingest(&json!({
            "vehicle": { "state": { "name": "C2", "quantum_travel": {
                "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "spool_ratio": 1, "calibration_ratio": 0.5,
                "destination": { "id": "Crusader", "display_name": "Crusader" },
                "eta_seconds": 42.4, "remaining_distance_m": 23_500_000_000.0_f64,
            } } },
            "actor": { "state": {
                "operator_mode": "ACTOR_OPERATOR_MODE_QUANTUM_NAVIGATION",
                "crime_stat": 2,
                "location": {
                    "hierarchy": [
                        { "id": "Stanton", "display_name": "Stanton" },
                        { "id": "Crusader", "display_name": "Crusader" },
                        { "id": "Orison", "display_name": "Orison" },
                    ],
                    "jurisdiction": { "id": "Crusader", "display_name": "Crusader Industries" },
                    "armistice_zone": true,
                },
                "tracked_contract": { "revision": 1, "details": {
                    "title": "Delivery", "giver_name": "Giver",
                    "current_objective": { "text": "Deliver 0/1 SCU" },
                    "objectives_total": 1,
                    "ends_at_unix_ms": (now + 3_900_000).to_string(),
                } },
            } },
            "game": { "state": "GAME_STATE_IN_GAME", "debug": { "fps": 59.6, "network": { "ping_ms": 41.2 }, "server": { "fps": 30 } } },
        }));
        let text = |id| read_value(&s, id).unwrap().text;
        assert_eq!(text("location.place"), "Orison");
        assert_eq!(text("location.path"), "Stanton > Crusader > Orison");
        assert_eq!(text("location.jurisdiction"), "Crusader Industries");
        assert_eq!(text("location.armistice"), "ARMISTICE");
        assert_eq!(text("quantum.state"), "TRAVELING");
        assert_eq!(text("quantum.calibration"), "50%");
        assert_eq!(text("quantum.destination"), "Crusader");
        assert_eq!(text("quantum.eta"), "42 s");
        assert_eq!(text("quantum.distance"), "23.5 Gm");
        assert_eq!(text("actor.operator_mode"), "QUANTUM");
        assert_eq!(text("actor.crime_stat"), "2");
        assert_eq!(text("contract.title"), "Delivery");
        assert_eq!(text("contract.objective"), "Deliver 0/1 SCU");
        assert_eq!(text("contract.progress"), "0/1");
        assert!(text("contract.ends_in").starts_with("1h 0"));
        assert_eq!(text("game.state"), "IN GAME");
        assert_eq!(text("game.menu"), "NO");
        assert_eq!(text("game.fps"), "60");
        assert_eq!(text("game.ping"), "41 ms");
        assert_eq!(text("game.server_fps"), "30");

        s.ingest(&json!({ "actor": { "state": {} } }));
        let text = |id| read_value(&s, id).unwrap().text;
        assert_eq!(text("location.place"), DASH);
        assert_eq!(text("contract.title"), DASH);
        assert_eq!(text("actor.crime_stat"), "0");
        assert_eq!(time_left(-1), "ENDED");
        assert_eq!(time_left(45_000), "45s");
        assert_eq!(distance_text(150_000.0), "150 km");
    }

    /// The shipped actions.json, with `edit` made to its data, as the core reads its values.
    fn shipped_values_with(
        edit: impl FnOnce(&mut Map<String, Value>),
    ) -> Result<Vec<ValueDef>, String> {
        let mut file: Value = serde_json::from_str(crate::shipped::ACTIONS.text).unwrap();
        edit(file["data"].as_object_mut().unwrap());
        let split = crate::format3::Split::of_file(&file.to_string())?;
        parse_shipped(&split.values_text()).map(|(values, _)| values)
    }

    #[test]
    fn every_shipped_value_says_whether_it_is_shareable_and_the_crime_stat_is_not() {
        let file: Value = serde_json::from_str(crate::shipped::ACTIONS.text).unwrap();
        for (id, v) in file["data"].as_object().unwrap() {
            assert!(v["shareable"].is_boolean(), "{id}");
        }
        let crime = VALUES.iter().find(|v| v.id == "actor.crime_stat").unwrap();
        assert!(!crime.shareable);
        assert!(VALUES.iter().any(|v| v.id == "ship.hull" && v.shareable));
    }

    #[test]
    fn a_file_beside_the_exe_changes_what_is_shareable_with_no_build() {
        let values = shipped_values_with(|data| {
            data["actor.crime_stat"]["shareable"] = Value::Bool(true);
        })
        .unwrap();
        assert!(
            values
                .iter()
                .any(|v| v.id == "actor.crime_stat" && v.shareable)
        );
    }

    #[test]
    fn a_values_file_with_one_bad_entry_is_refused_whole() {
        let bad = shipped_values_with(|data| {
            data["ship.speed"]["kind"] = Value::from("no-such-number");
        });
        assert!(bad.is_err());
    }

    #[test]
    fn has_unique_ids() {
        let ids: HashSet<_> = VALUES.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids.len(), VALUES.len());
    }

    #[test]
    fn number_formatting_rounds_halfway_values_like_to_fixed() {
        assert_eq!(format_number(0.125, false), "0.13");
        assert_eq!(format_number(2.675, false), "2.67");
        assert_eq!(format_number(1.005, false), "1.00");
        assert_eq!(format_number(10.25, false), "10.3");
        assert_eq!(format_number(100.5, false), "101");
        assert_eq!(format_number(12_500.0, false), "13k");
        assert_eq!(format_number(-0.0, false), "0.00");
    }
}
