//! The route planner, with no distances.
//!
//! - Every pickup comes before its drop, and the free SCU is checked at each pickup.
//! - A contract can have several pickups. What is already aboard needs no pickup stop.
//! - Stops are grouped by planet, with its moons and their surface places; a place that orbits
//!   the star is its own group. All of a group's stops are done together.
//! - Within a system, rings are swept one way from where you are, nearest ring first.
//! - Each system is finished before its gateway to the next.

use crate::ids::ItemRef;
use crate::places::{PlaceId, PlaceIndex};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// One cargo item as the route needs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteItem {
    pub item: ItemRef,
    pub letter: String,
    pub scu: u32,
    pub pickup: Option<PlaceId>,
    pub destination: Option<PlaceId>,
    /// Loaded already: no pickup stop.
    pub aboard: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Pickup,
    Drop,
    /// Through a gateway into the next system.
    Gateway,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// The step number, from 1.
    pub n: u32,
    pub kind: StepKind,
    pub place: PlaceId,
    /// For a gateway, the gateway you arrive at.
    pub to: Option<PlaceId>,
    pub system: String,
    pub items: Vec<ItemRef>,
    /// The contracts' letters, in order.
    pub letters: Vec<String>,
    pub scu: u32,
    /// Free SCU after the step; below zero when the load is over capacity.
    pub free_scu: i64,
    /// True for a pickup at the place you are now.
    pub here: bool,
}

impl Step {
    pub fn overflow(&self) -> bool {
        self.free_scu < 0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Warning {
    /// A pickup that does not fit the free SCU.
    Overflow { step: u32, over_scu: u32 },
    /// No pickup place known: the item is held out of the route.
    NoPickup { item: ItemRef },
    /// No destination known yet ("Stanton System"): its drop is held unplaced.
    NoDestination { item: ItemRef },
    /// No gateway path to the system an item needs.
    NoGateway { from: String, to: String },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub steps: Vec<Step>,
    pub warnings: Vec<Warning>,
}

impl Route {
    /// Each item's place in the drop order (0 is the first drop), for auto-place.
    pub fn drop_order(&self) -> BTreeMap<ItemRef, usize> {
        let mut out = BTreeMap::new();
        for (i, item) in self
            .steps
            .iter()
            .filter(|s| s.kind == StepKind::Drop)
            .flat_map(|s| &s.items)
            .enumerate()
        {
            out.entry(item.clone()).or_insert(i);
        }
        out
    }

    /// Each item's drop stop (0 is the first stop that drops anything); items delivered at one
    /// stop share it, for auto-place's gaps between delivery places.
    pub fn drop_stops(&self) -> BTreeMap<ItemRef, usize> {
        let mut out = BTreeMap::new();
        for (i, s) in self
            .steps
            .iter()
            .filter(|s| s.kind == StepKind::Drop)
            .enumerate()
        {
            for item in &s.items {
                out.entry(item.clone()).or_insert(i);
            }
        }
        out
    }

    /// The steps that involve an item of this contract letter, as "B · steps 2 and 5" needs.
    pub fn steps_for(&self, letter: &str) -> Vec<u32> {
        self.steps
            .iter()
            .filter(|s| s.letters.iter().any(|l| l == letter))
            .map(|s| s.n)
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Inward,
    Outward,
}

struct Planner<'a> {
    places: &'a PlaceIndex,
    capacity: i64,
    load: i64,
    here: Option<PlaceId>,
    items: Vec<RouteItem>,
    aboard: BTreeSet<usize>,
    done: BTreeSet<usize>,
    way: Option<Way>,
    route: Route,
}

/// Plans the route from `here` (the place telemetry reports, if known) for a ship of
/// `capacity_scu`.
pub fn plan_route(
    places: &PlaceIndex,
    here: Option<&str>,
    capacity_scu: u32,
    items: &[RouteItem],
) -> Route {
    let mut p = Planner {
        places,
        capacity: i64::from(capacity_scu),
        load: 0,
        here: here.map(str::to_string),
        items: Vec::new(),
        aboard: BTreeSet::new(),
        done: BTreeSet::new(),
        way: None,
        route: Route::default(),
    };
    for it in items {
        if !it.aboard && it.pickup.is_none() {
            p.route.warnings.push(Warning::NoPickup {
                item: it.item.clone(),
            });
            continue;
        }
        if it.destination.is_none() {
            p.route.warnings.push(Warning::NoDestination {
                item: it.item.clone(),
            });
        }
        let i = p.items.len();
        if it.aboard {
            p.aboard.insert(i);
            p.load += i64::from(it.scu);
        }
        p.items.push(it.clone());
    }
    p.run();
    for (i, s) in p.route.steps.iter_mut().enumerate() {
        s.n = i as u32 + 1;
    }
    let over: Vec<Warning> = p
        .route
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::Pickup && s.overflow())
        .map(|s| Warning::Overflow {
            step: s.n,
            over_scu: s.free_scu.unsigned_abs() as u32,
        })
        .collect();
    p.route.warnings.extend(over);
    p.route
}

impl Planner<'_> {
    fn system_of(&self, place: &str) -> Option<String> {
        self.places.get(place).map(|p| p.system.clone())
    }

    fn group_of(&self, place: &str) -> Option<PlaceId> {
        self.places.group_of(place)
    }

    /// Pickups still to make and drops of what is aboard, by group, in one system.
    fn work_in(&self, system: &str) -> BTreeSet<PlaceId> {
        let mut groups = BTreeSet::new();
        for (i, it) in self.items.iter().enumerate() {
            if self.done.contains(&i) {
                continue;
            }
            let stop = if self.aboard.contains(&i) {
                it.destination.as_deref()
            } else {
                it.pickup.as_deref()
            };
            if let Some(stop) = stop.filter(|s| self.system_of(s).as_deref() == Some(system)) {
                groups.extend(self.group_of(stop));
            }
        }
        groups
    }

    fn run(&mut self) {
        let start = self.here.clone().or_else(|| {
            self.items
                .iter()
                .find_map(|i| i.pickup.clone().or(i.destination.clone()))
        });
        let Some(mut system) = start.as_deref().and_then(|s| self.system_of(s)) else {
            return;
        };
        let mut visited_systems = BTreeSet::new();
        loop {
            while let Some(group) = self.next_group(&system) {
                self.visit(&group);
                self.here = Some(group);
            }
            visited_systems.insert(system.clone());
            let Some(next) = self.next_system() else {
                return;
            };
            if next == system || !self.travel(&system, &next) {
                return;
            }
            system = next;
        }
    }

    /// The system the route goes to next: where a waiting pickup is, else where something
    /// aboard is dropped.
    fn next_system(&self) -> Option<String> {
        let open = |i: &usize| !self.done.contains(i);
        let waiting = (0..self.items.len())
            .filter(open)
            .find(|i| !self.aboard.contains(i));
        let stop = match waiting {
            Some(i) => self.items[i].pickup.as_deref(),
            None => (0..self.items.len())
                .filter(open)
                .find_map(|i| self.items[i].destination.as_deref()),
        };
        stop.and_then(|s| self.system_of(s))
    }

    /// Adds gateway steps from one system to another, by the fewest jumps.
    fn travel(&mut self, from: &str, to: &str) -> bool {
        let Some(path) = self.system_path(from, to) else {
            self.route.warnings.push(Warning::NoGateway {
                from: from.to_string(),
                to: to.to_string(),
            });
            return false;
        };
        for pair in path.windows(2) {
            let (Some(out), Some(arrive)) = (
                self.places.gateway(&pair[0], &pair[1]),
                self.places.gateway(&pair[1], &pair[0]),
            ) else {
                self.route.warnings.push(Warning::NoGateway {
                    from: pair[0].clone(),
                    to: pair[1].clone(),
                });
                return false;
            };
            self.push(
                StepKind::Gateway,
                out.id.clone(),
                Some(arrive.id.clone()),
                Vec::new(),
            );
            self.here = Some(arrive.id.clone());
        }
        self.way = None;
        true
    }

    fn system_path(&self, from: &str, to: &str) -> Option<Vec<String>> {
        let mut back: BTreeMap<String, String> = BTreeMap::new();
        let mut queue = VecDeque::from([from.to_string()]);
        while let Some(s) = queue.pop_front() {
            if s == to {
                let mut path = vec![s];
                while let Some(prev) = back.get(path.last().expect("not empty")) {
                    path.push(prev.clone());
                }
                path.reverse();
                return Some(path);
            }
            for (a, b) in self.places.gateway_links() {
                let next = if *a == s {
                    b
                } else if *b == s {
                    a
                } else {
                    continue;
                };
                if next != from && !back.contains_key(next) {
                    back.insert(next.clone(), s.clone());
                    queue.push_back(next.clone());
                }
            }
        }
        None
    }

    /// The group to visit next in a system: the one you are at, then the nearest ring in the
    /// way you are sweeping, turning back only when nothing is left that way.
    fn next_group(&mut self, system: &str) -> Option<PlaceId> {
        let groups = self.work_in(system);
        let current = self.here.as_deref().and_then(|h| self.group_of(h));
        if let Some(c) = current.as_ref().filter(|c| groups.contains(*c)) {
            return Some(c.clone());
        }
        let ranks = self.ring_ranks(system);
        let at = current.as_ref().and_then(|c| ranks.get(c)).copied();
        let key = |g: &PlaceId| -> (u8, u8, usize) {
            match (ranks.get(g), at) {
                (Some(&r), Some(at)) => {
                    let way = if r < at { Way::Inward } else { Way::Outward };
                    (
                        0,
                        u8::from(self.way.is_some_and(|w| w != way)),
                        r.abs_diff(at),
                    )
                }
                (Some(&r), None) => (0, 0, r),
                (None, _) => (1, 0, 0),
            }
        };
        let best = groups
            .iter()
            .min_by_key(|g| (key(g), (*g).clone()))?
            .clone();
        if let (Some(&r), Some(at)) = (ranks.get(&best), at)
            && r != at
        {
            self.way = Some(if r < at { Way::Inward } else { Way::Outward });
        }
        Some(best)
    }

    /// Each group place in a system, ranked by ring: the planets by their ring number, and a
    /// place that orbits the star at the ring nearest its map radius.
    fn ring_ranks(&self, system: &str) -> BTreeMap<PlaceId, usize> {
        let in_system = || {
            self.places
                .places()
                .iter()
                .filter(move |p| p.system == system)
        };
        let mut rings: Vec<(u32, f64)> = in_system()
            .filter_map(|p| Some((p.ring?, p.radius?)))
            .collect();
        rings.sort_by_key(|r| r.0);
        let mut out = BTreeMap::new();
        for p in
            in_system().filter(|p| self.places.group_of(&p.id).as_deref() == Some(p.id.as_str()))
        {
            let rank = match (p.ring, p.radius) {
                (Some(ring), _) => rings.iter().position(|r| r.0 == ring),
                (None, Some(radius)) => (0..rings.len()).min_by(|&a, &b| {
                    (rings[a].1 - radius)
                        .abs()
                        .total_cmp(&(rings[b].1 - radius).abs())
                }),
                (None, None) => None,
            };
            if let Some(rank) = rank {
                out.insert(p.id.clone(), rank);
            }
        }
        out
    }

    fn in_group(&self, place: Option<&str>, group: &str) -> bool {
        place.and_then(|p| self.group_of(p)).as_deref() == Some(group)
    }

    /// All of a group's stops: drops first when the pickups would not fit, then the pickups, then
    /// the drops.
    fn visit(&mut self, group: &str) {
        let pickups: Vec<usize> = (0..self.items.len())
            .filter(|i| !self.done.contains(i) && !self.aboard.contains(i))
            .filter(|&i| self.in_group(self.items[i].pickup.as_deref(), group))
            .collect();
        let pickup_scu: i64 = pickups.iter().map(|&i| i64::from(self.items[i].scu)).sum();
        if self.load + pickup_scu > self.capacity {
            self.drops(group);
        }
        for (place, list) in by_place(&self.items, &pickups, |it| it.pickup.clone()) {
            for &i in &list {
                self.aboard.insert(i);
                self.load += i64::from(self.items[i].scu);
            }
            self.push(StepKind::Pickup, place, None, list);
        }
        self.drops(group);
    }

    fn drops(&mut self, group: &str) {
        let drops: Vec<usize> = self
            .aboard
            .iter()
            .copied()
            .filter(|i| {
                !self.done.contains(i)
                    && self.in_group(self.items[*i].destination.as_deref(), group)
            })
            .collect();
        for (place, list) in by_place(&self.items, &drops, |it| it.destination.clone()) {
            for &i in &list {
                self.aboard.remove(&i);
                self.done.insert(i);
                self.load -= i64::from(self.items[i].scu);
            }
            self.push(StepKind::Drop, place, None, list);
        }
    }

    fn push(&mut self, kind: StepKind, place: PlaceId, to: Option<PlaceId>, list: Vec<usize>) {
        let mut letters: Vec<String> = list.iter().map(|&i| self.items[i].letter.clone()).collect();
        letters.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
        letters.dedup();
        let here = kind == StepKind::Pickup && self.here.as_deref() == Some(place.as_str());
        self.route.steps.push(Step {
            n: 0,
            kind,
            system: self.system_of(&place).unwrap_or_default(),
            place,
            to,
            scu: list.iter().map(|&i| self.items[i].scu).sum(),
            items: list.iter().map(|&i| self.items[i].item.clone()).collect(),
            letters,
            free_scu: self.capacity - self.load,
            here,
        });
    }
}

/// Item indexes grouped by a place, in the order each place first appears.
fn by_place(
    items: &[RouteItem],
    list: &[usize],
    place: impl Fn(&RouteItem) -> Option<PlaceId>,
) -> Vec<(PlaceId, Vec<usize>)> {
    let mut out: Vec<(PlaceId, Vec<usize>)> = Vec::new();
    for &i in list {
        let Some(p) = place(&items[i]) else { continue };
        match out.iter_mut().find(|(q, _)| *q == p) {
            Some((_, v)) => v.push(i),
            None => out.push((p, vec![i])),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::tests::index;

    fn item(n: u32, letter: &str, scu: u32, pickup: &str, dest: &str) -> RouteItem {
        RouteItem {
            item: ItemRef {
                entry: letter.into(),
                item: n,
            },
            letter: letter.into(),
            scu,
            pickup: Some(pickup.into()),
            destination: Some(dest.into()),
            aboard: false,
        }
    }

    #[test]
    fn rings_are_swept_one_way_nearest_first() {
        let places = index();
        // From ArcCorp (ring 3): Crusader (2) before Hurston (1), then microTech (4).
        let items = vec![
            item(0, "A", 1, "stanton.baijini-point", "stanton.lorville"),
            item(
                1,
                "A",
                1,
                "stanton.baijini-point",
                "stanton.seraphim-station",
            ),
            item(2, "A", 1, "stanton.baijini-point", "stanton.port-tressler"),
        ];
        let route = plan_route(&places, Some("stanton.baijini-point"), 10, &items);
        let order: Vec<&str> = route.steps.iter().map(|s| s.place.as_str()).collect();
        assert_eq!(
            order,
            [
                "stanton.baijini-point",
                "stanton.seraphim-station",
                "stanton.lorville",
                "stanton.port-tressler"
            ]
        );
        assert!(route.steps[0].here);
    }

    #[test]
    fn a_pickup_that_does_not_fit_warns() {
        let places = index();
        let items = vec![item(
            0,
            "A",
            30,
            "stanton.port-tressler",
            "stanton.lorville",
        )];
        let route = plan_route(&places, Some("stanton.port-tressler"), 20, &items);
        assert!(route.steps[0].overflow());
        assert_eq!(
            route.warnings,
            vec![Warning::Overflow {
                step: 1,
                over_scu: 10
            }]
        );
    }

    #[test]
    fn aboard_needs_no_pickup_and_unknown_drops_wait() {
        let places = index();
        let mut a = item(0, "A", 4, "stanton.port-tressler", "stanton.lorville");
        a.aboard = true;
        let mut b = item(1, "B", 2, "stanton.port-tressler", "stanton.lorville");
        b.destination = None;
        let route = plan_route(&places, Some("stanton.port-tressler"), 10, &[a, b]);
        assert_eq!(route.steps.len(), 2);
        assert_eq!(
            (route.steps[0].kind, route.steps[0].free_scu),
            (StepKind::Pickup, 4)
        );
        assert_eq!(route.steps[0].letters, ["B"]);
        assert_eq!(
            (route.steps[1].kind, route.steps[1].free_scu),
            (StepKind::Drop, 8)
        );
        assert!(route.warnings.contains(&Warning::NoDestination {
            item: ItemRef {
                entry: "B".into(),
                item: 1
            }
        }));
        assert_eq!(route.steps_for("A"), vec![2]);
    }

    #[test]
    fn a_drop_before_its_pickup_comes_back_round() {
        let places = index();
        // Picked up at microTech, dropped at Hurston: from Hurston the sweep goes out and back.
        let items = vec![item(
            0,
            "A",
            1,
            "stanton.port-tressler",
            "stanton.everus-harbor",
        )];
        let route = plan_route(&places, Some("stanton.everus-harbor"), 10, &items);
        let kinds: Vec<_> = route
            .steps
            .iter()
            .map(|s| (s.kind, s.place.as_str()))
            .collect();
        assert_eq!(
            kinds,
            [
                (StepKind::Pickup, "stanton.port-tressler"),
                (StepKind::Drop, "stanton.everus-harbor")
            ]
        );
        assert_eq!(route.drop_order().len(), 1);
        assert_eq!(route.drop_stops().len(), 1);
    }
}
