//! Ship cargo grids and the plan of boxes on them.
//!
//! A grid is a block of cells: `x` across its width, `y` along its depth from the rear edge,
//! `z` up from the floor. The support rule: a box goes only where every cell under its footprint
//! is filled to the same height (the floor, a blocked cell or the top of a box), and never above
//! the grid's height. 1/8 SCU boxes go eight to a cell and never share a cell with a larger box;
//! a cell of them supports nothing until it holds all eight.

use crate::boxes::{BoxSize, Extent};
use crate::ids::{BoxId, EntryId, ItemRef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `data/cargo-grids.json`: every ship's grids, keyed by the telemetry `class_name`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridFile {
    pub format: u32,
    pub cell_m: f64,
    #[serde(default)]
    pub source: serde_json::Value,
    pub ships: BTreeMap<String, Ship>,
    /// Ships that fold editions in or take modules, keyed by the base class.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub families: BTreeMap<String, crate::ships::Family>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ship {
    pub name: String,
    pub grids: Vec<GridSpec>,
}

/// One cargo grid of a ship.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridSpec {
    pub id: String,
    pub label: String,
    pub cells: Cells,
    pub scu: u32,
    /// The largest box this grid takes.
    pub max_box_scu: BoxSize,
    #[serde(default)]
    pub external: bool,
    /// Unusable cells, each `[w, h, d]` (across, up, along), as in the data file.
    #[serde(default)]
    pub blocked: Vec<[u32; 3]>,
    /// Where the grid is drawn on the ship plan, in cells.
    #[serde(default)]
    pub at: Option<[i32; 2]>,
    /// The grid's turn on the ship plan in degrees (0, 90, 180 or 270).
    #[serde(default)]
    pub facing: Option<u16>,
    /// The door or ramp side. Unknown grids are treated as loading from the rear.
    #[serde(default)]
    pub door: Option<DoorSide>,
    /// Where the grid's figures come from, when not only the API (for example a chart credit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Values to check in game, kept as the generator wrote them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<String>,
    /// What about the grid is a proposal not yet checked in game, for the page to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unconfirmed: Option<String>,
}

/// A grid's size in cells: width, height (layers) and depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cells {
    pub w: u32,
    pub h: u32,
    pub d: u32,
}

/// The edge of a grid that the door or ramp is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorSide {
    /// The `y = 0` edge.
    Rear,
    /// The `y = d` edge.
    Front,
    /// The `x = 0` edge.
    Left,
    /// The `x = w` edge.
    Right,
}

impl GridSpec {
    pub fn door_side(&self) -> DoorSide {
        self.door.unwrap_or(DoorSide::Rear)
    }
}

/// The ship a `class_name` resolved to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShipMatch<'a> {
    pub class_name: &'a str,
    pub ship: &'a Ship,
    /// False when found only by dropping variant suffixes; the player confirms the pick.
    pub exact: bool,
}

impl GridFile {
    pub fn from_json(text: &str) -> Result<GridFile, serde_json::Error> {
        serde_json::from_str(text)
    }

    /// The ship for a telemetry `class_name`, trying it with its variant suffixes removed one at
    /// a time (`ANVL_Carrack_Expedition`, then `ANVL_Carrack`).
    pub fn find(&self, class_name: &str) -> Option<ShipMatch<'_>> {
        let mut name = class_name;
        loop {
            if let Some((key, ship)) = self.ships.get_key_value(name) {
                return Some(ShipMatch {
                    class_name: key,
                    ship,
                    exact: name == class_name,
                });
            }
            name = &name[..name.rfind('_')?];
        }
    }
}

/// A grid cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cell {
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

/// What a box carries: its contract (ledger entry, letter), item and material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoxCargo {
    pub material: String,
    pub letter: String,
    pub item: ItemRef,
}

/// A recorded box waiting to be placed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedBox {
    pub id: BoxId,
    pub size: BoxSize,
    #[serde(flatten)]
    pub cargo: BoxCargo,
    pub recorded_by: String,
}

/// A box on a grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedBox {
    pub id: BoxId,
    pub size: BoxSize,
    pub extent: Extent,
    pub grid: String,
    pub cell: Cell,
    #[serde(flatten)]
    pub cargo: BoxCargo,
    pub placed_by: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlaceError {
    #[error("no queued box {0}")]
    NotQueued(BoxId),
    #[error("no grid {0}")]
    NoSuchGrid(String),
    #[error("larger than this grid's largest box ({0:?})")]
    TooLarge(BoxSize),
    #[error("the box cannot be turned that way in this grid")]
    BadOrientation,
    #[error("outside the grid")]
    Outside,
    #[error("overhang: the cells under this box are at different heights")]
    Uneven,
    #[error("too tall for this grid")]
    TooTall,
    #[error("the space is taken or blocked")]
    Occupied,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RemoveError {
    #[error("no box {0}")]
    NoSuchBox(BoxId),
    #[error("unload the boxes on top first")]
    BoxesOnTop(Vec<BoxId>),
}

/// One ship's plan: its grids, the boxes on them and the boxes waiting to be placed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CargoPlan {
    pub ship_class: String,
    pub grids: Vec<GridSpec>,
    pub boxes: Vec<PlacedBox>,
    pub queue: Vec<QueuedBox>,
    next_id: BoxId,
    /// The empty slices auto-place left between delivery places, drawn so hand placing sees them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<GapSlice>,
    /// Why boxes came back to the queue, until the next auto-place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One empty slice across a grid: every cell at `at` along the axis from the door (`y` for a
/// rear or front door, `x` for a side door).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GapSlice {
    pub grid: String,
    pub at: u32,
}

impl CargoPlan {
    pub fn new(ship_class: impl Into<String>, grids: Vec<GridSpec>) -> CargoPlan {
        CargoPlan {
            ship_class: ship_class.into(),
            grids,
            boxes: Vec::new(),
            queue: Vec::new(),
            next_id: 1,
            gaps: Vec::new(),
            note: None,
        }
    }

    /// Takes a new set of grids (another module, or fixed data). Boxes on a grid that is still
    /// there stay; a grid renamed in place (same position, same cells) keeps its boxes; boxes on
    /// a grid now gone go back to the queue. Returns the boxes sent back.
    pub fn set_grids(&mut self, grids: Vec<GridSpec>) -> Vec<BoxId> {
        let has = |list: &[GridSpec], id: &str| list.iter().any(|g| g.id == id);
        for (i, old) in self.grids.iter().enumerate() {
            let Some(new) = grids.get(i) else { continue };
            if !has(&grids, &old.id) && !has(&self.grids, &new.id) && old.cells == new.cells {
                for b in self.boxes.iter_mut().filter(|b| b.grid == old.id) {
                    b.grid.clone_from(&new.id);
                }
                for g in self.gaps.iter_mut().filter(|g| g.grid == old.id) {
                    g.grid.clone_from(&new.id);
                }
            }
        }
        let (kept, gone): (Vec<PlacedBox>, Vec<PlacedBox>) = std::mem::take(&mut self.boxes)
            .into_iter()
            .partition(|b| has(&grids, &b.grid));
        self.boxes = kept;
        let mut back: Vec<BoxId> = Vec::new();
        for b in gone {
            back.push(b.id);
            self.queue.push(QueuedBox {
                id: b.id,
                size: b.size,
                cargo: b.cargo,
                recorded_by: b.placed_by,
            });
        }
        self.gaps.retain(|g| has(&grids, &g.grid));
        self.grids = grids;
        back
    }

    /// Every grid's SCU together.
    pub fn capacity_scu(&self) -> u32 {
        self.grids.iter().map(|g| g.scu).sum()
    }

    /// The largest box any grid takes.
    pub fn max_box(&self) -> Option<BoxSize> {
        self.grids.iter().map(|g| g.max_box_scu).max()
    }

    /// Records a box the game gave; it waits in the queue until placed.
    pub fn queue_box(
        &mut self,
        size: BoxSize,
        cargo: BoxCargo,
        recorded_by: impl Into<String>,
    ) -> BoxId {
        let id = self.next_id;
        self.next_id += 1;
        self.queue.push(QueuedBox {
            id,
            size,
            cargo,
            recorded_by: recorded_by.into(),
        });
        id
    }

    /// Takes a box off the queue.
    pub fn unqueue(&mut self, id: BoxId) -> Option<QueuedBox> {
        let i = self.queue.iter().position(|b| b.id == id)?;
        Some(self.queue.remove(i))
    }

    pub fn placed(&self, id: BoxId) -> Option<&PlacedBox> {
        self.boxes.iter().find(|b| b.id == id)
    }

    fn grid(&self, grid_id: &str) -> Result<&GridSpec, PlaceError> {
        self.grids
            .iter()
            .find(|g| g.id == grid_id)
            .ok_or_else(|| PlaceError::NoSuchGrid(grid_id.to_string()))
    }

    /// Where a box would land with its rear-left corner on column (`x`, `y`), or why it cannot.
    pub fn check(
        &self,
        grid_id: &str,
        size: BoxSize,
        extent: Extent,
        x: u32,
        y: u32,
    ) -> Result<Cell, PlaceError> {
        let grid = self.grid(grid_id)?;
        if size > grid.max_box_scu {
            return Err(PlaceError::TooLarge(grid.max_box_scu));
        }
        if !size.orientations(grid.cells.h).contains(&extent) {
            return Err(PlaceError::BadOrientation);
        }
        Occupancy::of(self, grid).fit(size, extent, x, y)
    }

    /// Places a queued box. The plan takes the height from the support rule.
    pub fn place(
        &mut self,
        id: BoxId,
        grid_id: &str,
        extent: Extent,
        x: u32,
        y: u32,
        placed_by: impl Into<String>,
    ) -> Result<Cell, PlaceError> {
        let queued = self
            .queue
            .iter()
            .find(|b| b.id == id)
            .ok_or(PlaceError::NotQueued(id))?;
        let cell = self.check(grid_id, queued.size, extent, x, y)?;
        let queued = self.unqueue(id).expect("found above");
        self.boxes.push(PlacedBox {
            id,
            size: queued.size,
            extent,
            grid: grid_id.to_string(),
            cell,
            cargo: queued.cargo,
            placed_by: placed_by.into(),
        });
        Ok(cell)
    }

    /// The boxes resting on a placed box.
    pub fn boxes_on_top(&self, id: BoxId) -> Vec<BoxId> {
        let Some(b) = self.placed(id) else {
            return Vec::new();
        };
        let top = b.cell.z + b.extent.z;
        let mut on_top: Vec<BoxId> = self
            .boxes
            .iter()
            .filter(|o| o.grid == b.grid && o.cell.z == top)
            .filter(|o| {
                o.cell.x < b.cell.x + b.extent.x
                    && o.cell.x + o.extent.x > b.cell.x
                    && o.cell.y < b.cell.y + b.extent.y
                    && o.cell.y + o.extent.y > b.cell.y
            })
            .map(|o| o.id)
            .collect();
        on_top.sort_unstable();
        on_top
    }

    /// Takes a placed box off the grid and back into the queue (to move it, or turn it).
    pub fn unplace(&mut self, id: BoxId) -> Result<(), RemoveError> {
        let b = self.take_placed(id)?;
        self.queue.push(QueuedBox {
            id: b.id,
            size: b.size,
            cargo: b.cargo,
            recorded_by: b.placed_by,
        });
        Ok(())
    }

    /// Removes a box from the plan, queued or placed. A placed box with boxes on it is refused.
    pub fn remove(&mut self, id: BoxId) -> Result<(), RemoveError> {
        if self.unqueue(id).is_some() {
            return Ok(());
        }
        self.take_placed(id).map(|_| ())
    }

    fn take_placed(&mut self, id: BoxId) -> Result<PlacedBox, RemoveError> {
        let i = self
            .boxes
            .iter()
            .position(|b| b.id == id)
            .ok_or(RemoveError::NoSuchBox(id))?;
        let on_top = self.boxes_on_top(id);
        if !on_top.is_empty() {
            return Err(RemoveError::BoxesOnTop(on_top));
        }
        Ok(self.boxes.remove(i))
    }

    /// Removes every box of a ledger entry, placed or queued, whatever sits on them: for a
    /// contract that is done or cleared, whose boxes have left the ship. Returns their ids.
    pub fn remove_entry(&mut self, entry: &EntryId) -> Vec<BoxId> {
        let mut gone: Vec<BoxId> = Vec::new();
        self.boxes.retain(|b| {
            b.cargo.item.entry != *entry || {
                gone.push(b.id);
                false
            }
        });
        self.queue.retain(|b| {
            b.cargo.item.entry != *entry || {
                gone.push(b.id);
                false
            }
        });
        gone.sort_unstable();
        gone
    }

    /// Recorded boxes of an item (placed and queued), in eighths of an SCU.
    pub fn item_eighths(&self, item: &ItemRef) -> u32 {
        let placed = self
            .boxes
            .iter()
            .filter(|b| b.cargo.item == *item)
            .map(|b| b.size.eighths());
        let queued = self
            .queue
            .iter()
            .filter(|b| b.cargo.item == *item)
            .map(|b| b.size.eighths());
        placed.chain(queued).sum()
    }

    /// True when the item has boxes recorded and every one of them is placed.
    pub fn item_aboard(&self, item: &ItemRef) -> bool {
        self.boxes.iter().any(|b| b.cargo.item == *item)
            && !self.queue.iter().any(|b| b.cargo.item == *item)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Empty,
    Blocked,
    Solid,
    Eighths(u8),
}

/// The fill of one grid, cell by cell, built from the plan when needed.
pub(crate) struct Occupancy {
    cells: Cells,
    slots: Vec<Slot>,
}

impl Occupancy {
    pub(crate) fn of(plan: &CargoPlan, grid: &GridSpec) -> Occupancy {
        let c = grid.cells;
        let mut occ = Occupancy {
            cells: c,
            slots: vec![Slot::Empty; (c.w * c.h * c.d) as usize],
        };
        for &[x, z, y] in &grid.blocked {
            if x < c.w && y < c.d && z < c.h {
                occ.set(x, y, z, Slot::Blocked);
            }
        }
        for b in plan.boxes.iter().filter(|b| b.grid == grid.id) {
            if b.size == BoxSize::Eighth {
                let n = match occ.get(b.cell.x, b.cell.y, b.cell.z) {
                    Slot::Eighths(n) => n + 1,
                    _ => 1,
                };
                occ.set(b.cell.x, b.cell.y, b.cell.z, Slot::Eighths(n));
                continue;
            }
            for x in b.cell.x..b.cell.x + b.extent.x {
                for y in b.cell.y..b.cell.y + b.extent.y {
                    for z in b.cell.z..b.cell.z + b.extent.z {
                        occ.set(x, y, z, Slot::Solid);
                    }
                }
            }
        }
        occ
    }

    fn index(&self, x: u32, y: u32, z: u32) -> usize {
        ((z * self.cells.d + y) * self.cells.w + x) as usize
    }

    fn get(&self, x: u32, y: u32, z: u32) -> Slot {
        self.slots[self.index(x, y, z)]
    }

    fn set(&mut self, x: u32, y: u32, z: u32, slot: Slot) {
        let i = self.index(x, y, z);
        self.slots[i] = slot;
    }

    /// The filled height of a column: the cells filled from the floor without a gap.
    fn height(&self, x: u32, y: u32) -> u32 {
        (0..self.cells.h)
            .find(|&z| {
                !matches!(
                    self.get(x, y, z),
                    Slot::Blocked | Slot::Solid | Slot::Eighths(8)
                )
            })
            .unwrap_or(self.cells.h)
    }

    pub(crate) fn fit(&self, size: BoxSize, e: Extent, x: u32, y: u32) -> Result<Cell, PlaceError> {
        let c = self.cells;
        if x + e.x > c.w || y + e.y > c.d {
            return Err(PlaceError::Outside);
        }
        let z = self.height(x, y);
        if size == BoxSize::Eighth {
            return match (z < c.h).then(|| self.get(x, y, z)) {
                None => Err(PlaceError::TooTall),
                Some(Slot::Empty | Slot::Eighths(0..=7)) => Ok(Cell { x, y, z }),
                Some(_) => Err(PlaceError::Occupied),
            };
        }
        for cx in x..x + e.x {
            for cy in y..y + e.y {
                if self.height(cx, cy) != z {
                    return Err(PlaceError::Uneven);
                }
            }
        }
        if z + e.z > c.h {
            return Err(PlaceError::TooTall);
        }
        for cx in x..x + e.x {
            for cy in y..y + e.y {
                for cz in z..z + e.z {
                    if self.get(cx, cy, cz) != Slot::Empty {
                        return Err(PlaceError::Occupied);
                    }
                }
            }
        }
        Ok(Cell { x, y, z })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn grid(id: &str, w: u32, h: u32, d: u32, max: BoxSize) -> GridSpec {
        GridSpec {
            id: id.to_string(),
            label: id.to_string(),
            cells: Cells { w, h, d },
            scu: w * h * d,
            max_box_scu: max,
            external: false,
            blocked: Vec::new(),
            at: None,
            facing: None,
            door: None,
            note: None,
            flags: Vec::new(),
            unconfirmed: None,
        }
    }

    pub(crate) fn cargo(entry: &str, item: u32, letter: &str) -> BoxCargo {
        BoxCargo {
            material: "Tungsten".to_string(),
            letter: letter.to_string(),
            item: ItemRef {
                entry: EntryId::from(entry),
                item,
            },
        }
    }

    const ONE: Extent = Extent { x: 1, y: 1, z: 1 };
    const TWO_ALONG: Extent = Extent { x: 1, y: 2, z: 1 };

    fn put(
        plan: &mut CargoPlan,
        size: BoxSize,
        e: Extent,
        x: u32,
        y: u32,
    ) -> Result<Cell, PlaceError> {
        let id = plan.queue_box(size, cargo("e1", 0, "A"), "you");
        plan.place(id, "g", e, x, y, "you")
    }

    #[test]
    fn a_two_sits_across_two_ones_but_not_a_one_and_a_gap() {
        let mut plan = CargoPlan::new("TEST", vec![grid("g", 2, 2, 2, BoxSize::Scu8)]);
        put(&mut plan, BoxSize::Scu1, ONE, 0, 0).unwrap();
        assert_eq!(
            plan.check("g", BoxSize::Scu2, TWO_ALONG, 0, 0),
            Err(PlaceError::Uneven)
        );
        put(&mut plan, BoxSize::Scu1, ONE, 0, 1).unwrap();
        assert_eq!(
            put(&mut plan, BoxSize::Scu2, TWO_ALONG, 0, 0),
            Ok(Cell { x: 0, y: 0, z: 1 })
        );
    }

    #[test]
    fn never_above_the_grid_height() {
        let mut plan = CargoPlan::new("TEST", vec![grid("g", 2, 1, 2, BoxSize::Scu4)]);
        put(&mut plan, BoxSize::Scu1, ONE, 0, 0).unwrap();
        assert_eq!(
            plan.check("g", BoxSize::Scu1, ONE, 0, 0),
            Err(PlaceError::TooTall)
        );
        let on_end = Extent { x: 1, y: 1, z: 2 };
        assert_eq!(
            plan.check("g", BoxSize::Scu2, on_end, 1, 1),
            Err(PlaceError::BadOrientation)
        );
    }

    #[test]
    fn largest_box_and_bounds() {
        let plan = CargoPlan::new("TEST", vec![grid("g", 4, 2, 4, BoxSize::Scu2)]);
        let four = Extent { x: 2, y: 2, z: 1 };
        assert_eq!(
            plan.check("g", BoxSize::Scu4, four, 0, 0),
            Err(PlaceError::TooLarge(BoxSize::Scu2))
        );
        assert_eq!(
            plan.check("g", BoxSize::Scu2, TWO_ALONG, 0, 3),
            Err(PlaceError::Outside)
        );
        assert_eq!(
            plan.check("x", BoxSize::Scu1, ONE, 0, 0),
            Err(PlaceError::NoSuchGrid("x".into()))
        );
    }

    #[test]
    fn blocked_cells_are_floor_or_ceiling() {
        let mut g = grid("g", 2, 2, 1, BoxSize::Scu2);
        g.blocked = vec![[0, 0, 0], [1, 1, 0]];
        let mut plan = CargoPlan::new("TEST", vec![g]);
        // A raised floor at x 0, a low ceiling at x 1.
        assert_eq!(
            plan.check("g", BoxSize::Scu1, ONE, 0, 0),
            Ok(Cell { x: 0, y: 0, z: 1 })
        );
        let across = Extent { x: 2, y: 1, z: 1 };
        assert_eq!(
            plan.check("g", BoxSize::Scu2, across, 0, 0),
            Err(PlaceError::Uneven)
        );
        put(&mut plan, BoxSize::Scu1, ONE, 1, 0).unwrap();
        assert_eq!(
            plan.check("g", BoxSize::Scu1, ONE, 1, 0),
            Err(PlaceError::TooTall)
        );
    }

    #[test]
    fn removal_is_refused_under_a_box() {
        let mut plan = CargoPlan::new("TEST", vec![grid("g", 1, 2, 2, BoxSize::Scu2)]);
        let low = plan.queue_box(BoxSize::Scu2, cargo("e1", 0, "A"), "you");
        plan.place(low, "g", TWO_ALONG, 0, 0, "you").unwrap();
        let high = plan.queue_box(BoxSize::Scu1, cargo("e1", 0, "A"), "you");
        plan.place(high, "g", ONE, 0, 1, "wingmate").unwrap();
        assert_eq!(plan.remove(low), Err(RemoveError::BoxesOnTop(vec![high])));
        assert_eq!(plan.unplace(low), Err(RemoveError::BoxesOnTop(vec![high])));
        plan.unplace(high).unwrap();
        assert_eq!(plan.queue.len(), 1);
        plan.remove(low).unwrap();
        plan.remove(high).unwrap();
        assert!(plan.boxes.is_empty() && plan.queue.is_empty());
    }

    #[test]
    fn eighths_go_eight_to_a_cell_and_never_mixed() {
        let mut plan = CargoPlan::new("TEST", vec![grid("g", 1, 2, 2, BoxSize::Scu2)]);
        for _ in 0..7 {
            assert_eq!(
                put(&mut plan, BoxSize::Eighth, ONE, 0, 0),
                Ok(Cell { x: 0, y: 0, z: 0 })
            );
        }
        // A part-filled cell holds no larger box beside or on it.
        assert_eq!(
            plan.check("g", BoxSize::Scu1, ONE, 0, 0),
            Err(PlaceError::Occupied)
        );
        assert_eq!(
            plan.check("g", BoxSize::Scu2, TWO_ALONG, 0, 0),
            Err(PlaceError::Occupied)
        );
        put(&mut plan, BoxSize::Eighth, ONE, 0, 0).unwrap();
        // Full, it supports the next layer.
        assert_eq!(
            put(&mut plan, BoxSize::Eighth, ONE, 0, 0),
            Ok(Cell { x: 0, y: 0, z: 1 })
        );
        put(&mut plan, BoxSize::Scu1, ONE, 0, 1).unwrap();
        assert_eq!(
            plan.check("g", BoxSize::Eighth, ONE, 0, 1),
            Ok(Cell { x: 0, y: 1, z: 1 })
        );
    }

    #[test]
    fn variant_suffix_fallback() {
        let mut ships = BTreeMap::new();
        ships.insert(
            "ANVL_Carrack".to_string(),
            Ship {
                name: "Carrack".into(),
                grids: Vec::new(),
            },
        );
        let file = GridFile {
            format: 1,
            cell_m: 1.25,
            source: serde_json::Value::Null,
            ships,
            families: BTreeMap::new(),
        };
        assert!(file.find("ANVL_Carrack").unwrap().exact);
        let m = file.find("ANVL_Carrack_Expedition").unwrap();
        assert_eq!((m.class_name, m.exact), ("ANVL_Carrack", false));
        assert!(file.find("DRAK_Golem_OX").is_none());
    }

    #[test]
    fn plan_round_trips_as_json() {
        let mut plan = CargoPlan::new("DRAK_Golem_OX", vec![grid("g", 4, 2, 8, BoxSize::Scu32)]);
        put(&mut plan, BoxSize::Scu2, TWO_ALONG, 0, 0).unwrap();
        plan.queue_box(BoxSize::Eighth, cargo("e1", 1, "A"), "you");
        let json = serde_json::to_string(&plan).unwrap();
        assert!(json.contains("\"letter\":\"A\""));
        let back: CargoPlan = serde_json::from_str(&json).unwrap();
        assert_eq!(back, plan);
        assert_eq!(
            back.item_eighths(&ItemRef {
                entry: "e1".into(),
                item: 0
            }),
            16
        );
        assert!(back.item_aboard(&ItemRef {
            entry: "e1".into(),
            item: 0
        }));
        assert!(!back.item_aboard(&ItemRef {
            entry: "e1".into(),
            item: 1
        }));
    }

    #[test]
    fn new_grids_keep_boxes_on_grids_that_stay() {
        let mut plan = CargoPlan::new(
            "TEST",
            vec![
                grid("hangar", 2, 1, 2, BoxSize::Scu2),
                grid("side", 1, 1, 2, BoxSize::Scu2),
                grid("grid-3", 1, 1, 1, BoxSize::Scu1),
            ],
        );
        let stays = plan.queue_box(BoxSize::Scu1, cargo("e1", 0, "A"), "you");
        plan.place(stays, "hangar", ONE, 0, 0, "you").unwrap();
        let goes = plan.queue_box(BoxSize::Scu1, cargo("e1", 0, "A"), "you");
        plan.place(goes, "side", ONE, 0, 1, "you").unwrap();
        let renamed = plan.queue_box(BoxSize::Scu1, cargo("e1", 0, "A"), "you");
        plan.place(renamed, "grid-3", ONE, 0, 0, "you").unwrap();
        plan.gaps.push(GapSlice {
            grid: "side".into(),
            at: 0,
        });
        let mut hangar = grid("hangar", 2, 1, 2, BoxSize::Scu2);
        hangar.label = "Hangar 1".into();
        let back = plan.set_grids(vec![
            hangar,
            grid("medical", 1, 2, 2, BoxSize::Scu1),
            grid("front", 1, 1, 1, BoxSize::Scu1),
        ]);
        assert_eq!(back, vec![goes]);
        assert_eq!(plan.placed(stays).unwrap().grid, "hangar");
        assert_eq!(plan.placed(renamed).unwrap().grid, "front");
        assert_eq!(plan.queue.len(), 1);
        assert!(plan.gaps.is_empty());
        assert_eq!(plan.grids[0].label, "Hangar 1");
    }

    #[test]
    fn a_plan_from_before_gaps_and_notes_loads() {
        let old = r#"{"ship_class":"DRAK_Cutlass_Black_BIS2950","grids":[],"boxes":[],"queue":[],"next_id":4}"#;
        let plan: CargoPlan = serde_json::from_str(old).unwrap();
        assert!(plan.gaps.is_empty() && plan.note.is_none());
        assert!(!serde_json::to_string(&plan).unwrap().contains("gaps"));
    }
}
