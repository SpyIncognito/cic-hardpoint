# sc-cargo

Hardpoint's cargo core: box sizes, ship grids and the support rule, auto-place, the place list
and matcher, the contract text parser, the contract ledger and the route planner.

Pure Rust and pure data: no IO, no clock, no async. Callers pass in the data files' text and the
time, and every state type (`CargoPlan`, `Ledger`, `Route`, `LocalPlaces`) is serde data. The host
keeps it on disk; crew sharing carries it as opaque JSON.

## Data files

Shipped in `data/` at the repository root. Each keeps its source and licence note in the file.

| File | What | Made by |
|---|---|---|
| `data/cargo-grids.json` | Every ship's grids in cells, keyed by telemetry `class_name`: size, largest box, blocked cells, door side | `tools/cargo-grids`, from the Star Citizen Wiki API plus `tools/cargo-grids/overrides.json` |
| `data/cargo-boxes.json` | The eight box sizes in metres and cells | by hand |
| `data/places/systems.json` | Systems, planets, moons, stations, gateways, rings and map radius | the project |
| `data/places/surface-places.json` | Surface places from the game's English strings (LIVE 5.0.0 build 13468618), names only | a script |
| `data/places/surface-places.api.json` | Gap fillers from the Star Citizen Wiki API's locations; only entries the strings lack are used | a script |

## Modules

| Module | What |
|---|---|
| `boxes` | `BoxSize` (1/8 to 32 SCU; JSON is the SCU number), `dims()` in cells, `orientations(max_height)` |
| `grid` | `GridFile` (the grid data, `find(class_name)` with variant-suffix fallback), `CargoPlan` (grids, placed boxes, the queue), the support rule |
| `autoplace` | `auto_place(plan, drop_order, placed_by)`: places the queue only when called |
| `places` | `PlaceIndex` (load, `find`, `find_list`, `resolve_telemetry`, `counts_as_here`, `group_of`, `body_of`), the normaliser, `LocalPlaces` |
| `parse` | `parse_objective`, `parse_page`, `clean_title` |
| `ledger` | `Ledger` and its entries, items and states; `count_check` |
| `route` | `plan_route(places, here, capacity_scu, items)` |

## API by stream

### The Cargo and Map tabs (stream D)

```rust
let grids = GridFile::from_json(include_str!("../../data/cargo-grids.json"))?;
let places = PlaceIndex::load(systems_json, surface_json, api_json)?;

// The ship: from telemetry's vehicle.state.class_name, or the dropdown.
let ship = grids.find(class_name).expect("known ship");   // ship.exact false: ask to confirm
let mut plan = CargoPlan::new(ship.class_name, ship.ship.grids.clone());

// + on a card: record a box; it waits in plan.queue.
let id = plan.queue_box(BoxSize::Scu2, BoxCargo { material, letter, item }, "you");
// By hand: the 3D ghost asks check(), then place(). The height comes from the support rule.
plan.check(grid_id, size, extent, x, y)?;                 // Ok(Cell) or a PlaceError reason
plan.place(id, grid_id, extent, x, y, "you")?;
plan.remove(id)?;                                         // RemoveError::BoxesOnTop(ids) to outline
plan.unplace(id)?;                                        // back to the queue, to move or turn it
// Auto-place, with the route's drop order.
let report = auto_place(&mut plan, &route.drop_order(), "you");  // report.unplaced stay queued

// The route (ROUTE button and the Map tab).
let route = plan_route(&places, here.as_deref(), plan.capacity_scu(), &items);
// route.steps: n, kind (pickup, drop, gateway), place, letters, scu, free_scu, here
// route.warnings: overflow, no pickup, no destination yet, no gateway
```

- `BoxSize::orientations(grid.cells.h)` lists the turns to offer; lying flat first.
- `plan.item_eighths(&item)` and `ledger::count_check(eighths, total)` give the
  match, short or over mark. `plan.item_aboard(&item)` is "all its recorded boxes placed".
- `PlaceIndex::find(text)` gives `Found`, `Ambiguous` (the player picks), `NotYetKnown` (a bare
  system name) or `Unknown { body, nearest }`. Nearest names are offered, never picked.
- Ship plan coordinates: `x` across the grid's width, `y` along its depth from the rear edge,
  `z` up. `GridSpec::door_side()` is the door edge (rear when the data has none).

### Host inputs (stream C)

Everything here is called on the host, on every frame or line, with the time in Unix ms.

```rust
// Every telemetry frame, never on a timer: the n-of-n frame before "gone" means done.
match ledger.observe_tracked(frame.as_ref(), member_id, owner, &places, now_ms) {
    Tracked::Ask { candidates } => { /* ask; then */ ledger.link_tracked(&frame, pick, member_id, owner, &places, now_ms); }
    _ => {}
}
// Allowlisted log fields only.
ledger.log_accepted(mission_id, title, member_id, owner, now_ms);
ledger.log_objective(mission_id, objective_id, text, &places);      // "New Objective"
ledger.log_objective_state(mission_id, objective_id, completed);    // <ObjectiveUpserted>
ledger.log_ended(mission_id, completed);                            // <MissionEnded> / <EndMission>
// A contract page: pasted text or text from the screen reader.
let page = parse_page(&text);        // items, largest_box, checks (fields to confirm)
ledger.add_page(&entry, &page, &places);
// Where the player is.
let here = places.here(&hierarchy);
places.counts_as_here(place, &hierarchy);   // the place or its container, never the body
places.learn(&hierarchy);                   // a place the list lacks; keep in LocalPlaces
ledger.expire(now_ms);                      // offered for clearing, never cleared by itself
```

`TrackedContract` takes `actor.state.tracked_contract.details` (contract id, title, giver,
`current_objective.text`, completed and total, `ends_at_unix_ms`). `TelemetryPlace` is one level of
`actor.state.location.hierarchy`.

### Crew sharing (stream E)

The shared ship is `CargoPlan` plus `Ledger`, serialised with serde. Treat them as opaque JSON:

- `Entry::owner` and `PlacedBox::placed_by` name crew members; letters run as one sequence per
  ship (`Ledger` holds it) and stay with their contract.
- Entry ids must be unique across the crew: pass each member's id as `id_prefix`.
- `Ledger::join_share(title, items)` joins a contract that arrives again by an in-game share
  (`Joined`, `Ask`, or `New`).
- `LocalPlaces` is local to the PC running Hardpoint and is never shared.

## Build and test

```sh
cargo test -p sc-cargo
```

`tests/hauling_test.rs` runs the LIVE 5.0.0 hauling test end to end from its real texts
(`tests/fixtures/`, no player names or coordinates).
