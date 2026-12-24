//! The LIVE 5.0.0 hauling test (19 Dec 2026) end to end: one Ling Hauling contract accepted at
//! PSS Alpha, loaded at Levski and Port Tressler, all four items delivered at NB Int. Spaceport,
//! in a Golem OX (64 SCU, one 4 x 2 x 8 grid). Then the Tungsten offer's three drops.

use sc_cargo::ledger::{CountCheck, DoneBy, PlaceSource, Tracked, count_check};
use sc_cargo::parse::Field;
use sc_cargo::route::Warning;
use sc_cargo::*;
use std::collections::BTreeMap;

const LING_TITLE: &str =
    "Cargo Hauling Opportunity with Ling Hauling | Levski > NB Int. Spaceport [100 Rep] [BP]";
const NBIS: &str = "stanton.microtech.nb-int-spaceport";
const LEVSKI: &str = "nyx.levski";
const PORT_TRESSLER: &str = "stanton.port-tressler";

fn places() -> PlaceIndex {
    PlaceIndex::load(
        include_str!("../../../data/places/systems.json"),
        include_str!("../../../data/places/surface-places.json"),
        include_str!("../../../data/places/surface-places.api.json"),
    )
    .unwrap()
}

fn golem() -> CargoPlan {
    let grids = GridFile::from_json(include_str!("../../../data/cargo-grids.json")).unwrap();
    let ship = grids.find("DRAK_Golem_OX").unwrap();
    assert!(ship.exact);
    CargoPlan::new(ship.class_name, ship.ship.grids.clone())
}

fn frame(objective: Option<&str>, completed: Option<u32>) -> TrackedContract {
    TrackedContract {
        contract_id: "f7cb7b85".into(),
        title: LING_TITLE.into(),
        giver: Some("Ling Family Hauling".into()),
        current_objective: objective.map(str::to_string),
        objectives_completed: completed,
        objectives_total: Some(4),
        ends_at_ms: None,
    }
}

fn level(id: &str, name: &str) -> TelemetryPlace {
    TelemetryPlace {
        id: id.into(),
        display_name: name.into(),
    }
}

fn route_items(ledger: &Ledger, plan: &CargoPlan) -> Vec<RouteItem> {
    ledger
        .entries
        .iter()
        .flat_map(|e| {
            e.items.iter().map(move |i| RouteItem {
                item: e.item_ref(i),
                letter: e.letter.clone(),
                scu: i.scu_total.unwrap_or(0),
                pickup: i.pickup.place.clone(),
                destination: i.destination.place.clone(),
                aboard: plan.item_aboard(&e.item_ref(i)),
            })
        })
        .collect()
}

fn summary(route: &Route) -> Vec<(StepKind, String, u32, i64)> {
    route
        .steps
        .iter()
        .map(|s| (s.kind, s.place.clone(), s.scu, s.free_scu))
        .collect()
}

#[test]
fn the_ling_contract_from_accept_to_done() {
    let places = places();
    let mut ledger = Ledger::default();
    let mut plan = golem();
    assert_eq!(plan.capacity_scu(), 64);
    assert_eq!(plan.max_box(), Some(BoxSize::Scu32));

    // Accepted at PSS Alpha: telemetry tracks the first objective, to a bare system.
    let pss_alpha = [
        level("NyxSolarSystem", "Nyx System"),
        level("NyxStar", "Nyx"),
        level(
            "AsteroidClusterBase_Nyx_Social_Keeger_001",
            "People's Service Station Alpha",
        ),
    ];
    assert_eq!(places.here(&pss_alpha).as_deref(), Some("nyx.pss-alpha"));
    let first = frame(
        Some("Deliver 0/24 SCU of Distilled Spirits to Stanton System"),
        None,
    );
    let Tracked::Created { entry } = ledger.observe_tracked(Some(&first), "me", "you", &places, 1)
    else {
        panic!()
    };
    let e = ledger.get(&entry).unwrap();
    assert_eq!(e.letter, "A");
    assert_eq!(e.items[0].destination_system.as_deref(), Some("Stanton"));
    assert_eq!(e.items[0].destination.source, Some(PlaceSource::Title));

    // The contract page names every pickup and the largest box.
    let page = parse_page(include_str!("fixtures/ling-contract-page.txt"));
    assert_eq!(page.largest_box, Some(BoxSize::Scu8));
    let read: Vec<_> = page
        .items
        .iter()
        .map(|i| (i.commodity.as_str(), i.total, i.pickup.as_deref()))
        .collect();
    assert_eq!(
        read,
        [
            ("Distilled Spirits", Some(24), Some("Levski")),
            ("Party Favors", Some(12), Some("Port Tressler")),
            ("Audio-Visual Equipment", Some(3), Some("Port Tressler")),
            ("Souvenirs", Some(3), Some("Port Tressler")),
        ]
    );
    ledger.add_page(&entry, &page, &places);
    let e = ledger.get(&entry).unwrap();
    assert_eq!(e.items.len(), 4);
    assert_eq!(e.largest_box, Some(BoxSize::Scu8));
    assert!(
        e.items
            .iter()
            .all(|i| i.destination.place.as_deref() == Some(NBIS))
    );
    assert_eq!(e.items[0].pickup.place.as_deref(), Some(LEVSKI));
    assert!(
        e.items[1..]
            .iter()
            .all(|i| i.pickup.place.as_deref() == Some(PORT_TRESSLER))
    );
    // A second snip of the same page adds nothing.
    assert!(ledger.add_page(&entry, &page, &places).is_empty());

    // At Levski with nothing aboard: the route, with the mockup's 64 SCU figures.
    let route = plan_route(
        &places,
        Some(LEVSKI),
        plan.capacity_scu(),
        &route_items(&ledger, &plan),
    );
    assert_eq!(
        summary(&route),
        [
            (StepKind::Pickup, LEVSKI.to_string(), 24, 40),
            (StepKind::Gateway, "nyx.stanton-gateway".to_string(), 0, 40),
            (StepKind::Pickup, PORT_TRESSLER.to_string(), 18, 22),
            (StepKind::Drop, NBIS.to_string(), 42, 64),
        ]
    );
    assert_eq!(route.steps[1].to.as_deref(), Some("stanton.nyx-gateway"));
    assert!(route.steps[0].here && !route.steps[2].here);
    assert!(
        route
            .steps
            .iter()
            .filter(|s| s.kind != StepKind::Gateway)
            .all(|s| s.letters == ["A"])
    );
    assert!(route.warnings.is_empty());

    // The boxes the game gave: 24 SCU of spirits as 12 x 2, queued, then auto-placed.
    let e = ledger.get(&entry).unwrap().clone();
    let cargo = |n: usize| BoxCargo {
        material: e.items[n].commodity.clone(),
        letter: e.letter.clone(),
        item: e.item_ref(&e.items[n]),
    };
    for _ in 0..12 {
        plan.queue_box(BoxSize::Scu2, cargo(0), "you");
    }
    assert_eq!(
        count_check(plan.item_eighths(&cargo(0).item), e.items[0].scu_total),
        CountCheck::Match
    );
    assert!(plan.boxes.is_empty(), "queued boxes wait for auto-place");
    let report = auto_place(&mut plan, &route.drop_order(), "you");
    assert_eq!((report.placed.len(), report.unplaced.len()), (12, 0));

    // At Port Tressler: Party Favors 6 x 2, Audio-Visual Equipment 3 x 1, Souvenirs 3 x 1.
    for (n, size, count) in [
        (1, BoxSize::Scu2, 6),
        (2, BoxSize::Scu1, 3),
        (3, BoxSize::Scu1, 3),
    ] {
        for _ in 0..count {
            plan.queue_box(size, cargo(n), "wingmate");
        }
    }
    let report = auto_place(&mut plan, &route.drop_order(), "wingmate");
    assert_eq!((report.placed.len(), report.unplaced.len()), (12, 0));
    assert_eq!(plan.boxes.len(), 24);
    for (n, item) in e.items.iter().enumerate() {
        assert_eq!(
            count_check(plan.item_eighths(&cargo(n).item), item.scu_total),
            CountCheck::Match,
            "{}",
            item.commodity
        );
    }

    // Loaded: the load here is not a stop; only the drop is left.
    let route = plan_route(
        &places,
        Some(PORT_TRESSLER),
        plan.capacity_scu(),
        &route_items(&ledger, &plan),
    );
    assert_eq!(
        summary(&route),
        [(StepKind::Drop, NBIS.to_string(), 42, 64)]
    );

    // Revision 2, after the jump, names the destination. It agrees with the page.
    let rev2 = frame(
        Some("Deliver 0/24 SCU of Distilled Spirits to NB Int. Spaceport"),
        None,
    );
    assert_eq!(
        ledger.observe_tracked(Some(&rev2), "me", "you", &places, 2),
        Tracked::Updated {
            entry: entry.clone()
        }
    );
    assert_eq!(
        ledger.get(&entry).unwrap().items[0]
            .destination
            .game_disagrees,
        None
    );

    // At New Babbage the spaceport counts as here; telemetry never says "NB Int. Spaceport".
    let new_babbage = [
        level("StantonSolarSystem", "Stanton System"),
        level("StantonStar", "Stanton"),
        level("Stanton4", "microTech"),
        level("Stanton4_NewBabbage", "New Babbage"),
    ];
    assert!(places.counts_as_here(NBIS, &new_babbage));

    // 4 of 4, revision 3, then the tracked contract is gone: done, kept until cleared.
    ledger.observe_tracked(Some(&frame(None, Some(4))), "me", "you", &places, 3);
    assert_eq!(ledger.get(&entry).unwrap().state, EntryState::LooksComplete);
    ledger.observe_tracked(None, "me", "you", &places, 4);
    let done = ledger.get(&entry).unwrap();
    assert_eq!(
        (done.state, done.done_by),
        (EntryState::Done, Some(DoneBy::Telemetry))
    );
    assert_eq!(plan.remove_entry(&entry).len(), 24);

    // Kept across a restart.
    let saved = serde_json::to_string(&ledger).unwrap();
    assert_eq!(serde_json::from_str::<Ledger>(&saved).unwrap(), ledger);
}

#[test]
fn the_tungsten_offer() {
    let places = places();
    let page = parse_page(include_str!("fixtures/tungsten-offer.txt"));
    assert_eq!(page.largest_box, Some(BoxSize::Scu4));
    assert_eq!(page.items.len(), 3);

    let nb = &page.items[0];
    assert_eq!(
        (nb.done, nb.total),
        (Some(0), None),
        "\"O/S\": the S is marked, not guessed"
    );
    assert_eq!(nb.checks[0].field, Field::Total);
    assert_eq!(
        (page.items[1].total, page.items[2].total),
        (Some(6), Some(9))
    );

    let want = [
        NBIS,
        "stanton.microtech.sakura-sun-goldenrod-workcenter",
        "stanton.microtech.greycat-stanton-iv-production-complex-a",
    ];
    for (item, want) in page.items.iter().zip(want) {
        assert_eq!(
            places
                .find(item.destination.as_deref().unwrap())
                .place()
                .map(String::as_str),
            Some(want)
        );
        assert_eq!(
            places
                .find(item.pickup.as_deref().unwrap())
                .place()
                .map(String::as_str),
            Some(PORT_TRESSLER)
        );
        assert_eq!(places.group_of(want).as_deref(), Some("stanton.microtech"));
    }

    // Once the player fixes the 5: one pickup, three drops on one planet.
    let mut ledger = Ledger::default();
    let entry = ledger.add_manual("me", "you", "Member | Small Haul | from Port Tressler", 1);
    ledger.add_page(&entry, &page, &places);
    let mut items = route_items(&ledger, &golem());
    items[0].scu = 5;
    let route = plan_route(&places, Some(PORT_TRESSLER), 64, &items);
    let kinds: Vec<_> = route.steps.iter().map(|s| (s.kind, s.free_scu)).collect();
    assert_eq!(
        kinds,
        [
            (StepKind::Pickup, 44),
            (StepKind::Drop, 49),
            (StepKind::Drop, 55),
            (StepKind::Drop, 64)
        ]
    );
    assert!(
        route
            .warnings
            .iter()
            .all(|w| !matches!(w, Warning::Overflow { .. }))
    );
    let order = route.drop_order();
    assert_eq!(order.len(), 3);
    assert!(BTreeMap::from_iter(order.into_iter().map(|(k, v)| (v, k))).len() == 3);
}

#[test]
fn hauling_test_location_ids() {
    let places = places();
    let ids = [
        ("Nyx_Levski", "Levski", LEVSKI),
        ("RR_MIC_LEO", "Port Tressler", PORT_TRESSLER),
        ("Stanton4_NewBabbage", "New Babbage", "stanton.new-babbage"),
        (
            "AsteroidClusterBase_Nyx_Social_Keeger_001",
            "People's Service Station Alpha",
            "nyx.pss-alpha",
        ),
        ("RR_JP_NyxCastra", "Stanton Gateway", "nyx.stanton-gateway"),
        ("RR_JP_StantonMagnus", "Nyx Gateway", "stanton.nyx-gateway"),
    ];
    for (id, name, want) in ids {
        assert_eq!(
            places.resolve_telemetry(&level(id, name)).as_deref(),
            Some(want),
            "{id}"
        );
    }
}

#[test]
fn the_log_lines_of_the_same_run() {
    let places = places();
    let mut ledger = Ledger::default();
    let entry = ledger.log_accepted("66889f2a", "Cargo Hauling Opportunity with Ling Hauling | Levski > NB Int. Spaceport <EM4>[100 Rep] [BP]</EM4>", "me", "you", 1);
    let lines = [
        "Deliver 0/24 SCU of Distilled Spirits to Stanton System",
        "Deliver 0/12 SCU of Party Favors to Stanton System",
        "Deliver 0/3 SCU of Audio-Visual Equipment to Stanton System",
        "Deliver 0/3 SCU of Souvenirs to Stanton System",
    ];
    for (n, line) in lines.iter().enumerate() {
        ledger.log_objective("66889f2a", &format!("dropoff_6b98ba6d_{n}"), line, &places);
    }
    let totals: Vec<_> = ledger
        .get(&entry)
        .unwrap()
        .items
        .iter()
        .map(|i| i.scu_total)
        .collect();
    assert_eq!(totals, [Some(24), Some(12), Some(3), Some(3)]);
    for n in 0..4 {
        ledger.log_objective_state("66889f2a", &format!("dropoff_6b98ba6d_{n}"), true);
    }
    ledger.log_ended("66889f2a", true);
    assert_eq!(ledger.get(&entry).unwrap().state, EntryState::Done);
    assert!(
        ledger
            .get(&entry)
            .unwrap()
            .items
            .iter()
            .all(|i| i.delivered)
    );
}

const ROOKIE: &str = "Rookie | <EM3>DIRECT</EM3> Small Haul | microTech Logistics Depot S4LD01 > Port Tressler <EM4>[BP]*</EM4>";

fn rookie(objective: &str) -> TrackedContract {
    TrackedContract {
        contract_id: "0000aa11".into(),
        title: ROOKIE.into(),
        giver: None,
        current_objective: Some(objective.into()),
        objectives_completed: Some(0),
        objectives_total: Some(2),
        ends_at_ms: None,
    }
}

/// A direct connection: telemetry gives only the current objective (Waste, objective 0 of 2).
/// The player adds Scrap by hand; when Scrap becomes the current objective it joins that item.
#[test]
fn a_telemetry_only_contract_takes_the_players_item_and_never_doubles_it() {
    let places = places();
    let mut ledger = Ledger::default();
    let Tracked::Created { entry } = ledger.observe_tracked(
        Some(&rookie("Deliver 0/7 SCU of Waste to Port Tressler")),
        "me",
        "you",
        &places,
        1,
    ) else {
        panic!()
    };
    let e = ledger.get(&entry).unwrap();
    assert_eq!(
        (e.items.len(), e.objectives_total),
        (1, Some(2)),
        "1 of 2 known"
    );
    assert_eq!(
        e.items[0].pickup.place.as_deref(),
        Some("stanton.microtech.microtech-logistics-depot-s4ld01")
    );
    assert_eq!(e.items[0].destination.place.as_deref(), Some(PORT_TRESSLER));

    let scrap = ledger.add_item(&entry, "Scrap", Some(7)).unwrap();
    let tressler = places.get(PORT_TRESSLER).unwrap().clone();
    ledger.pick_place(&entry, scrap, false, &tressler);
    let mut next = rookie("Deliver 2/7 SCU of Scrap to Port Tressler");
    next.objectives_completed = Some(1);
    assert_eq!(
        ledger.observe_tracked(Some(&next), "me", "you", &places, 2),
        Tracked::Updated {
            entry: entry.clone()
        }
    );
    let e = ledger.get(&entry).unwrap();
    assert_eq!(e.items.len(), 2, "no second Scrap");
    let s = e.item(scrap).unwrap();
    assert_eq!(
        (s.scu_done, s.scu_total),
        (Some(2), Some(7)),
        "the game's progress on the player's item"
    );
    assert!(ledger.edit_item(&entry, scrap, Some("Scrap"), Some(8)));
    assert!(
        !ledger.edit_item(&entry, 0, Some("Gold"), None),
        "the game's item is not the player's to edit"
    );
    assert!(ledger.remove_item(&entry, scrap));
    assert!(!ledger.remove_item(&entry, 0));
}
