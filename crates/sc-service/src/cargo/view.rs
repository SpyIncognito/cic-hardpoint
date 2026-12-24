//! The `cargo` push: everything the Cargo and Map tabs draw, with place names and descriptions
//! filled in, so the pages hold no place data of their own beyond the star map's drawing.

use serde_json::{Value, json};

use sc_cargo::ledger::{CountCheck, Item, PlaceField, PlaceSource, count_check};
use sc_cargo::parse::clean_title;
use sc_cargo::route::Warning;
use sc_cargo::{Entry, EntryState, PlaceIndex, Route, StepKind};

use super::{CargoStore, Inner, ME, ShipEntry};

const ORBITAL: &[&str] = &[
    "station",
    "lagrange_station",
    "lagrange_point",
    "outlaw_station",
    "gateway",
    "transit_point",
];
/// Kinds a contract never picks up from or delivers to.
const NOT_A_STOP: &[&str] = &[
    "star",
    "planet",
    "moon",
    "planet_or_moon",
    "system",
    "lagrange_point",
    "transit_point",
    "gateway",
];

fn system_name(places: &PlaceIndex, system: &str) -> String {
    places
        .places()
        .iter()
        .find(|p| p.kind == "star" && p.system == system)
        .map_or_else(|| system.to_owned(), |s| s.name.clone())
}

/// A place the way the game describes it: "NB Int. Spaceport on microTech", "Port Tressler
/// above microTech", "PSS Alpha · Nyx".
pub fn describe(places: &PlaceIndex, id: &str) -> String {
    let Some(p) = places.get(id) else {
        return id.to_owned();
    };
    if p.parent
        .as_deref()
        .and_then(|q| places.get(q))
        .is_some_and(|q| q.kind == "star")
    {
        return format!("{} · {}", p.name, system_name(places, &p.system));
    }
    match places
        .body_of(id)
        .filter(|b| b != id)
        .and_then(|b| places.get(&b))
    {
        Some(body) if ORBITAL.contains(&p.kind.as_str()) => {
            format!("{} above {}", p.name, body.name)
        }
        Some(body) => format!("{} on {}", p.name, body.name),
        None => p.name.clone(),
    }
}

fn group(places: &PlaceIndex, id: &str) -> Value {
    let g = places.group_of(id).and_then(|g| places.get(&g).cloned());
    match g {
        Some(g) => json!({ "id": g.id, "name": g.name, "kind": g.kind }),
        None => Value::Null,
    }
}

fn place_name(places: &PlaceIndex, id: &str) -> String {
    places
        .get(id)
        .map_or_else(|| id.to_owned(), |p| p.name.clone())
}

fn field(places: &PlaceIndex, f: &PlaceField, suggested: Option<&str>) -> Value {
    let source = match f.source {
        None => Value::Null,
        Some(PlaceSource::Title) => json!("title"),
        Some(PlaceSource::Game) => json!("game"),
        Some(PlaceSource::Page) => json!("page"),
        // A pick that keeps the title's suggestion confirms it; another corrects it.
        Some(PlaceSource::Player) => match suggested {
            None => json!("typed"),
            Some(s) if f.text.as_deref().is_some_and(|t| same_place(places, t, s)) => {
                json!("confirmed")
            }
            Some(_) => json!("corrected"),
        },
    };
    json!({
        "text": f.text,
        "place": f.place,
        "name": f.place.as_deref().map(|p| place_name(places, p)).or_else(|| f.text.clone()),
        "desc": f.place.as_deref().map(|p| describe(places, p)),
        "source": source,
        "was": suggested,
        "gameSays": f.game_disagrees,
    })
}

fn same_place(places: &PlaceIndex, a: &str, b: &str) -> bool {
    match (places.find(a).place(), places.find(b).place()) {
        (Some(x), Some(y)) => x == y,
        _ => a.eq_ignore_ascii_case(b),
    }
}

fn check(c: CountCheck) -> Value {
    match c {
        CountCheck::None => json!({ "kind": "none" }),
        CountCheck::Match => json!({ "kind": "match" }),
        CountCheck::NoAmount => json!({ "kind": "noAmount" }),
        CountCheck::Short(e) => json!({ "kind": "short", "scu": f64::from(e) / 8.0 }),
        CountCheck::Over(e) => json!({ "kind": "over", "scu": f64::from(e) / 8.0 }),
    }
}

fn state_name(s: EntryState) -> &'static str {
    match s {
        EntryState::Open => "open",
        EntryState::LooksComplete => "looksComplete",
        EntryState::Done => "done",
        EntryState::Untracked => "untracked",
        EntryState::Expired => "expired",
    }
}

fn is_live(e: &Entry) -> bool {
    !matches!(e.state, EntryState::Done)
}

fn item_view(
    places: &PlaceIndex,
    e: &Entry,
    i: &Item,
    plan: Option<&sc_cargo::CargoPlan>,
) -> Value {
    let title = clean_title(&e.title);
    let r = e.item_ref(i);
    let eighths = plan.map_or(0, |p| p.item_eighths(&r));
    json!({
        "id": i.id,
        "commodity": i.commodity,
        "total": i.scu_total,
        "done": i.scu_done,
        "pickedUp": i.picked_up,
        "loaded": i.loaded,
        "delivered": i.delivered,
        "recorded": f64::from(eighths) / 8.0,
        "check": check(count_check(eighths, i.scu_total)),
        "aboard": plan.is_some_and(|p| p.item_aboard(&r)),
        "pickup": field(places, &i.pickup, title.from.as_deref()),
        "destination": field(places, &i.destination, title.to.as_deref()),
        "destinationSystem": i.destination_system,
        "checks": i.checks,
        "byPlayer": i.by_player,
    })
}

fn warning_text(places: &PlaceIndex, entries: &[ShipEntry], w: &Warning) -> Value {
    let item_name = |r: &sc_cargo::ItemRef| {
        entries
            .iter()
            .find(|(e, _)| e.id == r.entry)
            .and_then(|(e, _)| Some(format!("{} · {}", e.letter, e.item(r.item)?.commodity)))
            .unwrap_or_default()
    };
    match w {
        Warning::Overflow { step, over_scu } => {
            json!({ "kind": "overflow", "step": step, "text": format!("Step {step} is {over_scu} SCU over the grid") })
        }
        Warning::NoPickup { item } => {
            json!({ "kind": "noPickup", "text": format!("{}: no pickup place yet, left out of the route", item_name(item)) })
        }
        Warning::NoDestination { item } => {
            json!({ "kind": "noDestination", "text": format!("{}: destination not named yet", item_name(item)) })
        }
        Warning::NoGateway { from, to } => {
            json!({ "kind": "noGateway", "text": format!("No gateway from {} to {}", system_name(places, from), system_name(places, to)) })
        }
    }
}

fn route_view(
    places: &PlaceIndex,
    route: &Route,
    entries: &[ShipEntry],
    hierarchy: &[sc_cargo::TelemetryPlace],
    route_capacity_unknown: bool,
) -> Value {
    let steps: Vec<Value> = route
        .steps
        .iter()
        .map(|s| {
            let items: Vec<Value> = s
                .items
                .iter()
                .filter_map(|r| {
                    let (e, _) = entries.iter().find(|(e, _)| e.id == r.entry)?;
                    let i = e.item(r.item)?;
                    Some(json!({ "entry": e.id, "item": i.id, "letter": e.letter, "commodity": i.commodity, "scu": i.scu_total.unwrap_or(0) }))
                })
                .collect();
            json!({
                "n": s.n,
                "kind": match s.kind { StepKind::Pickup => "pickup", StepKind::Drop => "drop", StepKind::Gateway => "gateway" },
                "place": s.place,
                "name": place_name(places, &s.place),
                "desc": describe(places, &s.place),
                "group": group(places, &s.place),
                "system": s.system,
                "systemName": system_name(places, &s.system),
                "to": s.to,
                "toName": s.to.as_deref().map(|t| place_name(places, t)),
                "toSystem": s.to.as_deref().and_then(|t| places.get(t)).map(|t| t.system.clone()),
                "letters": s.letters,
                "items": items,
                "scu": s.scu,
                "free": if route_capacity_unknown { Value::Null } else { json!(s.free_scu) },
                "here": s.here,
                "current": places.counts_as_here(&s.place, hierarchy),
            })
        })
        .collect();
    let warnings: Vec<Value> = route
        .warnings
        .iter()
        .map(|w| warning_text(places, entries, w))
        .collect();
    json!({ "steps": steps, "warnings": warnings })
}

pub fn build(store: &CargoStore, inner: &Inner) -> Value {
    let places = &inner.places;
    let plan = store.plan(inner);
    let plan = plan.as_deref();
    let entries = store.all_entries(inner);
    let route = store.route(inner);
    let hierarchy = &inner.live.hierarchy;
    let ship = store.current(inner).map(|c| {
        let family = |class: Option<&str>| class.and_then(|t| store.grids.family_of(t));
        let telemetry = family(inner.live.class_name.as_deref());
        let grids = &c.setup.grids;
        let slots: Vec<Value> = store
            .grids
            .slots(&c.key)
            .iter()
            .map(|slot| {
                let options: Vec<Value> = slot
                    .options
                    .iter()
                    .map(|o| {
                        // The ship's total with this module, the other bays as chosen.
                        let mut with = c.selection.clone();
                        with.insert(slot.id.clone(), o.id.clone());
                        let total: u32 = store.grids.setup(&c.key, &with, false).grids.iter().map(|g| g.scu).sum();
                        json!({
                            "id": o.id,
                            "label": o.label,
                            "planned": o.planned,
                            "total": total,
                            "stated": o.scu,
                            "unconfirmed": o.grids.iter().any(|g| g.unconfirmed.is_some()),
                            "unsettled": o.unsettled,
                        })
                    })
                    .collect();
                json!({ "id": slot.id, "label": slot.label, "options": options, "selected": c.selection.get(&slot.id) })
            })
            .collect();
        let order = if c.prefs.unload.is_some() { "yours" } else if c.setup.unload.is_some() { "data" } else { "none" };
        json!({
            "className": c.key,
            "name": store.grids.name_of(&c.key),
            "scu": grids.iter().map(|g| g.scu).sum::<u32>(),
            "maxBox": grids.iter().map(|g| g.max_box_scu).max().map(sc_cargo::BoxSize::scu),
            "auto": inner.saved.ship_pick.is_none(),
            // Where the ship comes from: the seat now, the last seat, or the player's pick.
            "from": if inner.saved.ship_pick.is_some() { "picked" } else if telemetry.is_some() { "seated" } else { "lastSeated" },
            "lastSeated": family(inner.saved.last_seated.as_deref()).map(|l| l.key),
            "telemetry": telemetry.as_ref().map(|t| t.key),
            "exact": telemetry.as_ref().is_none_or(|t| t.exact),
            "slots": slots,
            "moduleFromGame": c.module_from_game,
            "unsettled": c.setup.unsettled,
            "unconfirmed": grids.iter().any(|g| g.unconfirmed.is_some()),
            "gridPrefs": {
                "order": order,
                "ranks": c.unload(),
                "dataRanks": c.setup.unload,
                "off": c.prefs.off,
                "swap": c.setup.swap.as_ref().map(|_| c.prefs.swapped),
                "swapGrids": c.setup.swap,
                "rule": sc_cargo::UNLOAD_RULE,
            },
        })
    });
    let no_ship = ship.is_none();
    let entry_views: Vec<Value> = entries
        .iter()
        .map(|(e, remote)| {
            let steps = route.steps_for(&e.letter);
            let first_drop = route.steps.iter().find(|s| s.kind == StepKind::Drop && s.letters.contains(&e.letter)).map(|s| s.place.clone());
            let at_drop = first_drop.as_deref().is_some_and(|p| places.counts_as_here(p, hierarchy))
                || (first_drop.is_none() && e.items.iter().filter_map(|i| i.destination.place.as_deref()).any(|p| places.counts_as_here(p, hierarchy)));
            let title = clean_title(&e.title);
            json!({
                "id": e.id,
                "letter": e.letter,
                "mine": remote.is_none(),
                "owner": remote.as_ref().map_or(ME, |r| r.owner.as_str()),
                "ownerName": remote.as_ref().map_or_else(|| ME.to_owned(), |r| if r.handle.is_empty() { r.owner.clone() } else { r.handle.clone() }),
                "onCrew": remote.as_ref().is_none_or(|r| r.on_crew),
                "title": e.title,
                "plainTitle": title.text,
                "titleFrom": title.from,
                "titleTo": title.to,
                "giver": e.giver,
                "manual": e.manual,
                "state": state_name(e.state),
                "doneBy": e.done_by,
                "objectiveTexts": e.objective_texts,
                "objectivesCompleted": e.objectives_completed,
                "objectivesTotal": e.objectives_total,
                "largestBox": e.largest_box,
                "endsAt": e.ends_at_ms,
                "items": e.items.iter().map(|i| item_view(places, e, i, plan)).collect::<Vec<_>>(),
                "steps": if is_live(e) { steps } else { vec![] },
                "atFirstDrop": at_drop,
                "shareDismissed": inner.saved.share_dismissed.contains(&e.id),
                "board": remote.is_none().then(|| share_state(store, inner, e)),
            })
        })
        .collect();
    let here = inner.here.as_deref().map(|h| {
        let path: Vec<&str> = hierarchy.iter().map(|l| l.display_name.as_str()).collect();
        let heading = inner.live.heading.as_ref().map(|t| {
            let place = places.resolve_telemetry(t);
            json!({ "name": place.as_deref().map_or_else(|| t.display_name.clone(), |p| place_name(places, p)), "place": place })
        });
        json!({
            "place": h,
            "name": hierarchy.last().map_or_else(|| place_name(places, h), |l| l.display_name.clone()),
            "desc": describe(places, h),
            "group": group(places, h),
            "system": places.get(h).map(|p| p.system.clone()),
            "path": path.join(" > "),
            "heading": heading,
        })
    });
    let heading_only = inner
        .here
        .is_none()
        .then(|| {
            inner
                .live
                .heading
                .as_ref()
                .map(|t| json!({ "name": t.display_name }))
        })
        .flatten();
    let crew = store.crew_view().map(|v| {
        let mut v = serde_json::to_value(v).expect("crew view serializes");
        if let Some(ships) = v.get_mut("ships").and_then(Value::as_array_mut) {
            for s in ships {
                if let Some(s) = s.as_object_mut() {
                    s.remove("plan");
                    for owned in s
                        .get_mut("entries")
                        .and_then(Value::as_array_mut)
                        .into_iter()
                        .flatten()
                    {
                        if let Some(o) = owned.as_object_mut() {
                            o.remove("entries");
                        }
                    }
                }
            }
        }
        v["using"] = json!(inner.using.as_ref().map(|u| u.ship.clone()));
        v
    });
    let ask = store.contracts.tracked_ask().map(|a| {
        let ledger = store.contracts.ledger();
        let candidates: Vec<Value> = a
            .candidates
            .iter()
            .filter_map(|id| ledger.get(id))
            .map(|e| json!({ "id": e.id, "letter": e.letter, "title": clean_title(&e.title).text }))
            .collect();
        json!({ "title": clean_title(&a.title).text, "candidates": candidates })
    });
    let settings = store.contracts.settings();
    json!({
        "type": "cargo",
        "enabled": inner.settings.tab,
        "firstRun": !inner.settings.first_run_seen,
        "sources": { "log": settings.read_game_log, "capture": settings.screenshot_capture, "windowTitle": settings.window_title, "defaultWindowTitle": sc_capture::DEFAULT_WINDOW_TITLE },
        "available": { "capture": sc_capture::available() },
        "me": ME,
        "ship": ship,
        "plan": plan,
        "entries": entry_views,
        "routed": inner.saved.routed,
        "eventMode": inner.saved.event_mode,
        "route": route_view(places, &route, &entries, hierarchy, no_ship),
        "here": here,
        "heading": heading_only,
        "crew": crew,
        "ask": ask,
        "board": board_view(store, inner),
        "fileProblem": store.file_problem,
        "saveProblem": *super::lock(&store.save_problem),
        "log": log_status(store),
    })
}

/// An own entry's Share to CIC state: `off`, `shared`, `changed` (edited since it was pushed:
/// Update CIC), `removed` (by an admin) or `refused` (by the relay, with `refused` its reason:
/// `boardFull`, `shareLimit` or `other`).
fn share_state(store: &CargoStore, inner: &Inner, e: &Entry) -> Value {
    let state = inner.saved.board.shares.get(&e.id);
    let refused = state.and_then(|s| s.refused);
    let word = match state {
        Some(s) if s.removed => "removed",
        Some(s) if s.refused.is_some() => "refused",
        Some(s) => match &s.sent {
            Some(sent) => {
                let now = store.build_share(inner, e, &sent.share);
                if super::share::fingerprint(&now) == super::share::fingerprint(sent) {
                    "shared"
                } else {
                    "changed"
                }
            }
            None => "off",
        },
        None => "off",
    };
    json!({ "state": word, "share": state.and_then(|s| s.sent.as_ref()).map(|s| s.share.clone()), "refused": refused })
}

/// The board as Hardpoint shows it: whether Share to CIC can be pressed, the tick, every row on
/// the board (this player's own from what was pushed, with today's marks), the asks for this
/// player's shares and the answers to this player's own asks.
fn board_view(store: &CargoStore, inner: &Inner) -> Value {
    let Some(board) = store.board() else {
        return Value::Null;
    };
    let view = board.view();
    let ledger = store.contracts.ledger();
    let loc = super::share::location(
        inner.saved.board.location,
        &inner.whereabouts,
        &inner.arrival,
    );
    let own: Vec<Value> = inner
        .saved
        .board
        .shared()
        .map(|(id, sent)| {
            let p = super::share::progress(sent, ledger.get(id), &inner.whereabouts, loc.clone());
            let mut v =
                serde_json::to_value(super::share::with_marks(sent, &p)).unwrap_or_default();
            v["mine"] = json!(true);
            v["entry"] = json!(id);
            v
        })
        .collect();
    let mut rows: Vec<Value> = view
        .rows
        .iter()
        .map(|r| serde_json::to_value(r).unwrap_or_default())
        .collect();
    rows.extend(own);
    let asks: Vec<Value> = view
        .asks
        .iter()
        .filter_map(|a| {
            let (id, sent) = inner.saved.board.shared().find(|(_, s)| s.share == a.share)?;
            Some(json!({ "id": a.id, "share": a.share, "from": a.from, "entry": id, "letter": sent.letter, "title": sent.title, "expiresInMs": a.expires_in_ms }))
        })
        .collect();
    json!({
        "availability": view.availability,
        "reason": view.reason,
        "ask": view.ask,
        "location": inner.saved.board.location,
        "consentSeen": inner.saved.board.consent_seen,
        "count": inner.saved.board.count(),
        "max": fleet_proto::contracts::MAX_SHARES,
        "rows": rows,
        "asks": asks,
        "mine": view.mine,
    })
}

/// The places a contract picks up from or delivers to, for the pickers and the search.
pub fn place_list(places: &PlaceIndex) -> Value {
    let list: Vec<Value> = places
        .places()
        .iter()
        .filter(|p| !NOT_A_STOP.contains(&p.kind.as_str()))
        .map(|p| json!({ "id": p.id, "name": p.name, "desc": describe(places, &p.id), "kind": p.kind, "system": p.system, "generic": p.generic }))
        .collect();
    json!({ "places": list })
}

pub fn matched(places: &PlaceIndex, text: Option<&str>) -> Value {
    let Some(text) = text else { return Value::Null };
    let place = places.find(text).place().cloned();
    json!({ "text": text, "place": place, "desc": place.as_deref().map(|p| describe(places, p)) })
}

/// The planets and moons, for "pick its planet or moon": "Daymar (Crusader, Stanton)".
pub fn bodies(places: &PlaceIndex) -> Value {
    let list: Vec<Value> = places
        .places()
        .iter()
        .filter(|p| p.kind == "planet" || p.kind == "moon")
        .map(|p| {
            let system = system_name(places, &p.system);
            let parent = p
                .parent
                .as_deref()
                .and_then(|q| places.get(q))
                .filter(|q| q.kind == "planet");
            let desc = parent.map_or_else(
                || format!("{} ({system})", p.name),
                |q| format!("{} ({}, {system})", p.name, q.name),
            );
            json!({ "id": p.id, "name": p.name, "desc": desc, "system": p.system })
        })
        .collect();
    json!({ "bodies": list })
}

/// The game log reader as the tab says it: the folder it reads, where that folder came from, and
/// the channels whose Game.log it follows.
fn log_status(store: &CargoStore) -> Value {
    let inputs = store.contracts.view();
    let channels = inputs
        .pointer("/readGameLog/channels")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let game = super::lock(&store.game).clone();
    let (folder, source) = game.map_or((None, None), |g| {
        let (f, s) = g.install();
        (Some(f.display().to_string()), Some(s.text()))
    });
    json!({ "on": inputs.pointer("/readGameLog/on").cloned().unwrap_or(Value::Bool(false)), "folder": folder, "folderSource": source, "channels": channels })
}
