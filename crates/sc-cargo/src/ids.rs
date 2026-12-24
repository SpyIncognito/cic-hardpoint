//! Identifiers shared by the ledger, the grid plan and the route.

use serde::{Deserialize, Serialize};
use std::fmt;

/// A ledger entry: one accepted contract, or one added by hand. Made by the Hardpoint that first
/// saw it, so it is unique across a crew (the caller picks the scheme, for example its own
/// member id and a counter).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntryId(pub String);

impl fmt::Display for EntryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for EntryId {
    fn from(s: &str) -> Self {
        EntryId(s.to_string())
    }
}

/// One cargo item of a ledger entry (contract + commodity + pickup + destination). The number
/// stays the same when the item's places are filled in or corrected, so boxes keep their item.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ItemRef {
    pub entry: EntryId,
    pub item: u32,
}

/// A box on a ship plan, unique within that plan.
pub type BoxId = u32;
