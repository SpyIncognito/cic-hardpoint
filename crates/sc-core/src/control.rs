use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sc_game::{
    Frame, GameAction, GameApi, GameClient, LinkOptions, LinkStatus, Subscription, TelemetryLink,
};
use tokio::time::Instant;

use crate::catalog::Catalog;
use crate::engine::{
    ActionResult, Engine, EngineOptions, ModeView, OnOff, ProgressStatus, SequenceProgress,
    SequenceStore, TargetMode, ToggleView, game_action_name,
};
use crate::listeners::{ListenerGuard, Listeners, lock};
use crate::state::{Clock, ContractEvent, StateModel, StateModelOptions, ValueView};

pub struct ControlCoreOptions {
    /// The game connection; the real local API by default.
    pub game: Option<Arc<dyn GameApi>>,
    /// Where the user's sequences are kept; in memory only when `None`.
    pub sequences_file: Option<PathBuf>,
    pub engine: EngineOptions,
    /// Section age after which state is stale.
    pub stale_ms: i64,
}

impl Default for ControlCoreOptions {
    fn default() -> Self {
        Self {
            game: None,
            sequences_file: None,
            engine: EngineOptions::default(),
            stale_ms: 3000,
        }
    }
}

impl fmt::Debug for ControlCoreOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ControlCoreOptions")
            .field("sequences_file", &self.sequences_file)
            .field("engine", &self.engine)
            .field("stale_ms", &self.stale_ms)
            .finish_non_exhaustive()
    }
}

type ChangeListener = dyn Fn() + Send + Sync;
type FrameListener = dyn Fn(&Frame) + Send + Sync;
type ContractListener = dyn Fn(&ContractEvent) + Send + Sync;

/// What the link's frame callback and the change listeners share.
struct Shared {
    state: Arc<Mutex<StateModel>>,
    change_listeners: Listeners<ChangeListener>,
    frame_listeners: Listeners<FrameListener>,
    contract_listeners: Listeners<ContractListener>,
}

impl Shared {
    fn notify(&self) {
        for listener in self.change_listeners.snapshot() {
            listener();
        }
    }

    fn ingest(&self, frame: &Frame) {
        let contract = {
            let mut state = lock(&self.state);
            state.ingest(frame);
            state.take_contract_events()
        };
        // After the lock is released, so a listener can read the state back.
        for event in &contract {
            for listener in self.contract_listeners.snapshot() {
                listener(event);
            }
        }
        self.notify();
    }
}

/// The contract every surface (Stream Deck, MIP screens, UFC) uses: read state, call functions
/// by name, follow sequences. Surfaces never hold the game connection; only this core writes to
/// the game.
pub struct ControlCore {
    shared: Arc<Shared>,
    engine: Engine,
    game: Arc<dyn GameApi>,
    link: TelemetryLink,
    store: SequenceStore,
    _link_status: Subscription,
    _progress: ListenerGuard,
}

impl fmt::Debug for ControlCore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ControlCore")
            .field("engine", &self.engine)
            .field("store", &self.store)
            .finish_non_exhaustive()
    }
}

/// Wall-clock milliseconds read through tokio's clock: monotonic, and paused with it in tests.
fn runtime_clock() -> Clock {
    let start = Instant::now();
    let base = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    Arc::new(move || base + i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX))
}

impl ControlCore {
    /// # Panics
    /// Outside a tokio runtime.
    pub fn new(opts: ControlCoreOptions) -> Self {
        let game = opts
            .game
            .unwrap_or_else(|| Arc::new(GameClient::local()) as Arc<dyn GameApi>);
        let state = Arc::new(Mutex::new(StateModel::new(StateModelOptions {
            stale_ms: opts.stale_ms,
            now: runtime_clock(),
        })));
        let shared = Arc::new(Shared {
            state: Arc::clone(&state),
            change_listeners: Listeners::new(),
            frame_listeners: Listeners::new(),
            contract_listeners: Listeners::new(),
        });
        let engine = Engine::new(Arc::clone(&game), state, opts.engine);
        let link = TelemetryLink::new(
            Arc::clone(&game),
            LinkOptions {
                stale: Duration::from_millis(opts.stale_ms.try_into().unwrap_or(0)),
                ..LinkOptions::default()
            },
        );
        let notify = |shared: &Arc<Shared>| {
            let shared = Arc::clone(shared);
            move || shared.notify()
        };
        let on_status = notify(&shared);
        let on_progress = notify(&shared);
        Self {
            _link_status: link.on_status(move |_| on_status()),
            _progress: engine.on_progress(move |_| on_progress()),
            shared,
            engine,
            game,
            link,
            store: SequenceStore::new(opts.sequences_file),
        }
    }

    /// The state model, shared with the engine. Ingest through [`ControlCore::ingest`] so change
    /// listeners hear of it.
    pub fn state(&self) -> &Arc<Mutex<StateModel>> {
        &self.shared.state
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Start following the game while there is something to show; dropping the subscription stops.
    pub fn follow(&self) -> Subscription {
        let shared = Arc::clone(&self.shared);
        self.link.subscribe(move |frame| {
            shared.ingest(frame);
            for listener in shared.frame_listeners.snapshot() {
                listener(frame);
            }
        })
    }

    /// The game's telemetry stream, for another subscriber beside [`ControlCore::follow`] (the
    /// app's recorder); a subscription keeps it open.
    pub fn telemetry(&self) -> &TelemetryLink {
        &self.link
    }

    /// Merge a frame into the state and tell the change listeners.
    pub fn ingest(&self, frame: &Frame) {
        self.shared.ingest(frame);
    }

    /// Every game frame as it arrives, while something follows the game (the bus forwards these).
    pub fn on_frame(&self, listener: impl Fn(&Frame) + Send + Sync + 'static) -> ListenerGuard {
        self.shared.frame_listeners.add(Arc::new(listener))
    }

    /// Every change of the tracked contract, judged on every frame (none is skipped), so the
    /// details of the last frame before a contract ends are seen. Display and sharing only:
    /// nothing here may send a game action.
    pub fn on_contract(
        &self,
        listener: impl Fn(&ContractEvent) + Send + Sync + 'static,
    ) -> ListenerGuard {
        self.shared.contract_listeners.add(Arc::new(listener))
    }

    pub fn on_link_status(
        &self,
        listener: impl Fn(LinkStatus) + Send + Sync + 'static,
    ) -> Subscription {
        self.link.on_status(listener)
    }

    pub fn on_progress(
        &self,
        listener: impl Fn(&SequenceProgress) + Send + Sync + 'static,
    ) -> ListenerGuard {
        self.engine.on_progress(listener)
    }

    /// Each action sent to the game, with its answer (see [`Engine::on_sent`]).
    pub fn on_sent(
        &self,
        listener: impl Fn(&str, Option<&str>) + Send + Sync + 'static,
    ) -> ListenerGuard {
        self.engine.on_sent(listener)
    }

    pub fn link_status(&self) -> LinkStatus {
        self.link.status()
    }

    /// Called on every state change, link status change and sequence step.
    pub fn on_change(&self, listener: impl Fn() + Send + Sync + 'static) -> ListenerGuard {
        self.shared.change_listeners.add(Arc::new(listener))
    }

    /// Fire a game action; accepts a keybinding catalog id ("map.action") or a bare action name.
    pub async fn press(&self, action: &str, confirmed: bool) -> ActionResult {
        self.engine.press(game_action_name(action), confirmed).await
    }

    pub async fn set(&self, toggle_id: &str, to: OnOff) -> ActionResult {
        self.engine.set(toggle_id, to).await
    }

    /// [`Self::set`] after the hold the entering action needs, when `held`.
    pub async fn set_held(&self, toggle_id: &str, to: OnOff, held: bool) -> ActionResult {
        self.engine.set_held(toggle_id, to, held).await
    }

    pub async fn set_mode(&self, to: TargetMode) -> ActionResult {
        self.engine.set_mode(to).await
    }

    /// Set a mode from the states file to one of its positions, with that position's own action.
    pub async fn set_position(&self, mode_id: &str, position: &str) -> ActionResult {
        self.engine.set_position(mode_id, position).await
    }

    /// [`Self::set_position`] after the hold the set action needs, when `confirmed`.
    pub async fn set_position_held(
        &self,
        mode_id: &str,
        position: &str,
        confirmed: bool,
    ) -> ActionResult {
        self.engine
            .set_position_held(mode_id, position, confirmed)
            .await
    }

    pub fn view_mode(&self, id: &str) -> Option<ModeView> {
        self.engine.view_mode(id)
    }

    /// What a key bound to this action can show, if the core can read its state.
    pub fn view_for_action(&self, action: &str) -> Option<ToggleView> {
        self.engine.view_for_action(game_action_name(action))
    }

    pub fn view_toggle(&self, id: &str) -> Option<ToggleView> {
        self.engine.view_toggle(id)
    }

    /// A shipped value as `cat` reads it now.
    pub fn value<'a>(&self, cat: &'a Catalog, id: &str) -> Option<ValueView<'a>> {
        cat.read_value(&lock(&self.shared.state), id)
    }

    /// The game's own action list (empty when the game is not reachable), without the actions
    /// that are never offered (push-to-talk).
    pub async fn actions(&self) -> Vec<GameAction> {
        let mut actions = self.game.list_actions().await;
        actions.retain(|a| !crate::engine::actions::is_excluded(&a.name));
        actions
    }

    /// The game's list, or the built-in 5.0 list (191 actions) while the game gives none.
    pub async fn offered_actions(&self) -> Vec<GameAction> {
        let from_game = self.actions().await;
        crate::catalog::current().offered(from_game)
    }

    pub fn sequences(&self) -> &SequenceStore {
        &self.store
    }

    pub async fn run_sequence(&self, id: &str) -> SequenceProgress {
        let Some(seq) = self.store.get(id) else {
            return SequenceProgress {
                id: id.to_owned(),
                name: id.to_owned(),
                step: 0,
                of: 0,
                status: ProgressStatus::Failed,
                message: Some(format!("No sequence \"{id}\"")),
                unconfirmed: None,
                skipped: None,
            };
        };
        self.engine.run_sequence(&seq).await
    }

    pub fn running(&self) -> Option<SequenceProgress> {
        self.engine.running()
    }

    pub fn abort(&self) -> bool {
        self.engine.abort()
    }

    pub fn close(&self) {
        self.link.close();
        self.game.close();
    }
}
