use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sc_game::{GameApi, TriggerResult, TriggerStatus};
use tokio::time::{Instant, sleep, sleep_until};

use super::actions::is_excluded;
use super::catalog::{MASTER_MODE, MasterMode, OFF, ON, ToggleDefOf, ToggleView, holds_as_step};
use super::modes::{ModeDef, ModeView, master_mode_of};
use super::result::{
    ActionResult, FailStatus, Failure, OkStatus, ProgressStatus, SequenceProgress,
};
use super::sequences::{OnOff, Sequence, Step, TargetMode};
use crate::catalog;
use crate::listeners::{ListenerGuard, Listeners, lock};
use crate::state::{Freshness, StateModel};

#[derive(Debug, Clone)]
pub struct EngineOptions {
    /// Only act on state younger than this, in the state model's milliseconds.
    pub fresh_ms: i64,
    /// Least time between two actions sent to the game.
    pub spacing: Duration,
    /// Wait before the one retry after RATE_LIMITED.
    pub retry: Duration,
    /// How long a sequence step waits for the game to confirm.
    pub step_timeout: Duration,
    /// An extra pause after every action step. Zero by default: sequences say their own pauses.
    pub settle: Duration,
    pub poll: Duration,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            fresh_ms: 1000,
            spacing: Duration::from_millis(150),
            retry: Duration::from_millis(400),
            step_timeout: Duration::from_millis(5000),
            settle: Duration::ZERO,
            poll: Duration::from_millis(100),
        }
    }
}

type ProgressListener = dyn Fn(&SequenceProgress) + Send + Sync;
/// Told each action sent to the game, with the game's answer (`None` when it was ok).
type SentListener = dyn Fn(&str, Option<&str>) + Send + Sync;

struct Run {
    aborted: AtomicBool,
    progress: Mutex<SequenceProgress>,
}

impl Run {
    fn aborted(&self) -> bool {
        self.aborted.load(Ordering::SeqCst)
    }

    fn update(&self, change: impl FnOnce(&mut SequenceProgress)) -> SequenceProgress {
        let mut progress = lock(&self.progress);
        change(&mut progress);
        progress.clone()
    }
}

const STOPPED_RUNNING: &str = "Stopped the running sequence";

fn aborted_press() -> ActionResult {
    ActionResult::fail(FailStatus::AbortedSequence, STOPPED_RUNNING)
}

fn stopped() -> ActionResult {
    ActionResult::fail(FailStatus::AbortedSequence, "Stopped")
}

/// `TriggerStatus` as the game names it, e.g. "RATE_LIMITED".
fn status_name(status: TriggerStatus) -> String {
    match serde_json::to_value(status) {
        Ok(serde_json::Value::String(name)) => name,
        _ => format!("{status:?}"),
    }
}

/// The only writer to the game. Every surface goes through it, so actions are spaced, a sequence
/// never sends a confirm-group action, and one sequence runs at a time across all devices.
pub struct Engine {
    game: Arc<dyn GameApi>,
    state: Arc<Mutex<StateModel>>,
    opts: EngineOptions,
    /// Held while an action is sent, so sends go out one at a time in order; holds the last send.
    last_sent: tokio::sync::Mutex<Option<Instant>>,
    sequence: Mutex<Option<Arc<Run>>>,
    progress_listeners: Listeners<ProgressListener>,
    sent_listeners: Listeners<SentListener>,
    /// Each flip-only toggle's flip not yet seen to land, by toggle id. A second flip waits,
    /// whoever asks for it, until a report shows the first landed or its settle window passes.
    flips: Mutex<HashMap<String, Flip>>,
    flip_count: AtomicU64,
}

/// A flip sent to the game: the position it aimed at and when it went.
#[derive(Debug, Clone, Copy)]
struct Flip {
    id: u64,
    target: bool,
    sent: Instant,
}

impl fmt::Debug for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine")
            .field("opts", &self.opts)
            .finish_non_exhaustive()
    }
}

impl Engine {
    pub fn new(game: Arc<dyn GameApi>, state: Arc<Mutex<StateModel>>, opts: EngineOptions) -> Self {
        Self {
            game,
            state,
            opts,
            last_sent: tokio::sync::Mutex::new(None),
            sequence: Mutex::new(None),
            progress_listeners: Listeners::new(),
            sent_listeners: Listeners::new(),
            flips: Mutex::new(HashMap::new()),
            flip_count: AtomicU64::new(0),
        }
    }

    // ------------------------------------------------------------------ presses

    /// A key bound to a game action. Fires it as the game's own action, like the key would. An
    /// action set to hold is sent only when `held`: the surface timed the hold.
    pub async fn press(&self, action: &str, held: bool) -> ActionResult {
        if self.abort() {
            return aborted_press();
        }
        if is_excluded(action) {
            return push_to_talk(action);
        }
        if let Some(refused) = unheld(action, held) {
            return refused;
        }
        self.send(action).await
    }

    /// Bring a toggle to on or off, acting only if it is not there already.
    pub async fn set(&self, toggle_id: &str, to: OnOff) -> ActionResult {
        self.set_held(toggle_id, to, false).await
    }

    /// [`Self::set`], where the action that enters `to` is sent only when `held` if it is set to
    /// hold.
    pub async fn set_held(&self, toggle_id: &str, to: OnOff, held: bool) -> ActionResult {
        if self.abort() {
            return aborted_press();
        }
        let cat = catalog::current();
        let Some(t) = cat.reading_toggle(toggle_id) else {
            return ActionResult::fail(
                FailStatus::Unknown,
                format!("Unknown toggle \"{toggle_id}\""),
            );
        };
        match self.toggle_action(t, to.is_on()) {
            Ok(action) => match unheld(action, held) {
                Some(refused) => refused,
                None => self.send(action).await,
            },
            Err(r) => r,
        }
    }

    /// Set the master mode to NAV or SCM, acting only if it is not there already.
    pub async fn set_mode(&self, to: TargetMode) -> ActionResult {
        if self.abort() {
            return aborted_press();
        }
        if let Some(refused) = MASTER_MODE.set(to.into()).and_then(|a| unheld(a, false)) {
            return refused;
        }
        self.set_master_mode(to).await
    }

    /// Bring a mode to one of its positions with that position's own set action, acting only if
    /// it is not there already. A position without a set action is never pressed, and no other
    /// action (a cycle, say) is sent in its place.
    pub async fn set_position(&self, mode_id: &str, position: &str) -> ActionResult {
        self.set_position_held(mode_id, position, false).await
    }

    /// [`Self::set_position`], from a press that may have been held: the action that enters the
    /// position is sent only when `held` if it is set to hold. A toggle, built-in or the
    /// player's, is a mode of two positions here; a player's mode is found too.
    pub async fn set_position_held(
        &self,
        mode_id: &str,
        position: &str,
        held: bool,
    ) -> ActionResult {
        if self.abort() {
            return aborted_press();
        }
        self.set_position_of(mode_id, position, held).await
    }

    /// [`Self::set_position_held`] without stopping a running sequence, for a sequence's step.
    async fn set_position_of(&self, mode_id: &str, position: &str, held: bool) -> ActionResult {
        let cat = catalog::current();
        if let Some(t) = cat
            .reading_toggle(mode_id)
            .or_else(|| cat.player.toggle(mode_id))
        {
            return self.set_toggle_position(t, position, held).await;
        }
        let Some(m) = cat.find_mode(mode_id) else {
            return ActionResult::fail(FailStatus::Unknown, format!("Unknown mode \"{mode_id}\""));
        };
        let Some(p) = m.position(position) else {
            return ActionResult::fail(
                FailStatus::Unknown,
                format!("{} has no position \"{position}\"", m.label),
            );
        };
        let Some(action) = p.set.as_deref() else {
            return ActionResult::fail(
                FailStatus::Unknown,
                format!(
                    "{} {}: the game has no action that sets it",
                    m.label, p.label
                ),
            );
        };
        if let Some(refused) = unheld(action, held) {
            return refused;
        }
        if m.is_master_mode() {
            return match master_mode_of(p) {
                Some(MasterMode::Nav) => self.set_master_mode(TargetMode::Nav).await,
                Some(MasterMode::Scm) => self.set_master_mode(TargetMode::Scm).await,
                _ => ActionResult::fail(
                    FailStatus::Unknown,
                    format!(
                        "{} {}: the game has no action that sets it",
                        m.label, p.label
                    ),
                ),
            };
        }
        self.set_mode_position(&m, &p.value, action).await
    }

    /// A toggle to `on` or `off` by its own on or off action, unless it is there or moving there
    /// already. Without one, by its flip, and only while the game reports the other position,
    /// fresh and not moving: a flip is never sent blind, stale or mid-move.
    async fn set_toggle_position<S: AsRef<str>>(
        &self,
        t: &ToggleDefOf<S>,
        position: &str,
        held: bool,
    ) -> ActionResult {
        let label = t.label.as_ref();
        let (target, action) = match position {
            ON => (true, t.on.as_ref()),
            OFF => (false, t.off.as_ref()),
            _ => {
                return ActionResult::fail(
                    FailStatus::Unknown,
                    format!("{label} has no position \"{position}\""),
                );
            }
        };
        let flip = action.is_none();
        let action = action.unwrap_or(&t.toggle).as_ref();
        if let Some(refused) = unheld(action, held) {
            return refused;
        }
        let id = t.id.as_ref();
        let mut taken = None;
        {
            let state = lock(&self.state);
            if t.path.as_ref().starts_with("vehicle.") && !state.in_vehicle() {
                return ActionResult::fail(FailStatus::NotInVehicle, "Not in a vehicle");
            }
            let r = state.read(t.path.as_ref(), t.fallback.as_ref());
            if r.freshness != Freshness::Fresh || r.age_ms.is_none_or(|a| a > self.opts.fresh_ms) {
                return ActionResult::fail(
                    FailStatus::Stale,
                    format!("{label}: no fresh state from the game"),
                );
            }
            let (on, moving_to) = (t.is_on(r.value), t.moving_to(r.value));
            if on == Some(target) || moving_to == Some(target) {
                return ActionResult::Ok(OkStatus::Already);
            }
            if on.is_none() && moving_to.is_none() {
                return ActionResult::fail(FailStatus::Stale, format!("{label}: state not known"));
            }
            // A flip needs the game's own report: not the proto default the reading falls back to.
            // The game leaves a false on/off value out, so a toggle that only reports itself when
            // on reads off from its fallback and cannot be flipped on from here.
            let reported = state.read(t.path.as_ref(), None).value.is_some();
            if flip && !reported {
                return ActionResult::fail(
                    FailStatus::Stale,
                    format!(
                        "{label}: the game has not reported it, so its flip is not sent; \
                         the game leaves out an off value, so OFF here is only assumed"
                    ),
                );
            }
            if flip && (on.is_none() || moving_to.is_some()) {
                return ActionResult::fail(
                    FailStatus::Stale,
                    format!("{label}: its flip waits for a report that it is still"),
                );
            }
            if flip {
                // Taken under the state lock, so of two presses on one report only one flips.
                let mut flips = lock(&self.flips);
                if let Some(last) = flips.get(id)
                    && on != Some(last.target)
                    && Instant::now() < last.sent + self.opts.step_timeout
                {
                    // A report inside the window that still shows the old position may predate
                    // the game applying the flip, so it does not free the toggle.
                    return ActionResult::fail(
                        FailStatus::Stale,
                        format!(
                            "{label}: a flip was just sent; the next waits for the game to report it"
                        ),
                    );
                }
                let claim = Flip {
                    id: self.flip_count.fetch_add(1, Ordering::Relaxed),
                    target,
                    sent: Instant::now(),
                };
                flips.insert(id.to_owned(), claim);
                taken = Some(claim.id);
            }
        }
        let sent = self.send(action).await;
        if let Some(claim) = taken {
            let mut flips = lock(&self.flips);
            if let Some(last) = flips.get_mut(id)
                && last.id == claim
            {
                if matches!(sent, ActionResult::Ok(_)) {
                    // The send may have waited on spacing; the game's window starts once it has it.
                    last.sent = Instant::now();
                } else {
                    // A flip the game did not take may be asked again at once.
                    flips.remove(id);
                }
            }
        }
        sent
    }

    // ------------------------------------------------------------------ views

    pub fn view_mode(&self, id: &str) -> Option<ModeView> {
        catalog::current().view_mode(&lock(&self.state), id)
    }

    /// The state a key bound to this game action can show, if the core can read it.
    pub fn view_for_action(&self, action: &str) -> Option<ToggleView> {
        catalog::current().view_for_action(&lock(&self.state), action)
    }

    pub fn view_toggle(&self, id: &str) -> Option<ToggleView> {
        catalog::current().view_toggle(&lock(&self.state), id)
    }

    // ------------------------------------------------------------------ sequences

    pub fn running(&self) -> Option<SequenceProgress> {
        lock(&self.sequence)
            .as_ref()
            .map(|run| lock(&run.progress).clone())
    }

    /// Called on every step of a sequence and when it ends.
    pub fn on_progress(
        &self,
        listener: impl Fn(&SequenceProgress) + Send + Sync + 'static,
    ) -> ListenerGuard {
        self.progress_listeners.add(Arc::new(listener))
    }

    /// Called with each action sent to the game and the game's answer: `None` when ok, else
    /// what it said. It runs on the task that sent it.
    pub fn on_sent(
        &self,
        listener: impl Fn(&str, Option<&str>) + Send + Sync + 'static,
    ) -> ListenerGuard {
        self.sent_listeners.add(Arc::new(listener))
    }

    /// Stop the running sequence; true if one was running.
    pub fn abort(&self) -> bool {
        lock(&self.sequence)
            .as_ref()
            .is_some_and(|run| !run.aborted.swap(true, Ordering::SeqCst))
    }

    /// Run a sequence: each step waits for the game to confirm the previous one; any press, set
    /// or abort stops it. A second sequence while one runs stops the first and does not start.
    /// Dropping the future stops the sequence too.
    pub async fn run_sequence(&self, seq: &Sequence) -> SequenceProgress {
        let of = seq.steps.len();
        let progress = SequenceProgress {
            id: seq.id.clone(),
            name: seq.name.clone(),
            step: 0,
            of,
            status: ProgressStatus::Running,
            message: None,
            unconfirmed: None,
            skipped: None,
        };
        if self.abort() {
            return SequenceProgress {
                status: ProgressStatus::Aborted,
                message: Some(STOPPED_RUNNING.to_owned()),
                ..progress
            };
        }
        let run = Arc::new(Run {
            aborted: AtomicBool::new(false),
            progress: Mutex::new(progress),
        });
        *lock(&self.sequence) = Some(Arc::clone(&run));
        let _registered = Registered {
            engine: self,
            run: &run,
        };

        for (i, step) in seq.steps.iter().enumerate() {
            let p = run.update(|p| p.step = i + 1);
            self.emit(&p);
            if run.aborted() {
                return self.finish(&run, ProgressStatus::Aborted, "Stopped");
            }
            let r = self.step(step, &run).await;
            if run.aborted() {
                return self.finish(&run, ProgressStatus::Aborted, "Stopped");
            }
            match r {
                ActionResult::Failed(f) => {
                    return self.finish(&run, ProgressStatus::Failed, &f.message);
                }
                ActionResult::Ok(OkStatus::Sent) => {
                    run.update(|p| p.unconfirmed = Some(p.unconfirmed.unwrap_or(0) + 1));
                }
                ActionResult::Ok(OkStatus::Skipped) => {
                    run.update(|p| p.skipped = Some(p.skipped.unwrap_or(0) + 1));
                }
                ActionResult::Ok(_) => {}
            }
            if matches!(step, Step::Action { .. }) && !self.opts.settle.is_zero() && i + 1 < of {
                self.pause(self.opts.settle, &run).await;
            }
        }
        self.finish(&run, ProgressStatus::Done, "")
    }

    fn finish(&self, run: &Run, status: ProgressStatus, message: &str) -> SequenceProgress {
        let p = run.update(|p| {
            p.status = status;
            if !message.is_empty() {
                p.message = Some(message.to_owned());
            }
        });
        self.emit(&p);
        p
    }

    fn emit(&self, p: &SequenceProgress) {
        for listener in self.progress_listeners.snapshot() {
            listener(p);
        }
    }

    async fn step(&self, step: &Step, run: &Run) -> ActionResult {
        let timeout = match step {
            Step::Set { timeout_s, .. } | Step::Mode { timeout_s, .. } => timeout_s
                .filter(|s| *s != 0.0 && !s.is_nan())
                .map_or(self.opts.step_timeout, duration_from_secs),
            Step::Action { .. }
            | Step::Pause { .. }
            | Step::Position { .. }
            | Step::Next { .. } => self.opts.step_timeout,
        };
        match step {
            Step::Pause { seconds } => {
                self.pause(duration_from_secs(*seconds), run).await;
                if run.aborted() {
                    stopped()
                } else {
                    ActionResult::Ok(OkStatus::Done)
                }
            }
            Step::Action { action } => {
                if is_excluded(action) {
                    return push_to_talk(action);
                }
                // An action that holds is never a step: the one rule on what a step sends.
                if holds_as_step(action) {
                    return in_a_sequence(action);
                }
                self.send(action).await
            }
            Step::Set { toggle, to, .. } => self.set_step(toggle, *to, run, timeout).await,
            Step::Position { data, position } => {
                self.position_step(data, position, run, timeout).await
            }
            Step::Next { data } => {
                let now = self.view_mode(data).and_then(|v| v.position);
                let next = catalog::current()
                    .find_mode(data)
                    .and_then(|m| m.next_after(now.as_deref()?).map(|p| p.name.clone()));
                match next {
                    Some(p) => self.position_step(data, &p, run, timeout).await,
                    None => ActionResult::fail(
                        FailStatus::Unknown,
                        format!("{data}: no reported position to go on from"),
                    ),
                }
            }
            Step::Mode { to, .. } => {
                if let Some(action) = MASTER_MODE.set((*to).into()).filter(|a| holds_as_step(a)) {
                    return in_a_sequence(action);
                }
                let r = self.set_master_mode(*to).await;
                if !matches!(r, ActionResult::Ok(OkStatus::Done)) {
                    return r;
                }
                self.wait_for(
                    || self.mode() == Some((*to).into()),
                    &format!("Master mode did not change to {to}"),
                    run,
                    timeout,
                )
                .await
            }
        }
    }

    /// A switch or mode to `position`, then a wait until the game reports it there.
    async fn position_step(
        &self,
        data: &str,
        position: &str,
        run: &Run,
        timeout: Duration,
    ) -> ActionResult {
        if let Some(action) = catalog::current()
            .entering(data, position)
            .filter(|a| holds_as_step(a))
        {
            return in_a_sequence(&action);
        }
        let r = self.set_position_of(data, position, false).await;
        if !matches!(r, ActionResult::Ok(OkStatus::Done)) {
            return r;
        }
        self.wait_for(
            || self.view_mode(data).and_then(|v| v.position).as_deref() == Some(position),
            &format!("{data} did not reach {position}"),
            run,
            timeout,
        )
        .await
    }

    async fn set_step(
        &self,
        toggle: &str,
        to: OnOff,
        run: &Run,
        timeout: Duration,
    ) -> ActionResult {
        let cat = catalog::current();
        let Some(t) = cat.reading_toggle(toggle) else {
            return ActionResult::fail(FailStatus::Unknown, format!("Unknown toggle \"{toggle}\""));
        };
        self.set_step_of(t, to, run, timeout).await
    }

    async fn set_step_of<S: AsRef<str> + Sync>(
        &self,
        t: &ToggleDefOf<S>,
        to: OnOff,
        run: &Run,
        timeout: Duration,
    ) -> ActionResult {
        let (id, label) = (t.id.as_ref(), t.label.as_ref());
        let target = to.is_on();
        // Right after power-on the game may not report this state yet: wait for it.
        let known = self
            .wait_for(
                || {
                    self.view_toggle(id)
                        .is_some_and(|v| v.on.is_some() || v.moving_to.is_some())
                },
                "",
                run,
                timeout,
            )
            .await;
        match known {
            ActionResult::Failed(Failure {
                status: FailStatus::AbortedSequence,
                ..
            }) => return known,
            ActionResult::Failed(_) => {
                // Never reported (not every ship reports every state): send the set action blind,
                // which is safe; a bare toggle could flip the wrong way, so that step is skipped.
                let action = if target {
                    t.on.as_ref()
                } else {
                    t.off.as_ref()
                };
                let Some(action) = action.map(AsRef::as_ref).filter(|a| !holds_as_step(a)) else {
                    return ActionResult::Ok(OkStatus::Skipped);
                };
                let sent = self.send(action).await;
                return if sent.is_ok() {
                    ActionResult::Ok(OkStatus::Sent)
                } else {
                    sent
                };
            }
            ActionResult::Ok(_) => {}
        }
        let action = match self.toggle_action(t, target) {
            Ok(action) => action,
            Err(r) => return r,
        };
        // A step has no press of its own to hold, so an action that holds is never sent by one.
        if holds_as_step(action) {
            return in_a_sequence(action);
        }
        let r = self.send(action).await;
        if !matches!(r, ActionResult::Ok(OkStatus::Done)) {
            return r;
        }
        self.wait_for(
            || {
                self.view_toggle(id)
                    .is_some_and(|v| v.on == Some(target) || v.moving_to == Some(target))
            },
            &format!("{label} did not turn {to}"),
            run,
            timeout,
        )
        .await
    }

    async fn pause(&self, length: Duration, run: &Run) {
        let until = Instant::now() + length;
        loop {
            let now = Instant::now();
            if now >= until || run.aborted() {
                return;
            }
            sleep(self.opts.poll.min(until - now)).await;
        }
    }

    async fn wait_for(
        &self,
        done: impl Fn() -> bool,
        message: &str,
        run: &Run,
        timeout: Duration,
    ) -> ActionResult {
        let until = Instant::now() + timeout;
        while Instant::now() < until {
            if run.aborted() {
                return stopped();
            }
            if done() {
                return ActionResult::Ok(OkStatus::Done);
            }
            sleep(self.opts.poll).await;
        }
        ActionResult::fail(FailStatus::Timeout, message)
    }

    // ------------------------------------------------------------------ internals

    fn mode(&self) -> Option<MasterMode> {
        let state = lock(&self.state);
        let r = state.read(MASTER_MODE.path, None);
        let fresh =
            r.freshness == Freshness::Fresh && r.age_ms.is_some_and(|a| a <= self.opts.fresh_ms);
        fresh.then(|| MASTER_MODE.read(r.value)).flatten()
    }

    fn in_vehicle(&self) -> bool {
        lock(&self.state).in_vehicle()
    }

    async fn set_master_mode(&self, to: TargetMode) -> ActionResult {
        if !self.in_vehicle() {
            return ActionResult::fail(FailStatus::NotInVehicle, "Not in a vehicle");
        }
        match self.mode() {
            None => ActionResult::fail(FailStatus::Stale, "Master mode is not known right now"),
            Some(current) if current == to.into() => ActionResult::Ok(OkStatus::Already),
            Some(_) => {
                let action = MASTER_MODE
                    .set(to.into())
                    .expect("NAV and SCM have set actions");
                self.send(action).await
            }
        }
    }

    /// The action that brings `t` to `target` now, or the result when none is sent.
    fn toggle_action<'t, S: AsRef<str>>(
        &self,
        t: &'t ToggleDefOf<S>,
        target: bool,
    ) -> Result<&'t str, ActionResult> {
        let label = t.label.as_ref();
        let state = lock(&self.state);
        if !state.in_vehicle() {
            return Err(ActionResult::fail(
                FailStatus::NotInVehicle,
                "Not in a vehicle",
            ));
        }
        let r = state.read(t.path.as_ref(), t.fallback.as_ref());
        if r.freshness != Freshness::Fresh || r.age_ms.is_none_or(|a| a > self.opts.fresh_ms) {
            return Err(ActionResult::fail(
                FailStatus::Stale,
                format!("{label}: no fresh state from the game"),
            ));
        }
        let on = t.is_on(r.value);
        let moving_to = t.moving_to(r.value);
        if on == Some(target) || moving_to == Some(target) {
            return Err(ActionResult::Ok(OkStatus::Already));
        }
        if on.is_none() && moving_to.is_none() {
            return Err(ActionResult::fail(
                FailStatus::Stale,
                format!("{label}: state not known"),
            ));
        }
        let action = if target {
            t.on.as_ref()
        } else {
            t.off.as_ref()
        };
        Ok(action.unwrap_or(&t.toggle).as_ref())
    }

    async fn set_mode_position(&self, m: &ModeDef, value: &str, action: &str) -> ActionResult {
        {
            let state = lock(&self.state);
            if m.seated() && !state.in_vehicle() {
                return ActionResult::fail(FailStatus::NotInVehicle, "Not in a vehicle");
            }
            let r = state.read(&m.path, None);
            let fresh = r.freshness == Freshness::Fresh
                && r.age_ms.is_some_and(|a| a <= self.opts.fresh_ms);
            let Some(reported) = r.value.filter(|_| fresh) else {
                return ActionResult::fail(
                    FailStatus::Stale,
                    format!("{} is not known right now", m.label),
                );
            };
            if reported.as_str() == Some(value) {
                return ActionResult::Ok(OkStatus::Already);
            }
        }
        self.send(action).await
    }

    /// Send one action, spaced from the last, with one retry when the game says it is too fast.
    async fn send(&self, action: &str) -> ActionResult {
        // Checked again here, at the one place anything goes to the game, whatever asked.
        if is_excluded(action) {
            return push_to_talk(action);
        }
        let mut last_sent = self.last_sent.lock().await;
        let mut retried = false;
        loop {
            if let Some(at) = *last_sent {
                sleep_until(at + self.opts.spacing).await;
            }
            *last_sent = Some(Instant::now());
            let TriggerResult { status, message } = self.game.trigger_action(action, None).await;
            for listener in self.sent_listeners.snapshot() {
                if status == TriggerStatus::Ok {
                    listener(action, None);
                } else if message.is_empty() {
                    listener(action, Some(&status_name(status)));
                } else {
                    listener(action, Some(&message));
                }
            }
            match status {
                TriggerStatus::Ok => return ActionResult::Ok(OkStatus::Done),
                TriggerStatus::RateLimited if !retried => {
                    retried = true;
                    sleep(self.opts.retry).await;
                }
                _ => {
                    let message = if message.is_empty() {
                        format!("The game answered {}", status_name(status))
                    } else {
                        message
                    };
                    return ActionResult::Failed(Failure {
                        status: FailStatus::Game,
                        message,
                        game: Some(status),
                    });
                }
            }
        }
    }
}

/// The refusal of an action set to hold that was not held: a widget state that sends a held
/// action inherits the hold.
fn unheld(action: &str, held: bool) -> Option<ActionResult> {
    (!held && catalog::current().default_hold(action)).then(|| {
        ActionResult::fail(
            FailStatus::NeedsConfirm,
            format!("\"{action}\" is set to hold: hold the press to send it"),
        )
    })
}

fn in_a_sequence(action: &str) -> ActionResult {
    ActionResult::fail(
        FailStatus::NeedsConfirm,
        format!("\"{action}\" is set to hold, so it cannot run inside a sequence"),
    )
}

fn push_to_talk(action: &str) -> ActionResult {
    ActionResult::fail(
        FailStatus::Unknown,
        format!("\"{action}\" is push-to-talk, which the game keeps to itself"),
    )
}

/// Clears the running sequence when its run ends or its future is dropped, unless a newer one
/// took its place.
struct Registered<'a> {
    engine: &'a Engine,
    run: &'a Arc<Run>,
}

impl Drop for Registered<'_> {
    fn drop(&mut self) {
        let mut current = lock(&self.engine.sequence);
        if current.as_ref().is_some_and(|r| Arc::ptr_eq(r, self.run)) {
            *current = None;
        }
    }
}

/// Negative, NaN or overlong lengths (never in a validated sequence) count as no wait.
fn duration_from_secs(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::ZERO)
}
