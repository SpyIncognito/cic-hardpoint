//! The place list and the matcher.
//!
//! Built from `data/places/systems.json` (systems, planets, moons, stations, gateways),
//! `surface-places.json` (the game strings' surface places) and the gap fillers in
//! `surface-places.api.json` (only entries the game strings lack). Places that appear in both
//! main files (the landing zones) become one place with both ids.

mod normalise;

pub use normalise::{edit_distance, name_key, normalise, strip_status};

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A place id, such as `stanton.port-tressler` or `stanton.microtech.nb-int-spaceport`.
pub type PlaceId = String;

/// One place on the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub id: PlaceId,
    pub name: String,
    /// The type as the data names it (`planet`, `moon`, `station`, `landing_zone`, `outpost`, ...).
    pub kind: String,
    pub system: String,
    /// The place it orbits or stands on: the star, a planet, a moon or a landing zone.
    pub parent: Option<PlaceId>,
    /// The place it is inside (a spaceport in its landing zone, a room in a station).
    pub within: Option<PlaceId>,
    pub ring: Option<u32>,
    pub addressed_name: Option<String>,
    pub other_names: Vec<String>,
    /// Location ids telemetry reports here, and the game strings' key.
    pub telemetry_ids: Vec<String>,
    pub gateway_to: Option<String>,
    /// A destination phrase ("a cave on Daymar"), not a name.
    pub generic: bool,
    pub status: Option<String>,
    /// Its position outwards from the star, for the ring sweep (a fraction of the outer ring).
    pub radius: Option<f64>,
}

/// The result of matching a place text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaceMatch {
    Found {
        place: PlaceId,
    },
    /// Several places carry the name; the player picks.
    Ambiguous {
        places: Vec<PlaceId>,
    },
    /// A bare system name ("Stanton System"): the place is not yet known.
    NotYetKnown {
        system: String,
    },
    /// No match. The body the text names, if any, and the nearest names to offer (never picked
    /// for the player).
    Unknown {
        body: Option<PlaceId>,
        nearest: Vec<PlaceId>,
    },
}

impl PlaceMatch {
    pub fn place(&self) -> Option<&PlaceId> {
        match self {
            PlaceMatch::Found { place } => Some(place),
            _ => None,
        }
    }
}

/// One level of telemetry's location hierarchy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryPlace {
    pub id: String,
    pub display_name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("{file}: {source}")]
    Json {
        file: &'static str,
        source: serde_json::Error,
    },
}

const NEAREST: usize = 5;

/// The place list, indexed for matching.
#[derive(Debug, Clone)]
pub struct PlaceIndex {
    places: Vec<Place>,
    by_id: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
    by_addressed: HashMap<String, Vec<usize>>,
    by_location_id: HashMap<String, usize>,
    /// String key prefixes to bodies (`Stanton4` is microTech).
    prefix_body: BTreeMap<String, PlaceId>,
    gateway_links: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct SystemsFile {
    places: Vec<SystemsPlace>,
    #[serde(default)]
    gateway_links: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct SystemsPlace {
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    system: String,
    parent: Option<String>,
    ring: Option<u32>,
    telemetry_id: Option<String>,
    #[serde(default)]
    pos: Option<Pos>,
    #[serde(default)]
    gateway_to: Option<String>,
    #[serde(default)]
    full_name: Option<String>,
}

#[derive(Deserialize)]
struct Pos {
    radius: Option<f64>,
    near: Option<String>,
}

#[derive(Deserialize)]
struct SurfaceFile {
    places: Vec<SurfacePlace>,
    #[serde(default)]
    prefix_body: BTreeMap<String, PrefixBody>,
}

#[derive(Deserialize)]
struct PrefixBody {
    body: String,
}

#[derive(Deserialize)]
struct SurfacePlace {
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    body: Option<String>,
    system: String,
    #[serde(default)]
    within: Option<String>,
    #[serde(default)]
    addressed_name: Option<String>,
    #[serde(default)]
    other_names: Vec<String>,
    #[serde(default)]
    telemetry_ids: Vec<String>,
    #[serde(default)]
    string_key: Option<String>,
    #[serde(default)]
    generic: bool,
    #[serde(default)]
    status: Option<String>,
}

#[derive(Deserialize)]
struct ApiFile {
    places_missing_from_starcitizen_tools: Vec<ApiPlace>,
}

#[derive(Deserialize)]
struct ApiPlace {
    #[serde(flatten)]
    place: SurfacePlace,
    in_game_strings: bool,
}

fn parse<T: for<'de> Deserialize<'de>>(file: &'static str, text: &str) -> Result<T, LoadError> {
    serde_json::from_str(text).map_err(|source| LoadError::Json { file, source })
}

impl PlaceIndex {
    /// Builds the list from the three data files' text.
    pub fn load(
        systems_json: &str,
        surface_json: &str,
        api_json: &str,
    ) -> Result<PlaceIndex, LoadError> {
        let systems: SystemsFile = parse("systems.json", systems_json)?;
        let surface: SurfaceFile = parse("surface-places.json", surface_json)?;
        let api: ApiFile = parse("surface-places.api.json", api_json)?;

        let mut index = PlaceIndex {
            places: Vec::new(),
            by_id: HashMap::new(),
            by_name: HashMap::new(),
            by_addressed: HashMap::new(),
            by_location_id: HashMap::new(),
            prefix_body: surface
                .prefix_body
                .into_iter()
                .map(|(k, v)| (k, v.body))
                .collect(),
            gateway_links: systems.gateway_links,
        };

        let near_radius: HashMap<String, Option<f64>> = systems
            .places
            .iter()
            .map(|p| (p.id.clone(), p.pos.as_ref().and_then(|pos| pos.radius)))
            .collect();
        for p in systems.places {
            let radius = p.pos.as_ref().and_then(|pos| {
                pos.radius
                    .or_else(|| pos.near.as_ref().and_then(|n| near_radius[n]))
            });
            let mut other_names = Vec::new();
            other_names.extend(p.full_name);
            index.push(Place {
                id: p.id,
                name: p.name,
                kind: p.kind,
                system: p.system,
                parent: p.parent,
                within: None,
                ring: p.ring,
                addressed_name: None,
                other_names,
                telemetry_ids: p.telemetry_id.into_iter().collect(),
                gateway_to: p.gateway_to,
                generic: false,
                status: None,
                radius,
            });
        }

        let mut withins: Vec<(usize, String)> = Vec::new();
        let extra = api
            .places_missing_from_starcitizen_tools
            .into_iter()
            .filter(|a| !a.in_game_strings)
            .map(|a| a.place);
        for s in surface.places.into_iter().chain(extra) {
            if let Some(i) = index.same_as_system_place(&s) {
                index.merge(i, s);
                continue;
            }
            let i = index.places.len();
            if let Some(w) = &s.within {
                withins.push((i, w.clone()));
            }
            let parent = s.body.clone();
            index.push(Place {
                id: s.id,
                name: s.name,
                kind: s.kind,
                system: s.system,
                parent,
                within: None,
                ring: None,
                addressed_name: s.addressed_name,
                other_names: s.other_names,
                telemetry_ids: s.telemetry_ids.into_iter().chain(s.string_key).collect(),
                gateway_to: None,
                generic: s.generic,
                status: s.status,
                radius: None,
            });
        }
        for (i, within) in withins {
            index.places[i].within = index.resolve_within(i, &within);
        }
        for i in 0..index.places.len() {
            index.index_names(i);
        }
        Ok(index)
    }

    fn push(&mut self, place: Place) {
        self.by_id.insert(place.id.clone(), self.places.len());
        self.places.push(place);
    }

    /// A surface entry that is a landing zone or station already in systems.json.
    fn same_as_system_place(&self, s: &SurfacePlace) -> Option<usize> {
        let key = name_key(&s.name);
        self.places.iter().position(|p| {
            p.ring.is_none()
                && !p.generic
                && p.kind != "moon"
                && p.kind != "planet"
                && name_key(&p.name) == key
                && p.parent.is_some()
                && p.parent == s.body
        })
    }

    fn merge(&mut self, i: usize, s: SurfacePlace) {
        self.by_id.insert(s.id, i);
        let p = &mut self.places[i];
        if p.addressed_name.is_none() {
            p.addressed_name = s.addressed_name;
        }
        p.other_names.extend(s.other_names);
        for id in s.telemetry_ids.into_iter().chain(s.string_key) {
            if !p.telemetry_ids.contains(&id) {
                p.telemetry_ids.push(id);
            }
        }
    }

    /// A `within` value is an id, or a name on the same body.
    fn resolve_within(&self, i: usize, within: &str) -> Option<PlaceId> {
        if let Some(&w) = self.by_id.get(within) {
            return Some(self.places[w].id.clone());
        }
        let key = name_key(within);
        let body = self.places[i].parent.as_deref();
        self.places
            .iter()
            .enumerate()
            .find(|(j, p)| {
                *j != i
                    && name_key(&p.name) == key
                    && (body.is_none() || self.body_of(&p.id).as_deref() == body)
            })
            .map(|(_, p)| p.id.clone())
    }

    fn index_names(&mut self, i: usize) {
        let p = &self.places[i];
        let mut names: BTreeSet<String> = BTreeSet::from([name_key(&p.name)]);
        names.extend(p.other_names.iter().map(|n| name_key(n)));
        let addressed = p.addressed_name.as_deref().map(normalise);
        let ids = p.telemetry_ids.clone();
        for n in names.into_iter().filter(|n| !n.is_empty()) {
            self.by_name.entry(n).or_default().push(i);
        }
        if let Some(a) = addressed {
            self.by_addressed.entry(a).or_default().push(i);
        }
        for id in ids {
            self.by_location_id.entry(id).or_insert(i);
        }
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    pub fn places(&self) -> &[Place] {
        &self.places
    }

    /// A place by its id, or by an id it was merged from.
    pub fn get(&self, id: &str) -> Option<&Place> {
        self.by_id.get(id).map(|&i| &self.places[i])
    }

    fn is_body(p: &Place) -> bool {
        matches!(p.kind.as_str(), "planet" | "moon")
    }

    /// The next place up: the container, else what it orbits or stands on.
    pub fn up(&self, id: &str) -> Option<&Place> {
        let p = self.get(id)?;
        p.within
            .as_deref()
            .or(p.parent.as_deref())
            .and_then(|u| self.get(u))
    }

    /// The planet or moon a place is on or at.
    pub fn body_of(&self, id: &str) -> Option<PlaceId> {
        let mut p = self.get(id)?;
        loop {
            if Self::is_body(p) {
                return Some(p.id.clone());
            }
            p = self.up(&p.id)?;
        }
    }

    /// The route group: the planet a place belongs to (with its moons and their places), or the
    /// place itself when it orbits the star.
    pub fn group_of(&self, id: &str) -> Option<PlaceId> {
        let mut p = self.get(id)?;
        loop {
            match self.up(&p.id) {
                Some(up) if up.kind != "star" => p = up,
                _ => return Some(p.id.clone()),
            }
        }
    }

    /// The place a place is inside, such as New Babbage for NB Int. Spaceport.
    pub fn container_of(&self, id: &str) -> Option<&Place> {
        self.get(id)?.within.as_deref().and_then(|w| self.get(w))
    }

    /// The gateway in `from` that leads to `to`.
    pub fn gateway(&self, from: &str, to: &str) -> Option<&Place> {
        self.places
            .iter()
            .find(|p| p.system == from && p.gateway_to.as_deref() == Some(to))
    }

    /// Systems joined by a gateway.
    pub fn gateway_links(&self) -> &[(String, String)] {
        &self.gateway_links
    }

    // ---------- Matching text ----------

    /// Matches a place text from the game or the player: a bare name, an addressed name
    /// ("X on Y", "X in Z", "X above Y") or a bare system name.
    pub fn find(&self, text: &str) -> PlaceMatch {
        let (bare, _) = strip_status(text);
        let n = normalise(bare);
        if n.is_empty() {
            return PlaceMatch::Unknown {
                body: None,
                nearest: Vec::new(),
            };
        }
        if let Some(system) = self.system_named(&n) {
            return PlaceMatch::NotYetKnown { system };
        }
        if let Some(hits) = self.by_addressed.get(&n) {
            return self.pick(hits.clone());
        }
        if let Some(hits) = self.by_name.get(&name_key(bare)) {
            return self.pick(hits.clone());
        }
        if let Some((left, right)) = split_address(&n) {
            let anchors: Vec<usize> = self
                .by_name
                .get(&name_key(right))
                .cloned()
                .unwrap_or_default();
            if let Some(hits) = self.by_name.get(&name_key(left)) {
                let kept: Vec<usize> = hits
                    .iter()
                    .copied()
                    .filter(|&h| anchors.iter().any(|&a| self.is_under(h, a)))
                    .collect();
                if !kept.is_empty() {
                    return self.pick(kept);
                }
            }
            let body = anchors
                .iter()
                .find_map(|&a| self.body_of(&self.places[a].id));
            return PlaceMatch::Unknown {
                nearest: self.nearest(left, body.as_deref()),
                body,
            };
        }
        PlaceMatch::Unknown {
            body: None,
            nearest: self.nearest(&n, None),
        }
    }

    /// Matches a list of places ("A, B and C"), or one place when the whole text is one.
    pub fn find_list(&self, text: &str) -> Vec<PlaceMatch> {
        let whole = self.find(text);
        if !matches!(whole, PlaceMatch::Unknown { .. }) {
            return vec![whole];
        }
        let parts: Vec<&str> = text
            .split([',', '\n', ';'])
            .flat_map(|p| p.split(" and "))
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        if parts.len() < 2 {
            return vec![whole];
        }
        parts.into_iter().map(|p| self.find(p)).collect()
    }

    fn pick(&self, mut hits: Vec<usize>) -> PlaceMatch {
        hits.sort_unstable();
        hits.dedup();
        match hits.as_slice() {
            [one] => PlaceMatch::Found {
                place: self.places[*one].id.clone(),
            },
            _ => PlaceMatch::Ambiguous {
                places: hits.iter().map(|&h| self.places[h].id.clone()).collect(),
            },
        }
    }

    fn system_named(&self, n: &str) -> Option<String> {
        let name = n.strip_suffix(" system").unwrap_or(n);
        self.places
            .iter()
            .find(|p| p.kind == "star" && normalise(&p.name) == name)
            .map(|p| p.system.clone())
    }

    /// True when `anchor` is `place` or one of the places above it.
    fn is_under(&self, place: usize, anchor: usize) -> bool {
        let target = &self.places[anchor].id;
        let mut p = Some(&self.places[place]);
        while let Some(cur) = p {
            if &cur.id == target {
                return true;
            }
            p = self.up(&cur.id);
        }
        false
    }

    /// The nearest names to a text that matched nothing, on the body when one is named.
    pub fn nearest(&self, text: &str, body: Option<&str>) -> Vec<PlaceId> {
        let key = name_key(text);
        let limit = (key.chars().count() / 2).max(2);
        let mut scored: Vec<(usize, &str)> = self
            .places
            .iter()
            .filter(|p| !p.generic && p.kind != "star")
            .filter(|p| body.is_none_or(|b| self.body_of(&p.id).as_deref() == Some(b)))
            .map(|p| (edit_distance(&key, &name_key(&p.name)), p.id.as_str()))
            .filter(|(d, _)| *d <= limit)
            .collect();
        scored.sort();
        scored
            .into_iter()
            .take(NEAREST)
            .map(|(_, id)| id.to_string())
            .collect()
    }

    // ---------- Telemetry ----------

    /// The place a telemetry location id names: an id seen there, a string key, a body's key
    /// prefix (`Stanton4`), or a system or star (`StantonSolarSystem`, `StantonStar`). Falls back
    /// to the display name when it names one place.
    pub fn resolve_telemetry(&self, level: &TelemetryPlace) -> Option<PlaceId> {
        if let Some(&i) = self.by_location_id.get(&level.id) {
            return Some(self.places[i].id.clone());
        }
        if let Some(body) = self.prefix_body.get(&level.id) {
            return Some(body.clone());
        }
        let system = level
            .id
            .strip_suffix("SolarSystem")
            .or_else(|| level.id.strip_suffix("Star"));
        if let Some(star) =
            system.and_then(|s| self.places.iter().find(|p| p.kind == "star" && p.name == s))
        {
            return Some(star.id.clone());
        }
        match self.find(&level.display_name) {
            PlaceMatch::Found { place } => Some(place),
            _ => None,
        }
    }

    /// Where telemetry says the player is: the innermost level that resolves.
    pub fn here(&self, hierarchy: &[TelemetryPlace]) -> Option<PlaceId> {
        hierarchy
            .iter()
            .rev()
            .find_map(|l| self.resolve_telemetry(l))
    }

    /// True when a place counts as here: telemetry reports it, or the place it is inside. Bodies,
    /// stars and systems never count, since they hold many drop-offs.
    pub fn counts_as_here(&self, place: &str, hierarchy: &[TelemetryPlace]) -> bool {
        let Some(p) = self.get(place) else {
            return false;
        };
        let reported: Vec<PlaceId> = hierarchy
            .iter()
            .filter_map(|l| self.resolve_telemetry(l))
            .filter(|id| {
                self.get(id)
                    .is_some_and(|r| !Self::is_body(r) && r.kind != "star")
            })
            .collect();
        let container = self
            .container_of(place)
            .filter(|c| !Self::is_body(c))
            .map(|c| &c.id);
        reported.iter().any(|r| *r == p.id || Some(r) == container)
    }

    /// The body telemetry puts the player on or at, for "on microTech".
    pub fn body_here(&self, hierarchy: &[TelemetryPlace]) -> Option<PlaceId> {
        self.here(hierarchy).and_then(|h| self.body_of(&h))
    }

    /// Adds a place telemetry reported that the list lacks, under its resolved parent. Only the
    /// place is recorded: its id, name and parent. Returns its id, or None when nothing is new.
    pub fn learn(&mut self, hierarchy: &[TelemetryPlace]) -> Option<PlaceId> {
        let (inner, outer) = hierarchy.split_last()?;
        if self.resolve_telemetry(inner).is_some() {
            return None;
        }
        let parent = outer.iter().rev().find_map(|l| self.resolve_telemetry(l))?;
        let system = self.get(&parent)?.system.clone();
        let id = format!("{parent}.learned.{}", inner.id);
        let i = self.places.len();
        self.push(Place {
            id: id.clone(),
            name: inner.display_name.clone(),
            kind: "learned".to_string(),
            system,
            parent: Some(parent),
            within: None,
            ring: None,
            addressed_name: None,
            other_names: Vec::new(),
            telemetry_ids: vec![inner.id.clone()],
            gateway_to: None,
            generic: false,
            status: None,
            radius: None,
        });
        self.index_names(i);
        Some(id)
    }
}

impl PlaceIndex {
    /// A place the list lacks, on the planet or moon the player picked for it: it then matches
    /// its text, and the route groups it with that body. Returns its id (the same one again for
    /// the same text), or None when `body` is not a planet or moon.
    pub fn add_on_body(&mut self, text: &str, body: &str) -> Option<PlaceId> {
        let b = self.get(body).filter(|b| Self::is_body(b))?.clone();
        let slug: String = normalise(text)
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
        let id = format!("{}.picked.{}", b.id, slug.trim_matches('-'));
        if self.get(&id).is_some() {
            return Some(id);
        }
        let i = self.places.len();
        self.push(Place {
            id: id.clone(),
            name: text.trim().to_string(),
            kind: "picked".to_string(),
            system: b.system.clone(),
            parent: Some(b.id.clone()),
            within: None,
            ring: None,
            addressed_name: None,
            other_names: Vec::new(),
            telemetry_ids: Vec::new(),
            gateway_to: None,
            generic: false,
            status: None,
            radius: None,
        });
        self.index_names(i);
        Some(id)
    }
}

/// Splits an addressed text at its last " on ", " in ", " at ", " near ", " above " or
/// " around ".
fn split_address(n: &str) -> Option<(&str, &str)> {
    [" on ", " in ", " at ", " near ", " above ", " around "]
        .iter()
        .filter_map(|sep| n.rfind(sep).map(|i| (i, sep.len())))
        .max()
        .map(|(i, len)| (&n[..i], &n[i + len..]))
}

/// What the player and telemetry taught the PC running Hardpoint: the body picked for a text
/// that matched nothing, and places learned from telemetry. Kept locally, never shared.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LocalPlaces {
    /// Normalised text to the body the player picked.
    pub bodies: BTreeMap<String, PlaceId>,
    /// Hierarchies telemetry reported at places the list lacked.
    pub learned: Vec<Vec<TelemetryPlace>>,
    /// The text as the player saw it, keyed as `bodies`.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
}

impl LocalPlaces {
    pub fn remember_body(&mut self, text: &str, body: &str) {
        self.bodies.insert(normalise(text), body.to_string());
        self.names.insert(normalise(text), text.trim().to_string());
    }

    pub fn body_for(&self, text: &str) -> Option<&PlaceId> {
        self.bodies.get(&normalise(text))
    }

    /// Adds the learned places to an index (on start).
    pub fn apply(&self, index: &mut PlaceIndex) {
        for h in &self.learned {
            index.learn(h);
        }
        for (key, body) in &self.bodies {
            index.add_on_body(self.names.get(key).unwrap_or(key), body);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn index() -> PlaceIndex {
        PlaceIndex::load(
            include_str!("../../../../data/places/systems.json"),
            include_str!("../../../../data/places/surface-places.json"),
            include_str!("../../../../data/places/surface-places.api.json"),
        )
        .unwrap()
    }

    fn t(id: &str, name: &str) -> TelemetryPlace {
        TelemetryPlace {
            id: id.to_string(),
            display_name: name.to_string(),
        }
    }

    fn found(m: PlaceMatch) -> PlaceId {
        m.place()
            .cloned()
            .unwrap_or_else(|| panic!("not found: {m:?}"))
    }

    #[test]
    fn landing_zones_are_one_place() {
        let idx = index();
        let nb = idx.get("stanton.microtech.new-babbage").unwrap();
        assert_eq!(nb.id, "stanton.new-babbage");
        assert!(
            nb.telemetry_ids
                .contains(&"Stanton4_NewBabbage".to_string())
        );
        assert_eq!(found(idx.find("New Babbage")), "stanton.new-babbage");
    }

    #[test]
    fn hauling_test_places_match() {
        let idx = index();
        let nbis = "stanton.microtech.nb-int-spaceport";
        assert_eq!(found(idx.find("NB Int. Spaceport on microTech")), nbis);
        assert_eq!(found(idx.find("NB Int. Spaceport")), nbis);
        assert_eq!(found(idx.find("Levski")), "nyx.levski");
        assert_eq!(found(idx.find("Levski.")), "nyx.levski");
        assert_eq!(found(idx.find("Port Tressler")), "stanton.port-tressler");
        assert_eq!(
            found(idx.find("Port Tressler above microTech")),
            "stanton.port-tressler"
        );
        assert_eq!(
            found(idx.find("Sakura Sun Goldenrod Workcenter on microTech")),
            "stanton.microtech.sakura-sun-goldenrod-workcenter"
        );
        assert_eq!(
            found(idx.find("Greycat Stanton IV Production Complex-A")),
            "stanton.microtech.greycat-stanton-iv-production-complex-a"
        );
        assert_eq!(
            found(idx.find("People's Service Station Alpha")),
            "nyx.pss-alpha"
        );
    }

    #[test]
    fn a_bare_system_is_not_yet_known() {
        let idx = index();
        assert_eq!(
            idx.find("Stanton System"),
            PlaceMatch::NotYetKnown {
                system: "stanton".into()
            }
        );
        assert_eq!(
            idx.find("Nyx System"),
            PlaceMatch::NotYetKnown {
                system: "nyx".into()
            }
        );
    }

    #[test]
    fn near_names_are_offered_on_the_named_body_never_picked() {
        let idx = index();
        let m = idx.find("NB Int. Spaceprt on microTech");
        let PlaceMatch::Unknown { body, nearest } = m else {
            panic!("{m:?}")
        };
        assert_eq!(body.as_deref(), Some("stanton.microtech"));
        assert_eq!(nearest[0], "stanton.microtech.nb-int-spaceport");
        assert!(
            nearest
                .iter()
                .all(|p| idx.body_of(p).as_deref() == Some("stanton.microtech"))
        );
    }

    #[test]
    fn repeated_names_are_ambiguous_unless_addressed() {
        let idx = index();
        assert!(matches!(
            idx.find("Derelict Outpost"),
            PlaceMatch::Ambiguous { .. }
        ));
        let on_monox = idx.find("Derelict Outpost on Monox");
        assert_eq!(idx.body_of(&found(on_monox)).as_deref(), Some("pyro.monox"));
    }

    #[test]
    fn lists() {
        let idx = index();
        let got = idx.find_list("Port Tressler, NB Int. Spaceport and Levski");
        let ids: Vec<_> = got.into_iter().map(found).collect();
        assert_eq!(
            ids,
            [
                "stanton.port-tressler",
                "stanton.microtech.nb-int-spaceport",
                "nyx.levski"
            ]
        );
        assert_eq!(idx.find_list("Dudley & Daughters").len(), 1);
    }

    #[test]
    fn telemetry_ids_from_the_hauling_test() {
        let idx = index();
        let cases = [
            ("Nyx_Levski", "Levski", "nyx.levski"),
            ("RR_MIC_LEO", "Port Tressler", "stanton.port-tressler"),
            ("Stanton4_NewBabbage", "New Babbage", "stanton.new-babbage"),
            (
                "AsteroidClusterBase_Nyx_Social_Keeger_001",
                "People's Service Station Alpha",
                "nyx.pss-alpha",
            ),
            ("RR_JP_NyxCastra", "Stanton Gateway", "nyx.stanton-gateway"),
            ("RR_JP_StantonMagnus", "Nyx Gateway", "stanton.nyx-gateway"),
            ("Stanton4", "microTech", "stanton.microtech"),
            (
                "Stanton4_NewBab_NBIS",
                "NB Int. Spaceport",
                "stanton.microtech.nb-int-spaceport",
            ),
            ("StantonStar", "Stanton", "stanton.stanton"),
            ("NyxSolarSystem", "Nyx System", "nyx.nyx"),
        ];
        for (id, name, want) in cases {
            assert_eq!(
                idx.resolve_telemetry(&t(id, name)).as_deref(),
                Some(want),
                "{id}"
            );
        }
    }

    #[test]
    fn body_ids_come_from_key_prefixes() {
        let idx = index();
        assert_eq!(
            idx.resolve_telemetry(&t("Stanton2b", "?")).as_deref(),
            Some("stanton.daymar")
        );
        assert_eq!(
            idx.group_of("stanton.daymar").as_deref(),
            Some("stanton.crusader")
        );
    }

    fn at_new_babbage() -> Vec<TelemetryPlace> {
        vec![
            t("StantonSolarSystem", "Stanton System"),
            t("StantonStar", "Stanton"),
            t("Stanton4", "microTech"),
            t("Stanton4_NewBabbage", "New Babbage"),
        ]
    }

    #[test]
    fn the_spaceport_counts_as_here_at_new_babbage() {
        let idx = index();
        let here = at_new_babbage();
        assert!(idx.counts_as_here("stanton.microtech.nb-int-spaceport", &here));
        assert!(idx.counts_as_here("stanton.new-babbage", &here));
        // One way: at the spaceport, the zone does not count as here.
        let at_port = vec![
            t("Stanton4", "microTech"),
            t("Stanton4_NewBab_NBIS", "NB Int. Spaceport"),
        ];
        assert!(!idx.counts_as_here("stanton.new-babbage", &at_port));
        // The body never counts.
        let on_planet = &here[..3];
        assert!(!idx.counts_as_here("stanton.microtech.nb-int-spaceport", on_planet));
        assert!(!idx.counts_as_here("stanton.microtech.sakura-sun-goldenrod-workcenter", &here));
        assert_eq!(idx.body_here(&here).as_deref(), Some("stanton.microtech"));
    }

    #[test]
    fn groups_join_moons_and_places_to_their_planet() {
        let idx = index();
        assert_eq!(
            idx.group_of("stanton.microtech.nb-int-spaceport")
                .as_deref(),
            Some("stanton.microtech")
        );
        assert_eq!(
            idx.group_of("stanton.port-tressler").as_deref(),
            Some("stanton.microtech")
        );
        assert_eq!(idx.group_of("nyx.levski").as_deref(), Some("nyx.levski"));
        assert_eq!(
            idx.group_of("nyx.levski.cafe-musain").as_deref(),
            Some("nyx.levski")
        );
        assert_eq!(
            idx.container_of("stanton.microtech.nb-int-spaceport")
                .unwrap()
                .id,
            "stanton.new-babbage"
        );
    }

    #[test]
    fn learns_a_place_from_telemetry() {
        let mut idx = index();
        let h = vec![
            t("NyxSolarSystem", "Nyx System"),
            t("NyxStar", "Nyx"),
            t("Nyx1_Sector7_Outpost", "Outpost Seven"),
        ];
        let id = idx.learn(&h).unwrap();
        assert_eq!(idx.get(&id).unwrap().parent.as_deref(), Some("nyx.nyx"));
        assert_eq!(idx.here(&h), Some(id));
        assert_eq!(idx.learn(&h), None);
        let mut local = LocalPlaces::default();
        local.remember_body("Some Unknown Place", "stanton.daymar");
        assert_eq!(
            local.body_for("some unknown place.").map(String::as_str),
            Some("stanton.daymar")
        );
    }

    #[test]
    fn a_body_picked_for_an_unknown_place_is_remembered_and_grouped() {
        let mut idx = index();
        assert!(idx.find("Hidden Outpost Zeta").place().is_none());
        assert_eq!(
            idx.add_on_body("Hidden Outpost Zeta", "stanton.stanton"),
            None,
            "a star is not a body"
        );
        let id = idx
            .add_on_body("Hidden Outpost Zeta", "stanton.daymar")
            .unwrap();
        assert_eq!(
            idx.add_on_body("Hidden Outpost Zeta", "stanton.daymar")
                .as_deref(),
            Some(id.as_str())
        );
        assert_eq!(idx.find("hidden outpost zeta").place(), Some(&id));
        assert_eq!(idx.group_of(&id).as_deref(), Some("stanton.crusader"));
        let mut local = LocalPlaces::default();
        local.remember_body("Hidden Outpost Zeta", "stanton.daymar");
        let back: LocalPlaces =
            serde_json::from_str(&serde_json::to_string(&local).unwrap()).unwrap();
        let mut fresh = index();
        back.apply(&mut fresh);
        assert_eq!(fresh.get(&id).unwrap().name, "Hidden Outpost Zeta");
    }
}
