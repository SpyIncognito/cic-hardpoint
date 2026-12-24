//! The last port lock command the game connection took, from a dashboard page or a control-bus
//! client. In memory only, so a restart clears it: the game reports no port lock state, and this
//! records what was sent, never what the ports are.

use sc_core::engine::ActionResult;
use tokio::sync::watch;

/// The port lock switch's actions; the toggle is never sent, since nobody reports its state.
const PORT_ACTIONS: [&str; 2] = ["v_lock_all_ports", "v_unlock_all_ports"];

pub struct PortsSent(watch::Sender<Option<&'static str>>);

impl Default for PortsSent {
    fn default() -> Self {
        Self(watch::channel(None).0)
    }
}

impl PortsSent {
    /// Keep `action` when it is a port lock action the game took; anything else changes nothing.
    pub fn record(&self, action: &str, result: &ActionResult) {
        if !result.is_ok() {
            return;
        }
        if let Some(&sent) = PORT_ACTIONS.iter().find(|&&a| a == action) {
            self.0
                .send_if_modified(|last| last.replace(sent) != Some(sent));
        }
    }

    pub fn get(&self) -> Option<&'static str> {
        *self.0.borrow()
    }

    pub fn subscribe(&self) -> watch::Receiver<Option<&'static str>> {
        self.0.subscribe()
    }
}
