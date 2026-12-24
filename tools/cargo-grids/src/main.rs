//! Generates `data/cargo-grids.json`.
//!
//! Reads the Star Citizen Wiki API's vehicle list (`/api/v2/vehicles`, every page joined into one
//! JSON array, saved beforehand: this tool does not fetch), converts metres to cells (1.25 m),
//! merges `tools/cargo-grids/overrides.json` and writes the grids keyed by `class_name`.
//!
//! The largest box per grid comes from the overrides when they give one. Otherwise it is the
//! larger of the API's `max_scu_box` and the largest box that fits its `max_size`, never larger
//! than a box that fits the grid itself; a grid where the two API fields disagree is flagged.
//!
//! Editions with the same grids under the same name fold into their base ship (and take its
//! overrides), and the overrides' `families` give ships their module slots. A module option with
//! a `class` takes that class's grids beyond the base ship's.
//!
//! Usage: cargo-grids <vehicles.json> [overrides.json] [out.json]

use sc_cargo::grid::{Cells, DoorSide};
use sc_cargo::{BoxSize, Family, GridFile, GridSpec, ModuleSlot, Ship};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::process::ExitCode;

const CELL_M: f64 = 1.25;

#[derive(Deserialize)]
struct Vehicle {
    class_name: String,
    name: String,
    #[serde(default)]
    game_name: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    cargo_grids: Vec<ApiGrid>,
}

#[derive(Deserialize)]
struct ApiGrid {
    width: f64,
    height: f64,
    length: f64,
    scu: Option<f64>,
    max_scu_box: Option<f64>,
    max_size: Option<Size>,
    #[serde(default)]
    external: bool,
}

#[derive(Deserialize)]
struct Size {
    x: f64,
    y: f64,
    z: f64,
}

#[derive(Deserialize, Default)]
struct Overrides {
    #[serde(default)]
    ships: BTreeMap<String, ShipOverride>,
    #[serde(default)]
    families: BTreeMap<String, FamilyOverride>,
}

#[derive(Deserialize, Default)]
struct FamilyOverride {
    /// For a ship the API lists without grids.
    name: Option<String>,
    #[serde(default)]
    slots: Vec<ModuleSlot>,
}

#[derive(Deserialize, Default)]
struct ShipOverride {
    credit: Option<String>,
    #[serde(default)]
    grids: Vec<GridOverride>,
    /// Grids the API lacks, written in full.
    #[serde(default)]
    extra_grids: Vec<GridSpec>,
    #[serde(default)]
    flags: Vec<String>,
}

#[derive(Deserialize, Default)]
struct GridOverride {
    index: usize,
    id: Option<String>,
    label: Option<String>,
    max_box_scu: Option<BoxSize>,
    #[serde(default)]
    blocked: Vec<[u32; 3]>,
    at: Option<[i32; 2]>,
    facing: Option<u16>,
    door: Option<DoorSide>,
    unconfirmed: Option<String>,
}

fn cells(m: f64) -> u32 {
    (m / CELL_M).round() as u32
}

/// The largest box with some orientation inside `w` x `h` x `d` cells.
fn largest_fitting(w: u32, h: u32, d: u32) -> Option<BoxSize> {
    BoxSize::ALL
        .into_iter()
        .rev()
        .find(|s| s.orientations(h).iter().any(|e| e.x <= w && e.y <= d))
}

fn grid_from_api(
    index: usize,
    g: &ApiGrid,
    o: Option<&GridOverride>,
    credit: Option<&str>,
) -> GridSpec {
    let c = Cells {
        w: cells(g.width),
        h: cells(g.height),
        d: cells(g.length),
    };
    let fits_grid = largest_fitting(c.w, c.h, c.d);
    let api_box = g
        .max_scu_box
        .and_then(|s| BoxSize::from_scu(s.round() as u32));
    let size_box = g.max_size.as_ref().and_then(|s| {
        let mut dims = [cells(s.x), cells(s.y), cells(s.z)];
        dims.sort_unstable();
        // The box's height is its smallest side here; any turn of it is tried by largest_fitting.
        largest_fitting(dims[1], dims[0], dims[2])
    });
    let mut flags = Vec::new();
    if api_box.is_some() && size_box.is_some() && api_box != size_box {
        let scu = |b: Option<BoxSize>| b.map_or(0.0, BoxSize::scu);
        flags.push(format!(
            "API max_scu_box {} and max_size box {} SCU disagree",
            scu(api_box),
            scu(size_box)
        ));
    }
    let fallback = api_box
        .max(size_box)
        .min(fits_grid)
        .unwrap_or(BoxSize::Scu1);
    let max_box_scu = match o.and_then(|o| o.max_box_scu) {
        Some(m) => {
            flags.clear();
            m.min(fits_grid.unwrap_or(m))
        }
        None => fallback,
    };
    let scu = g.scu.map(|s| s.round() as u32).unwrap_or(c.w * c.h * c.d);
    let blocked = o.map(|o| o.blocked.clone()).unwrap_or_default();
    if c.w * c.h * c.d - blocked.len() as u32 != scu {
        flags.push(format!(
            "cells less blocked ({}) differ from the API's scu ({scu})",
            c.w * c.h * c.d - blocked.len() as u32
        ));
    }
    GridSpec {
        id: o
            .and_then(|o| o.id.clone())
            .unwrap_or_else(|| format!("grid-{}", index + 1)),
        label: o
            .and_then(|o| o.label.clone())
            .unwrap_or_else(|| format!("Grid {}", index + 1)),
        cells: c,
        scu,
        max_box_scu,
        external: g.external,
        blocked,
        at: o.and_then(|o| o.at),
        facing: o.and_then(|o| o.facing),
        door: o.and_then(|o| o.door),
        note: o.and(credit).map(str::to_string),
        flags,
        unconfirmed: o.and_then(|o| o.unconfirmed.clone()),
    }
}

fn run(vehicles_path: &str, overrides_path: &str, out_path: &str) -> Result<usize, String> {
    let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let vehicles: Vec<Vehicle> =
        serde_json::from_str(&read(vehicles_path)?).map_err(|e| format!("{vehicles_path}: {e}"))?;
    let overrides: Overrides = match std::fs::read_to_string(overrides_path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{overrides_path}: {e}"))?,
        Err(_) => Overrides::default(),
    };

    let mut version = None;
    let mut ships = BTreeMap::new();
    for v in &vehicles {
        let o = overrides
            .ships
            .get(&v.class_name)
            .or_else(|| base_override(&vehicles, &overrides, v));
        if v.cargo_grids.is_empty() && o.is_none_or(|o| o.extra_grids.is_empty()) {
            continue;
        }
        version = version.or(v.version.clone());
        let credit = o.and_then(|o| o.credit.as_deref());
        let mut grids: Vec<GridSpec> = v
            .cargo_grids
            .iter()
            .enumerate()
            .map(|(i, g)| {
                grid_from_api(
                    i,
                    g,
                    o.and_then(|o| o.grids.iter().find(|go| go.index == i)),
                    credit,
                )
            })
            .collect();
        if let Some(o) = o {
            grids.extend(o.extra_grids.iter().cloned());
            if let Some(first) = grids.first_mut() {
                first.flags.extend(o.flags.iter().cloned());
            }
        }
        let name = v.game_name.clone().unwrap_or_else(|| v.name.clone());
        ships.insert(v.class_name.clone(), Ship { name, grids });
    }
    for class in overrides.ships.keys().filter(|k| !ships.contains_key(*k)) {
        eprintln!("note: override for {class}, which the API list lacks");
    }
    let families = families(&vehicles, &overrides, &ships)?;

    let file = GridFile {
        format: 1,
        cell_m: CELL_M,
        source: serde_json::json!({
            "name": "Star Citizen Wiki API",
            "url": "https://api.star-citizen.wiki/api/v2/vehicles",
            "licence": "The API's code is MIT; its data values carry no stated licence. Used: class_name, name and the cargo grid sizes only.",
            "game_version": version,
            "overrides": "tools/cargo-grids/overrides.json, by the Hardpoint project; where a value leans on the Ratjack cargo grid chart (4.10.3) the grid's note credits it",
            "generator": "tools/cargo-grids",
        }),
        ships,
        families,
    };
    let count = file.ships.len();
    let mut text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    text.push('\n');
    std::fs::write(out_path, text).map_err(|e| format!("{out_path}: {e}"))?;
    Ok(count)
}

/// An edition with no override of its own takes its base ship's (`DRAK_Cutlass_Black_BIS2950`
/// takes `DRAK_Cutlass_Black`'s) when the two have the same name and the same number of grids.
fn base_override<'a>(
    vehicles: &[Vehicle],
    overrides: &'a Overrides,
    v: &Vehicle,
) -> Option<&'a ShipOverride> {
    overrides.ships.iter().find_map(|(base, o)| {
        let b = vehicles.iter().find(|b| b.class_name == *base)?;
        (v.class_name.starts_with(&format!("{base}_"))
            && b.name == v.name
            && b.cargo_grids.len() == v.cargo_grids.len())
        .then_some(o)
    })
}

/// What makes two ships' grids the same for folding: everything but names and box limits.
fn shape(s: &Ship) -> Vec<(sc_cargo::grid::Cells, u32, bool, Vec<[u32; 3]>)> {
    s.grids
        .iter()
        .map(|g| (g.cells, g.scu, g.external, g.blocked.clone()))
        .collect()
}

fn families(
    vehicles: &[Vehicle],
    overrides: &Overrides,
    ships: &BTreeMap<String, Ship>,
) -> Result<BTreeMap<String, Family>, String> {
    let module_classes: Vec<&str> = overrides
        .families
        .values()
        .flat_map(|f| &f.slots)
        .flat_map(|s| &s.options)
        .filter_map(|o| o.class.as_deref())
        .collect();
    let mut out = BTreeMap::new();
    for (key, f) in &overrides.families {
        let base: Vec<&str> = ships
            .get(key)
            .map(|s| s.grids.iter().map(|g| g.id.as_str()).collect())
            .unwrap_or_default();
        let mut slots = f.slots.clone();
        for o in slots.iter_mut().flat_map(|s| &mut s.options) {
            let Some(class) = &o.class else { continue };
            let ship = ships
                .get(class)
                .ok_or_else(|| format!("module class {class} has no grids"))?;
            o.grids.extend(
                ship.grids
                    .iter()
                    .filter(|g| !base.contains(&g.id.as_str()))
                    .cloned(),
            );
        }
        let name = ships
            .get(key)
            .map(|s| s.name.clone())
            .or_else(|| f.name.clone())
            .or_else(|| {
                vehicles
                    .iter()
                    .find(|v| v.class_name == *key)
                    .map(|v| v.game_name.clone().unwrap_or_else(|| v.name.clone()))
            })
            .ok_or_else(|| format!("family {key} has no name"))?;
        out.insert(
            key.clone(),
            Family {
                name,
                editions: Vec::new(),
                slots,
            },
        );
    }
    let mut by_name: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (class, s) in ships {
        if !module_classes.contains(&class.as_str()) && !out.contains_key(class) {
            by_name.entry(&s.name).or_default().push(class);
        }
    }
    for (name, classes) in by_name.into_iter().filter(|(_, c)| c.len() > 1) {
        let base = classes
            .iter()
            .find(|b| {
                classes
                    .iter()
                    .all(|c| c == *b || c.starts_with(&format!("{b}_")))
            })
            .unwrap_or(&classes[0]);
        let editions: Vec<String> = classes
            .iter()
            .filter(|c| *c != base && shape(&ships[**c]) == shape(&ships[*base]))
            .map(|c| (*c).to_owned())
            .collect();
        if !editions.is_empty() {
            out.insert(
                (*base).to_owned(),
                Family {
                    name: name.to_owned(),
                    editions,
                    slots: Vec::new(),
                },
            );
        }
    }
    Ok(out)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(vehicles) = args.first() else {
        eprintln!("usage: cargo-grids <vehicles.json> [overrides.json] [out.json]");
        return ExitCode::from(2);
    };
    let overrides = args
        .get(1)
        .map_or("tools/cargo-grids/overrides.json", String::as_str);
    let out = args.get(2).map_or("data/cargo-grids.json", String::as_str);
    match run(vehicles, overrides, out) {
        Ok(n) => {
            println!("wrote {out}: {n} ships");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(w: f64, h: f64, l: f64, max: f64, size: [f64; 3]) -> ApiGrid {
        ApiGrid {
            width: w,
            height: h,
            length: l,
            scu: None,
            max_scu_box: Some(max),
            max_size: Some(Size {
                x: size[0],
                y: size[1],
                z: size[2],
            }),
            external: true,
        }
    }

    #[test]
    fn golem_from_the_api_and_the_chart() {
        let g = api(5.0, 2.5, 10.0, 1.0, [1.25, 1.25, 1.25]);
        let plain = grid_from_api(0, &g, None, None);
        assert_eq!(plain.cells, Cells { w: 4, h: 2, d: 8 });
        assert_eq!(plain.max_box_scu, BoxSize::Scu1);
        let o = GridOverride {
            max_box_scu: Some(BoxSize::Scu32),
            ..GridOverride::default()
        };
        let chart = grid_from_api(0, &g, Some(&o), Some("Ratjack cargo grid chart, 4.10.3"));
        assert_eq!(chart.max_box_scu, BoxSize::Scu32);
        assert_eq!(
            chart.note.as_deref(),
            Some("Ratjack cargo grid chart, 4.10.3")
        );
    }

    #[test]
    fn max_size_counts_but_never_past_the_grid() {
        // The Asgard: max_scu_box 16, max_size 2.5 x 2.5 x 10 m, a 32.
        let asgard = grid_from_api(
            0,
            &api(6.25, 5.0, 11.25, 16.0, [2.5, 2.5, 10.0]),
            None,
            None,
        );
        assert_eq!(asgard.max_box_scu, BoxSize::Scu32);
        assert_eq!(asgard.flags.len(), 1);
        // A grid one cell wide and high (the Aurora's) takes at most a 2.
        let side = grid_from_api(
            1,
            &api(1.25, 1.25, 3.75, 32.0, [10.0, 2.5, 2.5]),
            None,
            None,
        );
        assert_eq!(side.max_box_scu, BoxSize::Scu2);
    }
}
