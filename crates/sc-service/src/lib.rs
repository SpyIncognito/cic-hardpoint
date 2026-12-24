//! The Hardpoint service: one control core for every device. It serves the core to other
//! processes over the local bus (the Stream Deck plugin), and serves the portal and dashboard
//! pages on 127.0.0.1. Ported from packages/sc-control-service; the wire contract is PROTOCOL.md.
//!
//! The MFD pages (`/mfd`, `/mip`) are not ported: the dashboard replaces them.

pub mod app_settings;
pub mod build_info;
pub mod bus;
pub mod bus_fleet;
pub mod busfile;
pub mod cargo;
pub mod contracts;
pub mod dashboard;
pub mod debug;
pub mod fleet;
pub mod game_connection;
pub mod json;
pub mod pages;
pub mod paths;
pub mod portal;
pub mod ports_sent;
pub mod relay;
mod service;
pub mod ship;
pub mod ship_names;
pub mod time_settings;
mod time_zones;
pub mod tls;
pub mod token;
pub mod widgets;

pub use service::{DEFAULT_PORT, Service, ServiceOptions};
