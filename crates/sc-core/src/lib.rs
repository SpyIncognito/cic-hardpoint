//! The Hardpoint core: telemetry state in, game actions out. Ported from
//! `packages/sc-control-core`; frames are `serde_json::Value` in the TypeScript client's shape.

pub mod catalog;
mod control;
pub mod dates;
pub mod engine;
pub mod format3;
pub mod groups;
pub mod js;
mod listeners;
pub mod shipped;
pub mod state;
pub mod telemetry;

pub use control::{ControlCore, ControlCoreOptions};
pub use listeners::ListenerGuard;
