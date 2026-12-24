//! Hardpoint cargo: the box model, ship grids with the support rule, auto-place, the place list
//! and matcher, the contract text parser, the contract ledger and the route planner.
//!
//! Pure data: nothing here reads files, the network or the clock. Callers pass the data files'
//! text and the current time in, and every state type is serde data, so the host can keep it on
//! disk and crew sharing can carry it as opaque JSON.

pub mod autoplace;
pub mod boxes;
pub mod grid;
mod ids;
pub mod ledger;
pub mod parse;
pub mod places;
pub mod route;
pub mod ships;

pub use autoplace::{AutoPlaceOptions, AutoPlaceReport, UNLOAD_RULE, auto_place, auto_place_with};
pub use boxes::{BoxSize, Dims, Extent};
pub use grid::{
    BoxCargo, CargoPlan, Cell, DoorSide, GapSlice, GridFile, GridSpec, PlaceError, PlacedBox,
    QueuedBox, RemoveError, Ship, ShipMatch,
};
pub use ids::{BoxId, EntryId, ItemRef};
pub use ledger::{Entry, EntryState, Ledger, TrackedContract};
pub use parse::{ParsedItem, ParsedPage, clean_title, parse_objective, parse_page};
pub use places::{PlaceIndex, PlaceMatch, TelemetryPlace};
pub use route::{Route, RouteItem, Step, StepKind, plan_route};
pub use ships::{Family, FamilyMatch, ModuleOption, ModuleSlot, Selection, Setup};
