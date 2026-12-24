//! The catalog the app reads now: the shipped files beside the exe (else the copies built in) and
//! the player's catalog folder, as one snapshot. Reload reads both again and swaps the snapshot
//! whole, so a reader that takes one snapshot per request or frame never sees half of each.

use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use sc_game::GameAction;

use crate::engine::actions::{self, ActionEntry};
use crate::engine::catalog::ToggleDef;
use crate::engine::lists::{self, ListDef};
use crate::engine::modes::{self, ModeDef};
use crate::engine::player::{self, PlayerCatalog};
use crate::format3::Split;
use crate::groups::{self, Groups};
use crate::shipped::{self, Fallback};
use crate::state::values::{self, ValueDef};

/// What the shipped catalog files give, as last read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shipped {
    pub values: Vec<ValueDef>,
    /// The values marked `aliasOf` a toggle or mode, as (value id, the other's id).
    pub aliases: Vec<(String, String)>,
    pub toggles: Vec<ToggleDef>,
    pub modes: Vec<ModeDef>,
    pub actions: Vec<ActionEntry>,
    /// The game's 5.0 action list, without what is never offered.
    pub game_actions: Vec<GameAction>,
    /// The game's English name for an action, where it has one.
    pub action_names: HashMap<String, String>,
    pub lists: Vec<ListDef>,
    /// The add list's headings: their order and words.
    pub groups: Groups,
    /// Each shipped file beside the exe that was there but did not load, and what stood in.
    pub fallbacks: Vec<Fallback>,
    value_index: HashMap<String, usize>,
}

impl Shipped {
    /// The copies built into the exe.
    pub fn built_in() -> Self {
        Self::load(None, None)
    }

    /// The shipped files in `folder` (`shipped/` beside the exe), each file that does not read
    /// keeping what it gave in `last`.
    pub fn load(folder: Option<&Path>, last: Option<&Shipped>) -> Self {
        let mut fallbacks = Vec::new();
        let Read {
            values,
            aliases,
            toggles,
            modes,
            actions,
            lists,
        } = shipped::load_from(
            folder,
            shipped::ACTIONS,
            Read::parse,
            last.map(Read::of),
            &mut fallbacks,
        );
        let action_names = shipped::load_from(
            folder,
            shipped::ACTION_NAMES,
            actions::parse_action_names,
            last.map(|l| l.action_names.clone()),
            &mut fallbacks,
        );
        let groups = shipped::load_from(
            folder,
            shipped::GROUPS,
            groups::parse_shipped,
            last.map(|l| l.groups.clone()),
            &mut fallbacks,
        );
        let value_index = values
            .iter()
            .enumerate()
            .map(|(i, v)| (v.id.clone(), i))
            .collect();
        Self {
            game_actions: actions::game_actions_of(&actions),
            values,
            aliases,
            toggles,
            modes,
            actions,
            action_names,
            lists,
            groups,
            fallbacks,
            value_index,
        }
    }

    pub fn value_def(&self, id: &str) -> Option<&ValueDef> {
        self.value_index.get(id).map(|&i| &self.values[i])
    }

    pub fn toggle_by_id(&self, id: &str) -> Option<&ToggleDef> {
        self.toggles.iter().find(|t| t.id == id)
    }

    pub fn mode_by_id(&self, id: &str) -> Option<&ModeDef> {
        self.modes.iter().find(|m| m.id == id)
    }

    pub fn game_action(&self, name: &str) -> Option<&GameAction> {
        self.game_actions.iter().find(|a| a.name == name)
    }

    /// Paths the app's own toggles and modes read: a file's state may not read one as something
    /// else (the master mode above all, which the app sets by its own rules).
    pub fn state_path(&self, path: &str) -> bool {
        path == crate::engine::MASTER_MODE.path
            || self.toggles.iter().any(|t| t.path == path)
            || self.modes.iter().any(|m| m.path == path)
    }
}

/// What the shipped actions.json gives the core: its actions and data, in the lists the core reads.
struct Read {
    values: Vec<ValueDef>,
    aliases: Vec<(String, String)>,
    toggles: Vec<ToggleDef>,
    modes: Vec<ModeDef>,
    actions: Vec<ActionEntry>,
    lists: Vec<ListDef>,
}

impl Read {
    fn parse(text: &str) -> Result<Self, String> {
        let split = Split::of_file(text)?;
        if let Some((id, why)) = split.unplaced.first() {
            return Err(format!("data.{id} {why}"));
        }
        let (values, aliases) = values::parse_shipped(&split.values_text())?;
        let (toggles, modes) = modes::parse_shipped(&split.states_text())?;
        Ok(Self {
            values,
            aliases,
            toggles,
            modes,
            actions: actions::parse_actions(&split.actions_text())?,
            lists: lists::parse_lists(&split.lists_text())?,
        })
    }

    fn of(shipped: &Shipped) -> Self {
        Self {
            values: shipped.values.clone(),
            aliases: shipped.aliases.clone(),
            toggles: shipped.toggles.clone(),
            modes: shipped.modes.clone(),
            actions: shipped.actions.clone(),
            lists: shipped.lists.clone(),
        }
    }
}

/// The shipped catalog and the player's, read together; empty by default. `attached` is what the
/// app loaded with them from the same files (the service's widgets and retire rows), so one swap
/// installs all of it and no reader sees half old and half new.
#[derive(Clone, Default)]
pub struct Catalog {
    pub shipped: Arc<Shipped>,
    pub player: PlayerCatalog,
    pub attached: Option<Arc<dyn Any + Send + Sync>>,
}

impl fmt::Debug for Catalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Catalog")
            .field("shipped", &self.shipped)
            .field("player", &self.player)
            .field("attached", &self.attached.is_some())
            .finish()
    }
}

impl Catalog {
    /// The shipped catalog in `folder` and the player's catalog folder in `settings`; a shipped
    /// file that does not read keeps what it gave in `last`. The player's actions and data are
    /// the service's to add ([`player::from_format3`]), read with the rest of format 3.
    pub fn load(folder: Option<&Path>, settings: Option<&Path>, last: Option<&Catalog>) -> Self {
        let shipped = Arc::new(Shipped::load(folder, last.map(|l| &*l.shipped)));
        let player = player::load(settings);
        Self {
            shipped,
            player,
            attached: None,
        }
    }

    /// The copies built into the exe, with no player catalog.
    pub fn built_in() -> Self {
        Self {
            shipped: Arc::new(Shipped::built_in()),
            player: PlayerCatalog::default(),
            attached: None,
        }
    }

    /// The same shipped catalog with another player's catalog.
    pub fn with_player(&self, player: PlayerCatalog) -> Self {
        Self {
            shipped: Arc::clone(&self.shipped),
            player,
            attached: self.attached.clone(),
        }
    }

    /// What was attached, as `T`.
    pub fn attached<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        Arc::clone(self.attached.as_ref()?).downcast().ok()
    }
}

static CURRENT: LazyLock<RwLock<Arc<Catalog>>> = LazyLock::new(|| {
    let catalog = Catalog::load(shipped::folder(), None, None);
    RwLock::new(Arc::new(catalog))
});

thread_local! {
    /// What this thread reads in place of the installed catalog: one being loaded, or a unit
    /// test's own, so tests that install one do not see each other's.
    static HERE: std::cell::RefCell<Option<Arc<Catalog>>> = const { std::cell::RefCell::new(None) };
}

/// `f`, reading `catalog` on this thread: what is loaded alongside a catalog (the widget files)
/// is checked against it before it is installed.
pub fn reading<R>(catalog: &Arc<Catalog>, f: impl FnOnce() -> R) -> R {
    let before = HERE.with(|c| c.replace(Some(Arc::clone(catalog))));
    let result = f();
    HERE.with(|c| *c.borrow_mut() = before);
    result
}

/// For a unit test: this thread reads `catalog` from now on.
#[cfg(any(test, feature = "test-support"))]
pub fn install_on_this_thread(catalog: Catalog) {
    HERE.with(|c| *c.borrow_mut() = Some(Arc::new(catalog)));
}

/// For a unit test: this thread reads the shipped catalog with `player` from now on.
#[cfg(any(test, feature = "test-support"))]
pub fn install_player_on_this_thread(player: PlayerCatalog) {
    install_on_this_thread(current().with_player(player));
}

/// The catalog the app reads now. Take it once per request or frame.
pub fn current() -> Arc<Catalog> {
    if let Some(catalog) = HERE.with(|c| c.borrow().clone()) {
        return catalog;
    }
    Arc::clone(&CURRENT.read().unwrap_or_else(PoisonError::into_inner))
}

/// Read from now on (at start and on every Reload).
pub fn install(catalog: Arc<Catalog>) {
    *CURRENT.write().unwrap_or_else(PoisonError::into_inner) = catalog;
}
