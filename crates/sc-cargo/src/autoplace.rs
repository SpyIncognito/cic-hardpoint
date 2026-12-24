//! Auto-place: puts the queued boxes on the grids, only when called.
//!
//! The order: the last drop goes deepest and the first drop nearest the door; within a drop each
//! contract is kept together, and large boxes go first. Every box takes the deepest spot the
//! support rule allows, then the lowest, lying flat where it can. Deterministic: the same plan
//! and drop order always give the same placement.
//!
//! With options: an unload rank per grid places each delivery stop on a rank (see [`UNLOAD_RULE`]),
//! grids switched off are skipped, and boxes for different delivery places keep one empty slice between them in
//! a grid. A slice costs the grid's width times its height (the support rule leaves nothing above
//! an empty cell), so when the cargo does not fit, the slices are dropped one at a time, the last
//! deliveries' first, until it does.

use crate::boxes::Extent;
use crate::grid::{CargoPlan, DoorSide, GapSlice, GridSpec, Occupancy};
use crate::ids::{BoxId, ItemRef};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// How stops meet unload ranks, as the Cargo tab says it.
pub const UNLOAD_RULE: &str = "The last delivery stop goes on the last-off grids; earlier stops go on the first-off grids while they fit, and anything that doesn't fit moves to the next grids off later. An earlier stop keeps its place and a later one moves on, never the other way round. With one stop, it goes on the first-off grids. With more than two unload numbers, the earlier stops fill them in route order the same way, and the last stop always goes on the last off.";

/// What auto-place did. Boxes that did not fit stay in the queue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoPlaceReport {
    pub placed: Vec<BoxId>,
    pub unplaced: Vec<BoxId>,
    /// Boundaries between delivery places on the ship, each a possible gap.
    pub gaps: usize,
    /// Of those, the gaps given up for room.
    pub gaps_dropped: usize,
    /// Grid space switched off for auto-place.
    pub off_scu: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoPlaceOptions {
    /// Each item's drop stop; items delivered at one stop share it. Items without one count as
    /// one place after every other.
    pub stops: BTreeMap<ItemRef, usize>,
    /// Unload rank per grid id, 1 off first. Grids not named count as rank 0.
    pub unload: BTreeMap<String, u32>,
    /// Grids auto-place leaves alone.
    pub off: BTreeSet<String>,
    /// A slice between delivery places where it fits.
    pub gaps: bool,
}

/// Places every queued box it can. `drop_order` gives each item's drop position on the route
/// (0 is the first drop); items without one are treated as the last drop.
pub fn auto_place(
    plan: &mut CargoPlan,
    drop_order: &BTreeMap<ItemRef, usize>,
    placed_by: &str,
) -> AutoPlaceReport {
    auto_place_with(plan, drop_order, &AutoPlaceOptions::default(), placed_by)
}

pub fn auto_place_with(
    plan: &mut CargoPlan,
    drop_order: &BTreeMap<ItemRef, usize>,
    options: &AutoPlaceOptions,
    placed_by: &str,
) -> AutoPlaceReport {
    let mut order: Vec<_> = plan
        .queue
        .iter()
        .map(|b| {
            let drop = drop_order.get(&b.cargo.item).copied().unwrap_or(usize::MAX);
            let letter = (b.cargo.letter.len(), b.cargo.letter.clone());
            (Reverse(drop), letter, Reverse(b.size), b.id)
        })
        .collect();
    order.sort();
    let order: Vec<BoxId> = order.into_iter().map(|(_, _, _, id)| id).collect();

    let stop_of = |item: &ItemRef| options.stops.get(item).copied().unwrap_or(usize::MAX);
    let stops: Vec<usize> = plan
        .boxes
        .iter()
        .map(|b| stop_of(&b.cargo.item))
        .chain(plan.queue.iter().map(|b| stop_of(&b.cargo.item)))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let boundaries = if options.gaps {
        stops.len().saturating_sub(1)
    } else {
        0
    };
    let off_scu = plan
        .grids
        .iter()
        .filter(|g| options.off.contains(&g.id))
        .map(|g| g.scu)
        .sum();
    let had_queue = !plan.queue.is_empty();

    let ranks: Vec<u32> = if options.unload.is_empty() {
        Vec::new()
    } else {
        plan.grids
            .iter()
            .filter(|g| !options.off.contains(&g.id))
            .map(|g| options.unload.get(&g.id).copied().unwrap_or(0))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    };

    for dropped in 0..=boundaries {
        let kept = boundaries - dropped;
        // The gap after a stop holds while its boundary is among those kept (the first ones).
        let gap_after = |stop: usize| {
            stops
                .iter()
                .position(|s| *s == stop)
                .is_some_and(|i| i < kept)
        };
        let run = Run {
            options,
            stop_of: &stop_of,
            gap_after: &gap_after,
            ranks: &ranks,
        };
        let assign = (ranks.len() > 1).then(|| run.assign(plan, &order));
        let (mut trial, placed, unplaced, gaps) =
            run.place_all(plan, &order, assign.as_ref(), placed_by);
        if unplaced.is_empty() || dropped == boundaries {
            if had_queue {
                trial.gaps = gaps;
            }
            *plan = trial;
            return AutoPlaceReport {
                placed,
                unplaced,
                gaps: boundaries,
                gaps_dropped: dropped,
                off_scu,
            };
        }
    }
    unreachable!("the last try returns")
}

/// Each stop's rank (an index into the ranks, first off first), and whether its boxes must stay
/// on that rank; a stop that may spill goes on to the ranks after it, then those before.
type Assign = BTreeMap<usize, (usize, bool)>;

struct Run<'a> {
    options: &'a AutoPlaceOptions,
    stop_of: &'a dyn Fn(&ItemRef) -> usize,
    gap_after: &'a dyn Fn(usize) -> bool,
    /// The unload ranks in use, first off first.
    ranks: &'a [u32],
}

type Placed = (CargoPlan, Vec<BoxId>, Vec<BoxId>, Vec<GapSlice>);

struct Spot {
    grid: String,
    extent: Extent,
    x: u32,
    y: u32,
    gap: Option<GapSlice>,
}

/// Unload rank (the stop's own first), then how far a spot is from the deep end, then how high, then
/// how tall the box stands.
type SpotKey = (u32, u32, u32, u32, usize, u32, u32);

impl Run<'_> {
    /// Places the queued boxes in `order`; with an assignment, only the stops it names.
    fn place_all(
        &self,
        plan: &CargoPlan,
        order: &[BoxId],
        assign: Option<&Assign>,
        placed_by: &str,
    ) -> Placed {
        let mut trial = plan.clone();
        let (mut placed, mut unplaced, mut gaps) = (Vec::new(), Vec::new(), Vec::new());
        for &id in order {
            let queued = trial.queue.iter().find(|b| b.id == id).expect("queued");
            let (size, stop) = (queued.size, (self.stop_of)(&queued.cargo.item));
            let rank = match assign {
                Some(a) => match a.get(&stop) {
                    Some(r) => Some(*r),
                    None => continue,
                },
                None => None,
            };
            match self.best_spot(&trial, size, stop, rank) {
                Some(spot) => {
                    trial
                        .place(id, &spot.grid, spot.extent, spot.x, spot.y, placed_by)
                        .expect("spot was checked");
                    if let Some(gap) = spot.gap
                        && !gaps.contains(&gap)
                    {
                        gaps.push(gap);
                    }
                    placed.push(id);
                }
                None => unplaced.push(id),
            }
        }
        (trial, placed, unplaced, gaps)
    }

    /// Which rank each queued stop goes on, by [`UNLOAD_RULE`]: the last stop on the last rank;
    /// the others in route order on the first rank that holds them whole with the stops before
    /// them, never before an earlier stop's rank. A stop too big for an empty rank keeps it and
    /// spills on to the next.
    fn assign(&self, plan: &CargoPlan, order: &[BoxId]) -> Assign {
        let last_rank = self.ranks.len() - 1;
        let stops: Vec<usize> = plan
            .queue
            .iter()
            .map(|b| (self.stop_of)(&b.cargo.item))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut assign = Assign::new();
        let (earlier, last) = match stops.split_last() {
            Some((last, earlier)) if !earlier.is_empty() => (earlier, Some(*last)),
            _ => (stops.as_slice(), None),
        };
        if let Some(last) = last {
            assign.insert(last, (last_rank, false));
        }
        let fits = |assign: &Assign| {
            let (_, _, unplaced, _) = self.place_all(plan, order, Some(assign), "");
            !unplaced.iter().any(|id| {
                plan.queue
                    .iter()
                    .find(|b| b.id == *id)
                    .is_some_and(|b| Some((self.stop_of)(&b.cargo.item)) != last)
            })
        };
        let (mut rank, mut used) = (0, false);
        for &stop in earlier {
            loop {
                if rank >= last_rank {
                    assign.insert(stop, (last_rank, false));
                    break;
                }
                assign.insert(stop, (rank, true));
                if fits(&assign) {
                    used = true;
                    break;
                }
                if !used {
                    assign.insert(stop, (rank, false));
                    rank += 1;
                    break;
                }
                rank += 1;
                used = false;
            }
        }
        assign
    }

    fn best_spot(
        &self,
        plan: &CargoPlan,
        size: crate::BoxSize,
        stop: usize,
        assigned: Option<(usize, bool)>,
    ) -> Option<Spot> {
        let mut best: Option<(SpotKey, Spot)> = None;
        for (gi, grid) in plan.grids.iter().enumerate() {
            if size > grid.max_box_scu || self.options.off.contains(&grid.id) {
                continue;
            }
            let rank = self.options.unload.get(&grid.id).copied().unwrap_or(0);
            // Without an assignment the last off fills first, as before ranks met stops.
            let preference = match assigned {
                None => u32::MAX - rank,
                Some((want, strict)) => {
                    let at = self.ranks.iter().position(|r| *r == rank).unwrap_or(0);
                    if strict && at != want {
                        continue;
                    }
                    let k = self.ranks.len();
                    u32::try_from(if at >= want { at - want } else { k + want - at })
                        .unwrap_or(u32::MAX)
                }
            };
            let limit = self.depth_limit(plan, grid, stop);
            let occ = Occupancy::of(plan, grid);
            for extent in size.orientations(grid.cells.h) {
                for x in 0..grid.cells.w {
                    for y in 0..grid.cells.d {
                        let Ok(cell) = occ.fit(size, extent, x, y) else {
                            continue;
                        };
                        let (gap, cross) = depth_gap(grid, extent, x, y);
                        if gap < limit {
                            continue;
                        }
                        let key = (preference, gap, cell.z, extent.z, gi, cross, x.max(y));
                        if best.as_ref().is_none_or(|b| key < b.0) {
                            let slice = (limit > 0).then(|| GapSlice {
                                grid: grid.id.clone(),
                                at: slice_at(grid, limit - 1),
                            });
                            best = Some((
                                key,
                                Spot {
                                    grid: grid.id.clone(),
                                    extent,
                                    x,
                                    y,
                                    gap: slice,
                                },
                            ));
                        }
                    }
                }
            }
        }
        best.map(|(_, s)| s)
    }

    /// How far from the deep end a box for `stop` must start: past the boxes for later stops and
    /// one empty slice, while that gap is kept.
    fn depth_limit(&self, plan: &CargoPlan, grid: &GridSpec, stop: usize) -> u32 {
        if !(self.gap_after)(stop) {
            return 0;
        }
        plan.boxes
            .iter()
            .filter(|b| b.grid == grid.id && (self.stop_of)(&b.cargo.item) > stop)
            .map(|b| {
                let (gap, _) = depth_gap(grid, b.extent, b.cell.x, b.cell.y);
                gap + along(grid, b.extent) + 1
            })
            .max()
            .unwrap_or(0)
    }
}

/// The gap between the box and the wall facing the door, and its place across the grid.
fn depth_gap(grid: &GridSpec, e: Extent, x: u32, y: u32) -> (u32, u32) {
    let c = grid.cells;
    match grid.door_side() {
        DoorSide::Rear => (c.d - (y + e.y), x),
        DoorSide::Front => (y, x),
        DoorSide::Left => (c.w - (x + e.x), y),
        DoorSide::Right => (x, y),
    }
}

/// A box's length along the axis from the door.
fn along(grid: &GridSpec, e: Extent) -> u32 {
    match grid.door_side() {
        DoorSide::Rear | DoorSide::Front => e.y,
        DoorSide::Left | DoorSide::Right => e.x,
    }
}

/// The cell index along that axis of the slice `from_deep` cells from the deep end.
fn slice_at(grid: &GridSpec, from_deep: u32) -> u32 {
    let c = grid.cells;
    match grid.door_side() {
        DoorSide::Rear => c.d - 1 - from_deep,
        DoorSide::Front => from_deep,
        DoorSide::Left => c.w - 1 - from_deep,
        DoorSide::Right => from_deep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxes::BoxSize;
    use crate::grid::tests::{cargo, grid};

    fn item(entry: &str, n: u32) -> ItemRef {
        ItemRef {
            entry: entry.into(),
            item: n,
        }
    }

    #[test]
    fn last_drop_deepest_first_drop_by_the_door() {
        let mut plan = CargoPlan::new("TEST", vec![grid("g", 1, 1, 4, BoxSize::Scu2)]);
        let first = plan.queue_box(BoxSize::Scu2, cargo("e1", 0, "A"), "you");
        let last = plan.queue_box(BoxSize::Scu2, cargo("e1", 1, "A"), "you");
        let order = BTreeMap::from([(item("e1", 0), 0), (item("e1", 1), 1)]);
        let report = auto_place(&mut plan, &order, "you");
        assert_eq!(
            report,
            AutoPlaceReport {
                placed: vec![last, first],
                ..AutoPlaceReport::default()
            }
        );
        // The door is on the rear edge (y = 0): the last drop sits at the far end.
        assert_eq!(plan.placed(last).unwrap().cell.y, 2);
        assert_eq!(plan.placed(first).unwrap().cell.y, 0);
    }

    #[test]
    fn door_side_turns_the_depth() {
        let mut g = grid("g", 1, 1, 4, BoxSize::Scu2);
        g.door = Some(DoorSide::Front);
        let mut plan = CargoPlan::new("TEST", vec![g]);
        let last = plan.queue_box(BoxSize::Scu1, cargo("e1", 1, "A"), "you");
        auto_place(&mut plan, &BTreeMap::from([(item("e1", 1), 3)]), "you");
        assert_eq!(plan.placed(last).unwrap().cell.y, 0);
    }

    #[test]
    fn large_boxes_first_and_contracts_together() {
        let mut plan = CargoPlan::new("TEST", vec![grid("g", 2, 1, 4, BoxSize::Scu4)]);
        let b1 = plan.queue_box(BoxSize::Scu1, cargo("b", 0, "B"), "you");
        let a1 = plan.queue_box(BoxSize::Scu1, cargo("a", 0, "A"), "you");
        let a4 = plan.queue_box(BoxSize::Scu4, cargo("a", 0, "A"), "you");
        let report = auto_place(&mut plan, &BTreeMap::new(), "you");
        assert_eq!(report.placed, vec![a4, a1, b1]);
        assert_eq!(plan.placed(a4).unwrap().cell.y, 2);
    }

    #[test]
    fn returns_what_did_not_fit_and_keeps_it_queued() {
        let mut plan = CargoPlan::new("TEST", vec![grid("g", 2, 2, 2, BoxSize::Scu8)]);
        let a = plan.queue_box(BoxSize::Scu8, cargo("a", 0, "A"), "you");
        let b = plan.queue_box(BoxSize::Scu1, cargo("a", 0, "A"), "you");
        let c = plan.queue_box(BoxSize::Scu32, cargo("a", 0, "A"), "you");
        let report = auto_place(&mut plan, &BTreeMap::new(), "you");
        assert_eq!(
            report,
            AutoPlaceReport {
                placed: vec![a],
                unplaced: vec![c, b],
                ..AutoPlaceReport::default()
            }
        );
        assert_eq!(plan.queue.len(), 2);
    }

    #[test]
    fn deterministic() {
        let build = || {
            let mut plan = CargoPlan::new(
                "TEST",
                vec![
                    grid("g", 4, 2, 8, BoxSize::Scu32),
                    grid("h", 1, 2, 3, BoxSize::Scu2),
                ],
            );
            for (i, size) in [
                BoxSize::Scu2,
                BoxSize::Scu8,
                BoxSize::Scu1,
                BoxSize::Scu16,
                BoxSize::Scu2,
            ]
            .into_iter()
            .enumerate()
            {
                plan.queue_box(size, cargo("a", i as u32 % 2, "A"), "you");
            }
            auto_place(&mut plan, &BTreeMap::from([(item("a", 0), 0)]), "you");
            plan
        };
        assert_eq!(build(), build());
        assert!(build().queue.is_empty());
    }

    fn with(stops: &[(&str, u32, usize)], gaps: bool) -> AutoPlaceOptions {
        AutoPlaceOptions {
            stops: stops.iter().map(|(e, n, s)| (item(e, *n), *s)).collect(),
            gaps,
            ..AutoPlaceOptions::default()
        }
    }

    /// Two boxes for each stop, in a 1 x 1 x `d` grid; returns the plan and each stop's boxes.
    fn row(
        d: u32,
        stops: usize,
    ) -> (
        CargoPlan,
        Vec<Vec<BoxId>>,
        AutoPlaceOptions,
        BTreeMap<ItemRef, usize>,
    ) {
        let mut plan = CargoPlan::new("TEST", vec![grid("g", 1, 1, d, BoxSize::Scu1)]);
        let mut ids = Vec::new();
        let mut stop_list = Vec::new();
        for s in 0..stops {
            let n = u32::try_from(s).unwrap();
            ids.push(
                (0..2)
                    .map(|_| plan.queue_box(BoxSize::Scu1, cargo("e", n, "A"), "you"))
                    .collect(),
            );
            stop_list.push(("e", n, s));
        }
        let order = stop_list
            .iter()
            .map(|(e, n, s)| (item(e, *n), *s))
            .collect();
        (plan, ids, with(&stop_list, true), order)
    }

    fn ys(plan: &CargoPlan, ids: &[BoxId]) -> Vec<u32> {
        let mut out: Vec<u32> = ids
            .iter()
            .map(|id| plan.placed(*id).unwrap().cell.y)
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn the_last_off_grid_fills_first() {
        let mut plan = CargoPlan::new(
            "TEST",
            vec![
                grid("elevator", 1, 1, 2, BoxSize::Scu1),
                grid("side", 1, 1, 1, BoxSize::Scu1),
            ],
        );
        let first = plan.queue_box(BoxSize::Scu1, cargo("e", 0, "A"), "you");
        let last = plan.queue_box(BoxSize::Scu1, cargo("e", 1, "A"), "you");
        let order = BTreeMap::from([(item("e", 0), 0), (item("e", 1), 1)]);
        let options = AutoPlaceOptions {
            unload: BTreeMap::from([("elevator".into(), 1), ("side".into(), 2)]),
            ..with(&[("e", 0, 0), ("e", 1, 1)], false)
        };
        auto_place_with(&mut plan, &order, &options, "you");
        assert_eq!(plan.placed(last).unwrap().grid, "side");
        assert_eq!(plan.placed(first).unwrap().grid, "elevator");
        // With no ranks the deeper spot wins, as before: the elevator's back.
        let mut plain = CargoPlan::new(
            "TEST",
            vec![
                grid("elevator", 1, 1, 2, BoxSize::Scu1),
                grid("side", 1, 1, 1, BoxSize::Scu1),
            ],
        );
        let b = plain.queue_box(BoxSize::Scu1, cargo("e", 1, "A"), "you");
        auto_place(&mut plain, &order, "you");
        assert_eq!(plain.placed(b).unwrap().grid, "elevator");
    }

    #[test]
    fn a_grid_switched_off_is_skipped_and_counted() {
        let mut plan = CargoPlan::new(
            "TEST",
            vec![
                grid("a", 1, 1, 1, BoxSize::Scu1),
                grid("b", 1, 1, 1, BoxSize::Scu1),
            ],
        );
        let one = plan.queue_box(BoxSize::Scu1, cargo("e", 0, "A"), "you");
        let two = plan.queue_box(BoxSize::Scu1, cargo("e", 0, "A"), "you");
        let options = AutoPlaceOptions {
            off: BTreeSet::from(["a".to_owned()]),
            ..AutoPlaceOptions::default()
        };
        let report = auto_place_with(&mut plan, &BTreeMap::new(), &options, "you");
        assert_eq!(
            (report.placed, report.unplaced, report.off_scu),
            (vec![one], vec![two], 1)
        );
        assert_eq!(plan.placed(one).unwrap().grid, "b");
        // Placing by hand there still works.
        plan.place(two, "a", Extent { x: 1, y: 1, z: 1 }, 0, 0, "you")
            .unwrap();
    }

    #[test]
    fn a_slice_between_delivery_places() {
        let (mut plan, ids, options, order) = row(5, 2);
        let report = auto_place_with(&mut plan, &order, &options, "you");
        assert_eq!(
            (report.gaps, report.gaps_dropped, report.unplaced.len()),
            (1, 0, 0)
        );
        assert_eq!(ys(&plan, &ids[1]), vec![3, 4]);
        assert_eq!(ys(&plan, &ids[0]), vec![0, 1]);
        assert_eq!(
            plan.gaps,
            vec![GapSlice {
                grid: "g".into(),
                at: 2
            }]
        );
    }

    #[test]
    fn no_slice_within_one_place() {
        let mut plan = CargoPlan::new("TEST", vec![grid("g", 1, 1, 3, BoxSize::Scu1)]);
        let a = plan.queue_box(BoxSize::Scu1, cargo("e", 0, "A"), "you");
        let b = plan.queue_box(BoxSize::Scu1, cargo("f", 0, "B"), "you");
        let order = BTreeMap::from([(item("e", 0), 0), (item("f", 0), 1)]);
        let options = with(&[("e", 0, 0), ("f", 0, 0)], true);
        let report = auto_place_with(&mut plan, &order, &options, "you");
        assert_eq!(report.gaps, 0);
        assert_eq!(
            (
                plan.placed(b).unwrap().cell.y,
                plan.placed(a).unwrap().cell.y
            ),
            (2, 1)
        );
    }

    #[test]
    fn the_gap_goes_when_the_cargo_would_not_fit() {
        let (mut plan, ids, options, order) = row(4, 2);
        let report = auto_place_with(&mut plan, &order, &options, "you");
        assert_eq!(
            (report.gaps, report.gaps_dropped, report.unplaced.len()),
            (1, 1, 0)
        );
        assert_eq!(ys(&plan, &ids[1]), vec![2, 3]);
        assert!(plan.gaps.is_empty());
    }

    #[test]
    fn gaps_drop_from_the_last_deliveries_first() {
        // Three places need 2 + 1 + 2 + 1 + 2 = 8 cells; 7 keep only the first gap.
        let (mut plan, ids, options, order) = row(7, 3);
        let report = auto_place_with(&mut plan, &order, &options, "you");
        assert_eq!(
            (report.gaps, report.gaps_dropped, report.unplaced.len()),
            (2, 1, 0)
        );
        assert_eq!(ys(&plan, &ids[2]), vec![5, 6]);
        assert_eq!(ys(&plan, &ids[1]), vec![3, 4]);
        assert_eq!(ys(&plan, &ids[0]), vec![0, 1]);
        assert_eq!(
            plan.gaps,
            vec![GapSlice {
                grid: "g".into(),
                at: 2
            }]
        );
        // Too little room even with no gaps: said as before.
        let (mut small, _, options, order) = row(5, 3);
        let report = auto_place_with(&mut small, &order, &options, "you");
        assert_eq!((report.gaps_dropped, report.unplaced.len()), (2, 1));
    }

    #[test]
    fn no_gap_across_grids() {
        let mut plan = CargoPlan::new(
            "TEST",
            vec![
                grid("a", 1, 1, 2, BoxSize::Scu1),
                grid("b", 1, 1, 2, BoxSize::Scu1),
            ],
        );
        for n in 0..2 {
            for _ in 0..2 {
                plan.queue_box(BoxSize::Scu1, cargo("e", n, "A"), "you");
            }
        }
        let order = BTreeMap::from([(item("e", 0), 0), (item("e", 1), 1)]);
        let options = AutoPlaceOptions {
            unload: BTreeMap::from([("a".into(), 1), ("b".into(), 2)]),
            ..with(&[("e", 0, 0), ("e", 1, 1)], true)
        };
        let report = auto_place_with(&mut plan, &order, &options, "you");
        assert_eq!((report.gaps_dropped, report.unplaced.len()), (0, 0));
        assert!(
            plan.boxes
                .iter()
                .all(|b| (b.grid == "b") == (b.cargo.item.item == 1))
        );
    }

    /// The Galaxy with its cargo module: hangars and elevator off first (1), the sides last (2).
    fn galaxy() -> (CargoPlan, AutoPlaceOptions) {
        let data =
            crate::GridFile::from_json(include_str!("../../../data/cargo-grids.json")).unwrap();
        let fitted = data.setup(
            "RSI_Galaxy",
            &crate::Selection::from([("module".to_owned(), "cargo".to_owned())]),
            false,
        );
        let options = AutoPlaceOptions {
            unload: fitted.unload.clone().unwrap(),
            gaps: true,
            ..AutoPlaceOptions::default()
        };
        (CargoPlan::new("RSI_Galaxy", fitted.grids), options)
    }

    /// Loads `counts[stop]` 16 SCU boxes per stop and returns the grids each stop landed on.
    fn load_galaxy(counts: &[usize]) -> (Vec<BTreeSet<String>>, AutoPlaceReport) {
        let (mut plan, mut options) = galaxy();
        let mut order = BTreeMap::new();
        for (stop, n) in counts.iter().enumerate() {
            let it = u32::try_from(stop).unwrap();
            for _ in 0..*n {
                plan.queue_box(BoxSize::Scu16, cargo("e", it, "A"), "you");
            }
            order.insert(item("e", it), stop);
        }
        options.stops = order.clone();
        let report = auto_place_with(&mut plan, &order, &options, "you");
        let on = (0..counts.len())
            .map(|stop| {
                plan.boxes
                    .iter()
                    .filter(|b| b.cargo.item.item as usize == stop)
                    .map(|b| b.grid.clone())
                    .collect()
            })
            .collect();
        (on, report)
    }

    const FIRST_OFF: [&str; 3] = ["grid-1", "grid-2", "grid-3"];
    const SIDES: [&str; 2] = ["grid-4", "grid-5"];

    fn only(on: &BTreeSet<String>, grids: &[&str]) -> bool {
        !on.is_empty() && on.iter().all(|g| grids.contains(&g.as_str()))
    }

    #[test]
    fn galaxy_light_load_first_stop_on_the_elevator_side_last_on_the_sides() {
        let (on, report) = load_galaxy(&[2, 1, 1]);
        assert!(report.unplaced.is_empty());
        assert!(only(&on[0], &FIRST_OFF), "{on:?}");
        assert!(only(&on[1], &FIRST_OFF), "{on:?}");
        assert!(only(&on[2], &SIDES), "{on:?}");
        // One stop only: the first-off grids.
        let (on, _) = load_galaxy(&[3]);
        assert!(only(&on[0], &FIRST_OFF), "{on:?}");
    }

    #[test]
    fn galaxy_middle_load_a_stop_that_does_not_fit_moves_to_the_sides() {
        // The first-off grids hold 13 of these boxes: 10 fit, the next 6 do not.
        let (on, report) = load_galaxy(&[10, 6, 2]);
        assert!(report.unplaced.is_empty());
        assert!(only(&on[0], &FIRST_OFF), "{on:?}");
        assert!(only(&on[1], &SIDES), "{on:?}");
        assert!(only(&on[2], &SIDES), "{on:?}");
    }

    #[test]
    fn galaxy_the_first_stop_keeps_its_place_and_the_later_one_moves_on() {
        // 8 + 8 do not fit the first-off grids together: the second stop goes, never the first.
        let (on, report) = load_galaxy(&[8, 8, 2]);
        assert!(report.unplaced.is_empty());
        assert!(only(&on[0], &FIRST_OFF), "{on:?}");
        assert!(only(&on[1], &SIDES), "{on:?}");
    }

    #[test]
    fn galaxy_full_load_overflow_moves_to_the_grids_off_later() {
        // 15 boxes for the first stop: 13 fill the first-off grids, the rest go on the sides.
        let (on, report) = load_galaxy(&[15, 20, 10]);
        assert!(report.unplaced.is_empty(), "{report:?}");
        assert!(FIRST_OFF.iter().all(|g| on[0].contains(*g)), "{on:?}");
        assert!(on[0].iter().any(|g| SIDES.contains(&g.as_str())), "{on:?}");
        assert!(only(&on[1], &SIDES), "{on:?}");
        assert!(only(&on[2], &SIDES), "{on:?}");
    }

    #[test]
    fn deterministic_with_ranks_and_gaps() {
        let build = |sizes: &[BoxSize]| {
            let (mut plan, mut options) = galaxy();
            let mut order = BTreeMap::new();
            for (i, size) in sizes.iter().enumerate() {
                let it = u32::try_from(i % 3).unwrap();
                plan.queue_box(*size, cargo("e", it, "A"), "you");
                order.insert(item("e", it), i % 3);
            }
            options.stops = order.clone();
            let report = auto_place_with(&mut plan, &order, &options, "you");
            (plan, report)
        };
        let light = [
            BoxSize::Scu16,
            BoxSize::Scu8,
            BoxSize::Scu2,
            BoxSize::Scu1,
            BoxSize::Scu4,
        ];
        let (plan, report) = build(&light);
        assert!(report.gaps > 0 && report.gaps_dropped == 0, "{report:?}");
        assert_eq!((plan, report), build(&light));
        // Full enough that gaps are given up for room.
        let heavy = vec![BoxSize::Scu32; 21];
        let (plan, report) = build(&heavy);
        assert!(report.gaps_dropped > 0, "{report:?}");
        assert_eq!((plan, report), build(&heavy));
    }
}
