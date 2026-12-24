//! Widgets (docs/widget-format-v3.md): the four format 3 layers, themes, actions, types and
//! widgets, shipped in pages/format3 and merged with the player's own files in the settings
//! folder (format3/). Format 1 and 2 files are not read: one in the player's folder is named in
//! the load report, with the way to convert it (tools/convert-format3.py). Saved boards open
//! through the retire rows.
//!
//! The service resolves every press here, never from the page: a press names a widget, its type
//! choice, a control and a state (or `next`), and what is sent is the state's assignment.

pub mod edit;
pub mod format3;
pub mod images;
#[cfg(test)]
mod reload_tests;
pub mod svg;
#[cfg(test)]
mod svg_tests;
#[cfg(test)]
mod tests;
pub mod text_boxes;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde::Serialize;
use serde_json::{Map, Value, json};
use tokio::sync::watch;
use tokio::time::{Duration, Instant};

use sc_core::catalog::{self, Catalog};
use sc_core::engine::ModeDef;
use sc_core::engine::player::{self, PlayerCatalog};
use sc_core::groups;
use sc_core::shipped::{self, Fallback, StoodIn};

use crate::dashboard::migrate::Retire;
use crate::dashboard::themes::{self, ThemeFiles};
use crate::pages::PUBLIC;
use format3::{Assigned, Control};

/// The player's widgets folder, beside their themes.json, actions.json and types.json.
pub const FOLDER: &str = "widgets";
/// The player's pictures, beside their types.json.
pub const IMAGES: &str = "images";
/// The widget list a companion gets (the format 3 model: fonts, themes, drawings, types, the
/// widgets and the load report), at most. It goes as one page message, which the relay escapes
/// into one line (each byte at most two), and a line over 4 MiB ends the link; the rest of the
/// widgets model (icons, modes, scales) adds about 60 KiB. The shipped files come first and always
/// fit; a player's file that would take the list past the cap is left out of the companion's
/// whole, and named in both load reports. This PC's own page loads every file.
pub const MAX_LIST_BYTES: usize = 1024 * 1024;
const NOT_SENT_HERE: &str = "works on this PC but is not sent to the companion: the widget list a companion gets is capped at 1 MiB";
const NOT_SENT_THERE: &str = "works on the game PC but is not sent to this companion: the widget list a companion gets is capped at 1 MiB";
/// Reloads start at least this far apart, however often a page asks.
pub const RELOAD_SPACING: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoadError {
    /// "format3/widgets/mine.json" for the player's, "catalog/groups.json" for the catalog's.
    pub file: String,
    /// Where in the file; empty for the file as a whole.
    pub key: String,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    BuiltIn,
    Player,
}

/// One load: the catalog's and themes' errors, the shipped files beside the exe that stood in,
/// the retire rows and theme files read with it, and the four format 3 layers.
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    pub errors: Vec<LoadError>,
    /// The library that read these, so its snapshot is told from another's.
    pub owner: u64,
    /// Each shipped file beside the exe that was there but did not load, and what stood in.
    pub fallbacks: Vec<Fallback>,
    /// The shipped retire files these were read with.
    pub retire: Arc<Retire>,
    /// The shipped and the player's theme files read with these.
    pub themes: Arc<ThemeFiles>,
    /// The JSON files read, for the Reload notice.
    pub files_read: usize,
    /// The shipped format 3 files this load read, the last good for the next.
    pub shipped3: Arc<Vec<format3::File>>,
    /// The four format 3 layers, the shipped files with the player's, and their widgets.
    pub v3: Arc<format3::Loaded>,
    /// What a companion gets in place of `v3` when [`MAX_LIST_BYTES`] leaves a file out.
    pub companion: Option<Arc<format3::Loaded>>,
}

/// The data kinds that are values, which a crewmate's card can show.
const VALUE_KINDS: &[&str] = &["number", "flag", "text", "state"];

impl Loaded {
    /// The format 3 load this PC's page gets, or with `companion` a companion's.
    pub fn v3_for(&self, companion: bool) -> &format3::Loaded {
        match (&self.companion, companion) {
            (Some(c), true) => c,
            _ => &self.v3,
        }
    }

    fn data_is_value(&self, id: &str) -> bool {
        self.v3
            .layers
            .data
            .get(id)
            .and_then(|e| e.str("dataKind"))
            .is_some_and(|k| VALUE_KINDS.contains(&k))
            || app_value(id).is_some()
    }

    /// The catalog values a widget shows, when it shows values only: its own value, or each
    /// slot of a panel whose every slot is a value. `None` for anything else, which would draw
    /// this player's own switch, mode, action or list under a crewmate's name.
    pub fn values_shown(&self, widget: &str) -> Option<Vec<String>> {
        let w = self.v3.widget(widget)?;
        match &w.data {
            Value::String(id) => self.data_is_value(id).then(|| vec![id.clone()]),
            Value::Object(slots) => {
                let ids: Vec<String> = slots
                    .values()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                ids.iter().all(|id| self.data_is_value(id)).then_some(ids)
            }
            _ => None,
        }
    }

    /// The one value a panel's type choice that draws a single value slot shows.
    fn slot_value(&self, w: &format3::Widget, c: &format3::Choice) -> Option<String> {
        let id = w.data.get(c.slot.as_deref()?)?.as_str()?;
        self.data_is_value(id).then(|| id.to_owned())
    }

    /// As [`Self::values_shown`], or on a panel that shows more, the one value its type choice
    /// `look` shows.
    pub fn values_shown_in(&self, widget: &str, look: &str) -> Option<Vec<String>> {
        self.values_shown(widget).or_else(|| {
            let w = self.v3.widget(widget)?;
            let c = w.choice(self.v3.board_choice(widget, look)?)?;
            self.slot_value(w, c).map(|v| vec![v])
        })
    }

    /// The type choices of a panel that draw one value slot, so they may read a crewmate's card.
    pub fn value_looks(&self, widget: &str) -> Vec<String> {
        let Some(w) = self.v3.widget(widget) else {
            return Vec::new();
        };
        w.choices
            .iter()
            .filter(|c| self.slot_value(w, c).is_some())
            .map(|c| c.id.clone())
            .collect()
    }
}

/// What a press on a placed widget does, as the service resolves it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pressed {
    /// `<widget>|<choice>|<control>`: the last press of a control is kept under it.
    pub key: String,
    /// The state the press enters; `None` when it is `next` of a switch or mode, which the
    /// game's reading decides.
    pub state: Option<String>,
    pub send: Assigned,
    /// It works only in a ship's seat.
    pub in_seat: bool,
    /// The lasting id of the sequence it runs, for a sequence widget's steps.
    pub sequence: Option<String>,
}

/// The built-in widgets and the player's folder, as last read.
#[derive(Debug)]
pub struct WidgetLibrary {
    shipped: Option<PathBuf>,
    folder: Option<PathBuf>,
    owner: u64,
    /// The catalog with these widgets and retire rows attached, as this library last installed.
    current: Mutex<Arc<Catalog>>,
    changes: watch::Sender<u64>,
    /// When the last reload started; held while one runs, so reloads never overlap.
    reloading: tokio::sync::Mutex<Option<Instant>>,
    /// Each control's last press, by `<widget>|<choice>|<control>`: the state it entered.
    last_press: Mutex<HashMap<String, String>>,
    press_changes: watch::Sender<u64>,
}

impl WidgetLibrary {
    /// Reads the shipped files and the player's catalog and widgets from `folder` when given
    /// (shipped ones only otherwise), and installs the catalog.
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self::reading(None, folder)
    }

    /// As [`Self::new`], with the shipped files read from `shipped` (beside the exe when `None`).
    pub fn reading(shipped: Option<PathBuf>, folder: Option<PathBuf>) -> Self {
        let shipped = shipped.or_else(|| shipped::folder().map(Path::to_owned));
        static OWNERS: AtomicU64 = AtomicU64::new(1);
        let owner = OWNERS.fetch_add(1, Ordering::Relaxed);
        let fresh = Arc::new(read_all(shipped.as_deref(), folder.as_deref(), None, owner));
        catalog::install(Arc::clone(&fresh));
        Self {
            shipped,
            folder,
            owner,
            current: Mutex::new(fresh),
            changes: watch::Sender::new(0),
            reloading: tokio::sync::Mutex::new(None),
            last_press: Mutex::default(),
            press_changes: watch::Sender::new(0),
        }
    }

    /// The player's widgets folder, when this service has one.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// The one snapshot a request or push reads: the catalog with this library's widgets and
    /// retire rows attached. The installed one while it is this library's (always, in the app).
    pub fn current(&self) -> Arc<Catalog> {
        let installed = catalog::current();
        if loaded_of(&installed).is_some_and(|l| l.owner == self.owner) {
            return installed;
        }
        Arc::clone(&self.current.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn snapshot(&self) -> Arc<Loaded> {
        attached(&self.current())
    }

    /// Reread every shipped file beside the exe and the player's catalog and widgets, off the
    /// async threads, and install them together. A reload that started after this one was asked
    /// has read the files as they are now, so its result is the answer.
    pub async fn reload(&self) -> Arc<Loaded> {
        let asked = Instant::now();
        let mut last = self.reloading.lock().await;
        match *last {
            Some(started) if started > asked => return self.snapshot(),
            Some(started) => tokio::time::sleep_until(started + RELOAD_SPACING).await,
            None => {}
        }
        *last = Some(Instant::now());
        let shipped = self.shipped.clone();
        let folder = self.folder.clone();
        let last = self.current();
        let owner = self.owner;
        let read = tokio::task::spawn_blocking(move || {
            read_all(shipped.as_deref(), folder.as_deref(), Some(&last), owner)
        });
        let Ok(fresh) = read.await else {
            return self.snapshot();
        };
        let fresh = Arc::new(fresh);
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        // The one swap: the catalog, the widgets and the retire rows go in together, and the
        // schema takes the catalog's added fields.
        catalog::install(Arc::clone(&fresh));
        *current = Arc::clone(&fresh);
        drop(current);
        sc_core::engine::player::install_additions(&fresh.player);
        // A control's last press stays while its widget, choice and control are still there.
        let v3 = &attached(&fresh).v3;
        self.last_press
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|key, _| control_of(v3, key).is_some());
        self.changes.send_modify(|n| *n += 1);
        attached(&fresh)
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    /// How many reloads have swapped the widgets in: a hold started before one never sends.
    pub fn generation(&self) -> u64 {
        *self.changes.borrow()
    }

    /// One PNG or WebP picture a widget's type names, read afresh: a built-in one from the app, a
    /// player's from the widget's own folder (`widgets/<id>/`). A file no type of the widget names
    /// is not served.
    pub fn widget_image(&self, id: &str, file: &str) -> Option<(images::Kind, Vec<u8>)> {
        let loaded = self.snapshot();
        let w = loaded.v3.widget(id)?;
        let named = w.choices.iter().any(|c| {
            let drawing = loaded.v3.layers.drawing_of(&c.type_json);
            let states = c.type_json.get("states").and_then(Value::as_object);
            let state_drawings = states
                .into_iter()
                .flatten()
                .filter_map(|(_, st)| st.get("drawing"));
            drawing
                .into_iter()
                .chain(state_drawings)
                .any(|d| picture_names(d).any(|f| f == file))
        });
        if !named {
            return None;
        }
        let bytes = match w.source {
            Source::BuiltIn => PUBLIC
                .get_file(format!("widgets/images/{file}"))?
                .contents()
                .to_vec(),
            Source::Player => {
                let path = self.folder.as_deref()?.join(id).join(file);
                let meta = std::fs::symlink_metadata(&path).ok()?;
                if !meta.is_file() || meta.len() > images::MAX_IMAGE_BYTES {
                    return None;
                }
                std::fs::read(path).ok()?
            }
        };
        let kind = images::check_bytes(file, &bytes).ok()?;
        Some((kind, bytes))
    }

    /// One PNG or WebP picture or mask a loaded drawing names, read afresh: a built-in one from
    /// the app, a player's from the images folder beside their types.json.
    pub fn look_image(&self, drawing: &str, file: &str) -> Option<(images::Kind, Vec<u8>)> {
        let loaded = self.snapshot();
        let d = loaded.v3.layers.drawings.get(drawing)?;
        images::rasters(&d.json)
            .chain(images::masks(&d.json).map(|(_, f)| f))
            .chain(images::files(&d.json).map(|(_, f)| f))
            .find(|f| *f == file)?;
        let bytes = match d.source {
            Source::BuiltIn => PUBLIC
                .get_file(format!("widgets/images/{file}"))?
                .contents()
                .to_vec(),
            Source::Player => {
                let path = self.folder.as_deref()?.parent()?.join(IMAGES).join(file);
                let meta = std::fs::symlink_metadata(&path).ok()?;
                if meta.file_type().is_symlink() || meta.len() > images::MAX_IMAGE_BYTES {
                    return None;
                }
                std::fs::read(path).ok()?
            }
        };
        let kind = images::check_bytes(file, &bytes).ok()?;
        Some((kind, bytes))
    }

    /// What a press on a placed widget does: `look` is its type choice (or a format 2 look name a
    /// board was saved with), `control` and `state` what the page's press area names (`next` for
    /// the state after the one shown); a press area id alone finds them in the type's drawing.
    pub fn resolve_press(
        &self,
        widget: &str,
        look: &str,
        control: Option<&str>,
        state: Option<&str>,
        area: Option<&str>,
    ) -> Result<Pressed, String> {
        let loaded = self.snapshot();
        let v3 = &loaded.v3;
        let w = v3
            .widget(widget)
            .ok_or_else(|| format!("No widget \"{widget}\""))?;
        let choice = v3
            .board_choice(widget, look)
            .or(w.default.as_deref())
            .and_then(|c| w.choice(c))
            .ok_or_else(|| format!("{widget} offers no type \"{look}\""))?;
        let from_area = area
            .and_then(|a| press_area(&v3.layers, &choice.type_json, a))
            .unwrap_or_default();
        let control = control.or(from_area.0.as_deref()).unwrap_or(format3::MAIN);
        let state = state.or(from_area.1.as_deref()).unwrap_or(format3::NEXT);
        let ctl = choice
            .controls
            .iter()
            .find(|c| c.name == control)
            .ok_or_else(|| format!("{} has no control \"{control}\"", choice.type_id))?;
        let key = format!("{widget}|{}|{control}", choice.id);
        let (state, send) = if state == format3::NEXT {
            match ctl.next_send() {
                Some(send) => {
                    let one = ctl.states.iter().filter(|s| s.can).count() == 1;
                    let name = ctl
                        .states
                        .iter()
                        .find(|s| one && s.can)
                        .map(|s| s.name.clone());
                    (name, send)
                }
                None => {
                    let last = self.last_press(&key);
                    let s = next_after(ctl, last.as_deref())
                        .ok_or_else(|| format!("{} has nothing to press", choice.type_id))?;
                    (Some(s.name.clone()), s.send.clone())
                }
            }
        } else {
            let s = ctl
                .state(state)
                .filter(|s| s.can)
                .ok_or_else(|| format!("{} has no state \"{state}\" to press", choice.type_id))?;
            (Some(s.name.clone()), s.send.clone())
        };
        Ok(Pressed {
            key,
            state,
            send,
            in_seat: ctl.in_seat,
            sequence: w.sequence.clone(),
        })
    }

    /// A control's last press: the state it entered.
    pub fn last_press(&self, key: &str) -> Option<String> {
        self.last_press
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned()
    }

    pub fn set_last_press(&self, key: &str, state: &str) {
        let changed = self
            .last_press
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.to_owned(), state.to_owned())
            .as_deref()
            != Some(state);
        if changed {
            self.press_changes.send_modify(|n| *n += 1);
        }
    }

    /// An action sent outside a widget (from a Stream Deck, say): every control whose state sends
    /// it as written shows that state as its last press.
    pub fn record_sent(&self, action: &str) {
        let loaded = self.snapshot();
        let mut found = Vec::new();
        for w in &loaded.v3.widgets {
            for c in &w.choices {
                for ctl in &c.controls {
                    let sent = ctl
                        .states
                        .iter()
                        .find(|s| matches!(&s.send, Assigned::Action { action: a } if a == action));
                    if let Some(s) = sent {
                        found.push((format!("{}|{}|{}", w.id, c.id, ctl.name), s.name.clone()));
                    }
                }
            }
        }
        for (key, state) in found {
            self.set_last_press(&key, &state);
        }
    }

    /// Ticks after every press that changed a control's last press.
    pub fn subscribe_presses(&self) -> watch::Receiver<u64> {
        self.press_changes.subscribe()
    }

    /// Each control's last press, by `<widget>|<choice>|<control>`, for the values every page
    /// reads, so a board and a companion show the same. Out of a ship's seat (`seated` false) a
    /// control that works only in a seat forgets it.
    pub fn press_states(&self, seated: bool) -> Value {
        let loaded = self.snapshot();
        let mut last = self
            .last_press
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !seated {
            last.retain(|key, _| control_of(&loaded.v3, key).is_some_and(|c| !c.in_seat));
        }
        Value::Object(
            last.iter()
                .map(|(k, s)| (k.clone(), Value::from(s.clone())))
                .collect(),
        )
    }

    /// For each state whose hold follows the game's reading, by
    /// `<widget>|<choice>|<control>|<state>`: the action it would send now when that action is
    /// set to hold (the page times the hold for it), else false. `position` reads a data's
    /// reported position.
    pub fn press_holds(&self, position: &dyn Fn(&str) -> Option<String>) -> Value {
        let loaded = self.snapshot();
        let layers = &loaded.v3.layers;
        let mut out = Map::new();
        for w in &loaded.v3.widgets {
            for c in &w.choices {
                for ctl in &c.controls {
                    let next = ctl.next_send();
                    let states = ctl
                        .states
                        .iter()
                        .filter(|s| s.hold_follows)
                        .map(|s| (s.name.as_str(), &s.send))
                        .chain(next.as_ref().map(|n| (format3::NEXT, n)));
                    for (name, send) in states {
                        if !hold_follows(layers, send) {
                            continue;
                        }
                        let held = sends_now(layers, send, position).filter(|a| layers.holds(a));
                        out.insert(
                            format!("{}|{}|{}|{name}", w.id, c.id, ctl.name),
                            held.map_or(Value::Bool(false), Value::from),
                        );
                    }
                }
            }
        }
        Value::Object(out)
    }
}

/// The control a `<widget>|<choice>|<control>` key names.
fn control_of<'a>(v3: &'a format3::Loaded, key: &str) -> Option<&'a Control> {
    let mut parts = key.splitn(3, '|');
    let (w, c, ctl) = (parts.next()?, parts.next()?, parts.next()?);
    v3.widget(w)?
        .choice(c)?
        .controls
        .iter()
        .find(|x| x.name == ctl)
}

/// The control and state a press area of the type's drawing names, by its id.
fn press_area(
    layers: &format3::Layers,
    t: &Value,
    area: &str,
) -> Option<(Option<String>, Option<String>)> {
    let drawing = layers.drawing_of(t)?;
    let a = drawing
        .get("press")?
        .as_array()?
        .iter()
        .find(|a| a.get("id").and_then(Value::as_str) == Some(area))?;
    let text = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_owned);
    Some((text("control"), text("state")))
}

/// The state after `last` in the control's order that sends something, from its first state
/// when nothing was pressed.
fn next_after<'a>(ctl: &'a Control, last: Option<&str>) -> Option<&'a format3::StateSend> {
    let at = last
        .and_then(|l| ctl.states.iter().position(|s| s.name == l))
        .unwrap_or(0);
    let n = ctl.states.len();
    (1..=n).map(|i| &ctl.states[(at + i) % n]).find(|s| s.can)
}

/// A flip or a next whose actions differ in hold.
fn hold_follows(layers: &format3::Layers, send: &Assigned) -> bool {
    if !matches!(send, Assigned::Flip { .. } | Assigned::Next { .. }) {
        return false;
    }
    let holds: Vec<bool> = format3::may_send(layers, send)
        .iter()
        .map(|a| layers.holds(a))
        .collect();
    holds.contains(&true) && holds.contains(&false)
}

/// The action a send makes now, with `position` reading a data's reported position.
pub fn sends_now(
    layers: &format3::Layers,
    send: &Assigned,
    position: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let cat = catalog::current();
    let set_of = |data: &str, to: &str| cat.find_mode(data)?.position(to)?.set.clone();
    match send {
        Assigned::Action { action } => Some(action.clone()),
        Assigned::Set { action, .. } => action.clone(),
        Assigned::Flip { data } => set_of(data, flip_of(&position(data)?)),
        Assigned::Next { data } => match position(data) {
            Some(now) => next_position(&cat.find_mode(data)?, &now)?.set.clone(),
            None => layers.data.get(data)?.str("toggle").map(str::to_owned),
        },
        _ => None,
    }
}

/// A mode's next settable position after `now`, in its order.
pub fn next_position<'a>(
    mode: &'a ModeDef,
    now: &str,
) -> Option<&'a sc_core::engine::modes::Position> {
    mode.next_after(now)
}

/// The other side of a switch.
pub fn flip_of(now: &str) -> &'static str {
    if now == sc_core::engine::ON {
        sc_core::engine::OFF
    } else {
        sc_core::engine::ON
    }
}

/// The shipped files in `shipped_dir` (`shipped/` beside the exe) and the player's catalog folder
/// first, then the retire rows, the theme files and the four format 3 layers (the player's in
/// the settings folder beside `widgets/`), attached to the catalog so they are installed as one.
/// The player's actions.json holds and inSeat reach the catalog, so every press obeys them. A
/// shipped file that does not read keeps what it gave in `last`. Nothing is installed.
pub(crate) fn read_all(
    shipped_dir: Option<&Path>,
    folder: Option<&Path>,
    last: Option<&Catalog>,
    owner: u64,
) -> Catalog {
    let settings = folder.and_then(Path::parent);
    let last_loaded = last.and_then(loaded_of);
    let mut catalog = Catalog::load(shipped_dir, settings, last);
    let mut fallbacks = catalog.shipped.fallbacks.clone();
    let last_retire = last_loaded.as_ref().map(|l| &*l.retire);
    let retire = Arc::new(Retire::read(shipped_dir, last_retire, &mut fallbacks));
    let last_shipped = last_loaded.as_ref().map(|l| l.shipped3.as_slice());
    let shipped3 = Arc::new(shipped_format3(shipped_dir, last_shipped, &mut fallbacks));
    let (v3, companion) = format3_of(&shipped3, folder);
    let mut theme_errors = Vec::new();
    let last_themes = last_loaded.as_ref().map(|l| &*l.themes);
    let mut themes = themes::read_files(
        shipped_dir,
        settings,
        last_themes,
        &mut fallbacks,
        &mut theme_errors,
    );
    themes::add_format3(&mut themes, &v3.layers, &mut theme_errors);
    take_player_entries(&mut catalog, &v3.layers, last);
    let errors: Vec<LoadError> = catalog_errors(&catalog.player)
        .chain(theme_errors)
        .collect();
    let player_catalog = settings.map_or(0, |s| {
        let dir = s.join(sc_core::engine::player::FOLDER);
        let names = [
            sc_core::engine::player::SCHEMA_ADDITIONS_FILE,
            sc_core::engine::player::GROUPS_FILE,
        ];
        names.iter().filter(|n| dir.join(n).is_file()).count()
    });
    let files_read = shipped::CATALOG.len()
        + retire.files.len()
        + themes.shipped.len()
        + themes.player.len()
        + player_catalog
        + v3.files_read;
    let loaded = Loaded {
        errors,
        owner,
        fallbacks,
        retire,
        themes: Arc::new(themes),
        files_read,
        shipped3,
        v3,
        companion,
    };
    catalog.attached = Some(Arc::new(loaded));
    catalog
}

/// The player's own entries in actions.json (an action or data entry added, or a shipped one
/// changed), as the core's player catalog, beside the catalog folder's groups and schema
/// additions: so a press from anywhere (the bezel, a Stream Deck, a sequence step) and every
/// reading of telemetry obey them. A shipped entry the player changed goes whole, without its
/// `shareable` unless the player wrote it, so a mended path is not offered to the fleet until
/// the player says (decision K).
fn take_player_entries(catalog: &mut Catalog, layers: &format3::Layers, last: Option<&Catalog>) {
    let mine = |entries: &'_ std::collections::BTreeMap<String, format3::Entry>| {
        entries
            .iter()
            .filter(|(_, e)| e.source == Source::Player || e.overridden)
            .map(|(id, e)| {
                let mut json = e.json.clone();
                if e.source == Source::BuiltIn {
                    // The game's own flag, never a file's.
                    json.remove("holdable");
                    if !e.written.iter().any(|k| k == "shareable") {
                        json.remove("shareable");
                    }
                }
                (id.clone(), json)
            })
            .collect::<Vec<_>>()
    };
    let (actions, data) = (mine(&layers.actions), mine(&layers.data));
    let split = sc_core::format3::Split::of(
        actions.iter().map(|(k, v)| (k, v)),
        data.iter().map(|(k, v)| (k, v)),
        &layers.enum_texts,
    );
    let last = last.map(|l| &l.player);
    let mut from_file = player::from_format3(&catalog.shipped, &split, last);
    let folder = &mut catalog.player;
    from_file.groups = std::mem::take(&mut folder.groups);
    from_file.additions = std::mem::take(&mut folder.additions);
    from_file.errors.splice(0..0, folder.errors.drain(..));
    catalog.player = from_file;
}

/// The widgets and retire rows read with `cat`, when a library read it.
pub fn loaded_of(cat: &Catalog) -> Option<Arc<Loaded>> {
    cat.attached::<Loaded>()
}

fn attached(cat: &Catalog) -> Arc<Loaded> {
    loaded_of(cat).expect("a library's catalog has its widgets attached")
}

fn catalog_errors(catalog: &PlayerCatalog) -> impl Iterator<Item = LoadError> + '_ {
    catalog.errors.iter().map(|e| LoadError {
        file: e.file.clone(),
        key: e.key.clone(),
        reason: e.reason.clone(),
    })
}

/// The shipped format 3 files: each one beside the exe (`shipped/format3/`) where it is there,
/// the copy built in otherwise. One that is there but is not JSON gives what it gave at the last
/// load (`last`), else the copy built in, and is listed in `fallbacks`.
fn shipped_format3(
    shipped_dir: Option<&Path>,
    last: Option<&[format3::File]>,
    fallbacks: &mut Vec<Fallback>,
) -> Vec<format3::File> {
    let dir = shipped_dir.map(|d| d.join(format3::SHIPPED_FOLDER));
    format3::embedded()
        .into_iter()
        .map(|built_in| {
            let Some(path) = dir.as_ref().map(|d| d.join(&built_in.rel)) else {
                return built_in;
            };
            let read = match std::fs::read(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return built_in,
                Err(e) => Err(("does not read", e.to_string())),
                Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                    Ok(_) => Ok(bytes),
                    Err(e) => Err(("is not JSON", e.to_string())),
                },
            };
            match read {
                Ok(bytes) => format3::File {
                    rel: built_in.rel,
                    bytes,
                },
                Err((what, detail)) => {
                    let kept = last.and_then(|l| l.iter().find(|f| f.rel == built_in.rel));
                    let stood_in = if kept.is_some() {
                        StoodIn::LastGood
                    } else {
                        StoodIn::BuiltIn
                    };
                    let (detail, place) = split_place(&detail);
                    let file = format!("shipped/{}/{}", format3::SHIPPED_FOLDER, built_in.rel);
                    // actions.json is the core's catalog too, which has named it already.
                    if !fallbacks.iter().any(|f| f.file == file) {
                        fallbacks.push(Fallback {
                            file,
                            place,
                            reason: format!("{what}: {detail}"),
                            stood_in,
                        });
                    }
                    kept.cloned().unwrap_or(built_in)
                }
            }
        })
        .collect()
}

/// serde's " at line N column M" as "line N, column M".
fn split_place(detail: &str) -> (String, String) {
    let place = detail.rsplit_once(" at line ").and_then(|(head, tail)| {
        let (line, column) = tail.split_once(" column ")?;
        let (line, column): (u64, u64) = (line.parse().ok()?, column.parse().ok()?);
        Some((head.to_owned(), format!("line {line}, column {column}")))
    });
    place.unwrap_or_else(|| (detail.to_owned(), String::new()))
}

/// The format 3 load: the player's files sit in the folder above their `widgets` folder.
/// The shipped files with the player's, as this PC loads them, and, when the list would pass
/// [`MAX_LIST_BYTES`], as a companion gets them.
fn format3_of(
    shipped: &[format3::File],
    folder: Option<&Path>,
) -> (Arc<format3::Loaded>, Option<Arc<format3::Loaded>>) {
    let root = folder
        .filter(|f| f.file_name().is_some_and(|n| n == FOLDER))
        .and_then(Path::parent);
    let mut early = Vec::new();
    let player = root.map_or_else(Vec::new, |r| format3::player_files(r, &mut early));
    let with = |files: &[&format3::File]| {
        let files: Vec<format3::File> = files.iter().map(|&f| f.clone()).collect();
        let mut loaded = format3::load(shipped, &files);
        loaded.report.splice(0..0, early.iter().cloned());
        loaded
    };
    let mut here = with(&player.iter().collect::<Vec<_>>());
    if list_bytes(&here) <= MAX_LIST_BYTES {
        return (Arc::new(here), None);
    }
    // In load order: each file that still fits is kept, one that would pass the cap left out.
    // A file's share is what it adds to the list here; the companion's load then checks it.
    let mut used = list_bytes(&with(&[]));
    let mut kept: Vec<&format3::File> = Vec::new();
    let mut left_out = Vec::new();
    for f in &player {
        let share = share_of(&here, &f.rel);
        if used + share <= MAX_LIST_BYTES {
            used += share;
            kept.push(f);
        } else {
            left_out.push(f.rel.clone());
        }
    }
    let mut there = with(&kept);
    while list_bytes(&there) > MAX_LIST_BYTES {
        let Some(last) = kept.pop() else { break };
        left_out.push(last.rel.clone());
        there = with(&kept);
    }
    left_out.sort_by_key(|rel| player.iter().position(|f| f.rel == *rel));
    for rel in &left_out {
        here.report.push(format3::Fault::file(
            format3::Level::Note,
            rel,
            NOT_SENT_HERE,
        ));
        there.report.push(format3::Fault::file(
            format3::Level::Refused,
            rel,
            NOT_SENT_THERE,
        ));
    }
    (Arc::new(here), Some(Arc::new(there)))
}

/// The picture files a drawing's `images` and `masks` name: a file name, or a read raster.
fn picture_names(drawing: &Value) -> impl Iterator<Item = &str> {
    let images = drawing
        .get("images")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(_, p)| p.as_str().or_else(|| p.get(images::RASTER)?.as_str()));
    images.chain(images::masks(drawing).map(|(_, f)| f))
}

/// What one player file adds to the list: its widgets and its fonts, themes, drawings and types.
fn share_of(v3: &format3::Loaded, rel: &str) -> usize {
    let len = |v: &Value| serde_json::to_vec(v).map_or(usize::MAX, |b| b.len()) + 1;
    let widgets = v3
        .widgets
        .iter()
        .filter(|w| w.file == rel)
        .map(|w| len(&crate::json::to_js_value(w)));
    let l = &v3.layers;
    let owned = [&l.fonts, &l.themes, &l.drawings, &l.types]
        .into_iter()
        .flat_map(|m| m.values())
        .filter(|o| o.file == rel)
        .map(|o| len(&o.json) + o.id.len() + 3);
    widgets.chain(owned).sum()
}

/// The list a companion gets: the format 3 model, as sent.
pub fn list_bytes(v3: &format3::Loaded) -> usize {
    serde_json::to_vec(&format3::model(v3, &|_| false)).map_or(usize::MAX, |b| b.len())
}

/// A plain id: 1 to 40 lower-case letters, digits and dashes, starting with a letter or digit.
pub fn is_plain_id(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The prefix of a sequence widget's id.
pub const SEQUENCE_PREFIX: &str = "seq.";
/// The prefix of a list's widget id.
pub const LIST_PREFIX: &str = "list.";

/// A widget id as a board names it.
pub fn is_widget_id(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// A type choice's id, as a board saves it in `look` (format 2's look names fit the same).
pub fn is_look_name(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The type choice a widget opens on: its default, else its first.
pub fn default_look_of(id: &str) -> Option<String> {
    let loaded = loaded_of(&catalog::current())?;
    let w = loaded.v3.widget(id)?;
    w.default
        .clone()
        .filter(|d| w.choice(d).is_some())
        .or_else(|| w.choices.first().map(|c| c.id.clone()))
}

pub const APP_LINK: &str = "app.link";
pub const APP_IN_SHIP: &str = "app.in_ship";
pub const APP_SEQUENCE_RUNNING: &str = "app.sequence_running";
pub const APP_RECORDING: &str = "app.recording";

/// A value the app gives from its own state, beside the catalog's. None is shared with the fleet.
pub struct AppValue {
    pub id: &'static str,
    pub label: &'static str,
    pub short: &'static str,
    /// Its data kind.
    pub kind: &'static str,
}

/// The app's own values, as a widget or a panel slot reads them: the link (LIVE, WAITING, IDLE;
/// on while frames arrive), in a ship, the sequence running ("<name>: step n/m", on while one
/// runs), recording (on while the app records telemetry) and the player's life.
pub const APP_VALUES: &[AppValue] = &[
    AppValue {
        id: APP_LINK,
        label: "Game link",
        short: "LINK",
        kind: "flag",
    },
    AppValue {
        id: APP_IN_SHIP,
        label: "In a ship",
        short: "SHIP",
        kind: "flag",
    },
    AppValue {
        id: APP_SEQUENCE_RUNNING,
        label: "Sequence running",
        short: "SEQ",
        kind: "flag",
    },
    AppValue {
        id: APP_RECORDING,
        label: "Recording",
        short: "REC",
        kind: "flag",
    },
    AppValue {
        id: crate::fleet::card::LIFE_VALUE,
        label: "Life",
        short: "LIFE",
        kind: "state",
    },
];

pub fn app_value(id: &str) -> Option<&'static AppValue> {
    APP_VALUES.iter().find(|v| v.id == id)
}

/// GET /api/widgets and `widgets.get`: the format 3 model, what failed to load, the modes a
/// board may bind, the app's icons and every value's scale.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WidgetsModel {
    pub format: u64,
    pub errors: Vec<LoadError>,
    /// The shipped files beside the exe that did not read, so the exe's own copy is used.
    pub fallbacks: Vec<LoadError>,
    /// The modes a board may bind: the built-in modes, the built-in toggles as modes of two
    /// positions (on, off), then the player catalog's modes and toggles.
    pub states: Vec<ModeDef>,
    /// The app's own icons as geometry, for `icon` layers that use `name`.
    #[serde(rename = "appIcons")]
    pub app_icons: &'static Map<String, Value>,
    /// The four layers, the widgets resolved, the generated ones as a compact list, the add
    /// list's headings and the load report.
    pub format3: Value,
    /// Every catalog value's scale, by value id: its range, bands, step, decimals and unit.
    pub scales: Map<String, Value>,
    /// The JSON files the last load read.
    #[serde(rename = "filesRead")]
    pub files_read: usize,
    /// This PC's files that load here but are left out of the list a companion gets.
    #[serde(rename = "notSent")]
    pub not_sent: Vec<LoadError>,
}

/// pages/icons through the converter; an icon it refuses is left out.
static APP_ICONS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    PUBLIC
        .get_dir("icons")
        .into_iter()
        .flat_map(|d| d.files())
        .filter_map(|f| {
            let name = f.path().file_name()?.to_str()?.strip_suffix(".svg")?;
            let icon = svg::convert(f.contents()).ok()?;
            Some((name.to_owned(), crate::json::to_js_value(&icon)))
        })
        .collect()
});

/// Every catalog value's scale as the page reads it, by value id: the catalog's scale with the
/// unit its dial shows (a percentage's is %).
fn scales() -> Map<String, Value> {
    let cat = catalog::current();
    cat.values()
        .iter()
        .chain(&cat.player.values)
        .filter_map(|def| {
            let mut sent = crate::json::to_js_value(def.scale.as_ref()?);
            let percent = def.kind == sc_core::state::ValueKind::Percent || def.fraction_as_percent;
            if let Some(unit) = def.unit.as_deref().or(percent.then_some("%")) {
                sent["unit"] = unit.into();
            }
            Some((def.id.clone(), sent))
        })
        .collect()
}

/// The format 3 model with what the add list and the board read beside it: the headings'
/// order, the value aliases and the board's retire rows.
fn model3(loaded: &Loaded, companion: bool) -> Value {
    let mut m = format3::model(loaded.v3_for(companion), &|_| false);
    let groups = catalog::current().groups();
    let shown = groups.as_shown();
    m["groups"] = json!({
        "order": shown.order,
        "last": shown.last,
        "actions": shown.shown(groups::ACTIONS),
        "categories": shown.categories,
    });
    m["aliases"] = catalog::current()
        .value_aliases()
        .iter()
        .map(|(v, of)| (v.clone(), Value::from(of.clone())))
        .collect::<Map<String, Value>>()
        .into();
    m["migrations"] = loaded
        .retire
        .rows
        .iter()
        .map(|r| json!([r.kind, r.look, r.of, r.widget, r.to, r.title, r.word]))
        .collect::<Vec<_>>()
        .into();
    m
}

/// The model this PC's page gets, or with `companion` a companion's.
pub fn model(loaded: &Loaded, companion: bool) -> WidgetsModel {
    WidgetsModel {
        format: format3::FORMAT,
        errors: loaded.errors.clone(),
        fallbacks: loaded
            .fallbacks
            .iter()
            .map(|f| LoadError {
                file: f.file.clone(),
                key: f.place.clone(),
                reason: format!("{}; {}", f.reason, f.stood_in.words()),
            })
            .collect(),
        states: catalog::current().all_modes(),
        app_icons: &APP_ICONS,
        format3: model3(loaded, companion),
        scales: scales(),
        files_read: loaded.files_read,
        not_sent: if companion {
            Vec::new()
        } else {
            loaded
                .v3
                .report
                .iter()
                .filter(|f| f.reason == NOT_SENT_HERE)
                .map(|f| LoadError {
                    file: f.file.clone(),
                    key: String::new(),
                    reason: f.reason.clone(),
                })
                .collect()
        },
    }
}

/// The model as this PC's page gets it, or with `companion` a companion's, which a file past
/// [`MAX_LIST_BYTES`] is left out of.
pub async fn page_model(library: &WidgetLibrary, companion: bool) -> WidgetsModel {
    page_model_in(&library.current(), companion)
}

/// [`page_model`] read from the snapshot `cat`.
pub fn page_model_in(cat: &Arc<Catalog>, companion: bool) -> WidgetsModel {
    let loaded = attached(cat);
    catalog::reading(cat, || model(&loaded, companion))
}

/// `widgets3.get`: the format 3 model alone.
pub fn page_model3(library: &WidgetLibrary, companion: bool) -> Value {
    let cat = library.current();
    let loaded = attached(&cat);
    catalog::reading(&cat, || model3(&loaded, companion))
}

/// One format 3 widget whole, for a generated widget the page has only in the compact list.
pub fn widget3_page_model(library: &WidgetLibrary, id: &str, companion: bool) -> Option<Value> {
    let cat = library.current();
    let loaded = attached(&cat);
    loaded
        .v3_for(companion)
        .widget(id)
        .map(crate::json::to_js_value)
}

/// The player's own sequence widgets that loaded, as the engine runs them by lasting id: the
/// steps the loader checked.
pub fn player_sequences(library: &WidgetLibrary) -> Vec<sc_core::engine::Sequence> {
    let cat = library.current();
    sequences_of(&attached(&cat).v3, Source::Player)
}

/// The sequence widgets from `source` that loaded, with the steps the loader checked.
pub(crate) fn sequences_of(v3: &format3::Loaded, source: Source) -> Vec<sc_core::engine::Sequence> {
    v3.widgets
        .iter()
        .filter(|w| w.source == source)
        .filter_map(|w| {
            Some(sc_core::engine::Sequence {
                id: w.sequence.clone()?,
                name: w.name.clone(),
                built_in: None,
                steps: w.steps()?.iter().map(engine_step).collect(),
            })
        })
        .collect()
}

/// A loaded step as the engine runs it. An on or off of a switch the core reads, and NAV or SCM,
/// keep the engine's own steps (which wait for a first report); any other position is set by its
/// own action.
fn engine_step(s: &format3::Step) -> sc_core::engine::Step {
    use sc_core::engine::{OnOff, Step, TargetMode};
    let cat = catalog::current();
    match s {
        format3::Step::Action { action } => Step::Action {
            action: action.clone(),
        },
        format3::Step::Pause { seconds } => Step::Pause { seconds: *seconds },
        format3::Step::Next { data } => Step::Next { data: data.clone() },
        format3::Step::Set { data, position } => {
            let toggle = |to| Step::Set {
                toggle: data.clone(),
                to,
                timeout_s: None,
            };
            let mode = |to| Step::Mode {
                to,
                timeout_s: None,
            };
            let read = cat.reading_toggle(data).is_some();
            match (data.as_str(), position.as_str()) {
                ("master_mode", "nav") => mode(TargetMode::Nav),
                ("master_mode", "scm") => mode(TargetMode::Scm),
                (_, "on") if read => toggle(OnOff::On),
                (_, "off") if read => toggle(OnOff::Off),
                _ => Step::Position {
                    data: data.clone(),
                    position: position.clone(),
                },
            }
        }
    }
}

/// Follows widget reloads: the player's sequence widgets go to the engine's sequence store.
pub async fn follow_sequences(
    widgets: Arc<WidgetLibrary>,
    core: Arc<sc_core::ControlCore>,
    mut closing: watch::Receiver<bool>,
) {
    let mut changes = widgets.subscribe();
    loop {
        core.sequences()
            .set_widget_sequences(player_sequences(&widgets));
        tokio::select! {
            changed = changes.changed() => if changed.is_err() { return },
            _ = closing.changed() => return,
        }
    }
}

/// Until closing: each port lock action the game took reaches the controls that show the last
/// one sent.
pub async fn follow_sent(
    widgets: Arc<WidgetLibrary>,
    mut sent: watch::Receiver<Option<&'static str>>,
    mut closing: watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            changed = sent.changed() => {
                if changed.is_err() {
                    return;
                }
                let action = *sent.borrow_and_update();
                if let Some(action) = action {
                    widgets.record_sent(action);
                }
            }
            _ = closing.changed() => return,
        }
    }
}
