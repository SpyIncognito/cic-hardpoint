//! One list entry per ship: editions with the same grids fold into their base ship, and a ship
//! with swappable modules is its base grids plus the grids of the module chosen for each slot.
//!
//! The game reports no module (telemetry has no module or loadout field), so the choice is the
//! player's, remembered per ship by the caller. A module class the game does report (say
//! `RSI_Galaxy_TEMP_Cargo`) names its module; the base class names none.

use crate::grid::{GridFile, GridSpec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A ship that needs more than its class entry: editions folded in, or module slots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Family {
    pub name: String,
    /// Classes with the same grids as the base ship, shown as the base ship.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub editions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<ModuleSlot>,
}

/// A module bay. A ship with one bay shows no bay label.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleSlot {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The first option that is in the game is the default.
    pub options: Vec<ModuleOption>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleOption {
    pub id: String,
    pub label: String,
    /// The class name of the whole ship with this module fitted, where the data has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// The module's own grids, added to the base ship's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grids: Vec<GridSpec>,
    /// Listed but not in the game yet: shown, not chosen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub planned: bool,
    /// A stated capacity for a module with no grid shape yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scu: Option<u32>,
    /// Why the module has no grids although it carries cargo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsettled: Option<String>,
    /// Unload rank per grid id with this module fitted: 1 comes off first.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unload: BTreeMap<String, u32>,
    /// Two mirror grids whose names may be the wrong way round; the player can swap them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap: Option<[String; 2]>,
}

/// Slot id to option id.
pub type Selection = BTreeMap<String, String>;

/// The ship a telemetry `class_name` resolved to.
#[derive(Debug, Clone, PartialEq)]
pub struct FamilyMatch<'a> {
    pub key: &'a str,
    /// False when found only by dropping variant suffixes.
    pub exact: bool,
    /// Modules the class itself names.
    pub implied: Selection,
}

/// A ship as fitted: its grids and what the page says about them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Setup {
    pub grids: Vec<GridSpec>,
    /// Unload rank per grid from the data, when every grid has one.
    pub unload: Option<BTreeMap<String, u32>>,
    /// The mirror grids the player can swap the names of.
    pub swap: Option<[String; 2]>,
    /// Modules that carry cargo but have no grid yet, as "Front: Cargo, 38 SCU, shape not settled".
    pub unsettled: Vec<String>,
}

impl GridFile {
    /// The list entry a class shows as, trying it with variant suffixes removed one at a time.
    pub fn family_of(&self, class_name: &str) -> Option<FamilyMatch<'_>> {
        let mut name = class_name;
        loop {
            if let Some(m) = self.family_exact(name) {
                return Some(FamilyMatch {
                    exact: name == class_name,
                    ..m
                });
            }
            name = &name[..name.rfind('_')?];
        }
    }

    fn family_exact(&self, class: &str) -> Option<FamilyMatch<'_>> {
        fn found(key: &str, implied: Selection) -> FamilyMatch<'_> {
            FamilyMatch {
                key,
                exact: true,
                implied,
            }
        }
        if let Some((key, _)) = self.families.get_key_value(class) {
            return Some(found(key, Selection::new()));
        }
        for (key, f) in &self.families {
            if f.editions.iter().any(|e| e == class) {
                return Some(found(key, Selection::new()));
            }
            for slot in &f.slots {
                if let Some(o) = slot
                    .options
                    .iter()
                    .find(|o| o.class.as_deref() == Some(class))
                {
                    let implied = Selection::from([(slot.id.clone(), o.id.clone())]);
                    return Some(found(key, implied));
                }
            }
        }
        self.ships
            .get_key_value(class)
            .map(|(key, _)| found(key, Selection::new()))
    }

    /// Every list entry: (key, name), one per ship.
    pub fn list(&self) -> Vec<(&str, &str)> {
        let mut out: Vec<(&str, &str)> = self
            .families
            .iter()
            .map(|(k, f)| (k.as_str(), f.name.as_str()))
            .collect();
        for (k, s) in &self.ships {
            if self
                .family_of(k)
                .is_some_and(|m| m.key == k && !self.families.contains_key(k))
            {
                out.push((k.as_str(), s.name.as_str()));
            }
        }
        out.sort_by(|a, b| a.1.cmp(b.1).then(a.0.cmp(b.0)));
        out
    }

    pub fn name_of(&self, key: &str) -> Option<&str> {
        self.families
            .get(key)
            .map(|f| f.name.as_str())
            .or_else(|| self.ships.get(key).map(|s| s.name.as_str()))
    }

    pub fn slots(&self, key: &str) -> &[ModuleSlot] {
        self.families.get(key).map_or(&[], |f| &f.slots)
    }

    /// A full, valid choice for every slot: the remembered one where it still names an option in
    /// the game, else the slot's default.
    pub fn selection(&self, key: &str, remembered: Option<&Selection>) -> Selection {
        self.slots(key)
            .iter()
            .filter_map(|slot| {
                let usable = |id: &str| slot.options.iter().any(|o| o.id == id && !o.planned);
                let pick = remembered
                    .and_then(|r| r.get(&slot.id))
                    .filter(|id| usable(id))
                    .cloned()
                    .or_else(|| {
                        slot.options
                            .iter()
                            .find(|o| !o.planned)
                            .map(|o| o.id.clone())
                    })?;
                Some((slot.id.clone(), pick))
            })
            .collect()
    }

    /// The key a ship's own settings are kept under, per ship and module.
    pub fn setup_key(&self, key: &str, selection: &Selection) -> String {
        let mut out = key.to_owned();
        for slot in self.slots(key) {
            if let Some(o) = selection.get(&slot.id) {
                out.push_str(&format!("|{}={o}", slot.id));
            }
        }
        out
    }

    /// The ship's grids as fitted. `swapped` exchanges the names of the module's mirror grids.
    pub fn setup(&self, key: &str, selection: &Selection, swapped: bool) -> Setup {
        let mut setup = Setup {
            grids: self
                .ships
                .get(key)
                .map(|s| s.grids.clone())
                .unwrap_or_default(),
            ..Setup::default()
        };
        let mut unload = BTreeMap::new();
        let labelled = self.slots(key).len() > 1;
        for slot in self.slots(key) {
            let Some(o) = selection
                .get(&slot.id)
                .and_then(|id| slot.options.iter().find(|o| o.id == *id))
            else {
                continue;
            };
            setup.grids.extend(o.grids.iter().cloned());
            unload.extend(o.unload.clone());
            if o.swap.is_some() {
                setup.swap.clone_from(&o.swap);
            }
            if let Some(why) = &o.unsettled {
                let bay = slot
                    .label
                    .as_deref()
                    .filter(|_| labelled)
                    .map_or_else(String::new, |l| format!("{l}: "));
                let scu = o.scu.map_or_else(String::new, |s| format!(", {s} SCU"));
                setup
                    .unsettled
                    .push(format!("{bay}{}{scu}, {why}", o.label));
            }
        }
        if swapped && let Some([a, b]) = &setup.swap {
            let label = |id: &str| {
                setup
                    .grids
                    .iter()
                    .find(|g| g.id == id)
                    .map(|g| g.label.clone())
            };
            if let (Some(la), Some(lb)) = (label(a), label(b)) {
                for g in &mut setup.grids {
                    if g.id == *a {
                        g.label.clone_from(&lb);
                    } else if g.id == *b {
                        g.label.clone_from(&la);
                    }
                }
            }
        }
        if !setup.grids.is_empty() && setup.grids.iter().all(|g| unload.contains_key(&g.id)) {
            unload.retain(|id, _| setup.grids.iter().any(|g| g.id == *id));
            setup.unload = Some(unload);
        }
        setup
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> GridFile {
        GridFile::from_json(include_str!("../../../data/cargo-grids.json")).unwrap()
    }

    fn sel(pairs: &[(&str, &str)]) -> Selection {
        pairs
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    #[test]
    fn editions_fold_into_one_entry() {
        let d = data();
        let names: Vec<&str> = d.list().into_iter().map(|(_, n)| n).collect();
        let mut unique = names.clone();
        unique.dedup();
        assert_eq!(names, unique, "a ship name shows once");
        let m = d.family_of("DRAK_Cutlass_Black_BIS2950").unwrap();
        assert_eq!((m.key, m.exact), ("DRAK_Cutlass_Black", true));
        assert_eq!(d.family_of("AEGS_Idris_P_TSG").unwrap().key, "AEGS_Idris_P");
        let fam = d.family_of("ANVL_Carrack_BIS2950_Unknown").unwrap();
        assert_eq!((fam.key, fam.exact), ("ANVL_Carrack", false));
    }

    #[test]
    fn the_cutlass_black_edition_keeps_the_chart_limits() {
        let d = data();
        let edition = &d.ships["DRAK_Cutlass_Black_BIS2950"];
        let maxes: Vec<f64> = edition.grids.iter().map(|g| g.max_box_scu.scu()).collect();
        assert_eq!(maxes, vec![16.0, 2.0]);
        let s = d.setup("DRAK_Cutlass_Black", &Selection::new(), false);
        assert_eq!(s.grids, d.ships["DRAK_Cutlass_Black"].grids);
    }

    #[test]
    fn the_galaxy_is_one_entry_with_a_module_dropdown() {
        let d = data();
        let galaxies = d
            .list()
            .into_iter()
            .filter(|(_, n)| *n == "RSI Galaxy")
            .count();
        assert_eq!(galaxies, 1);
        let seat = d.family_of("RSI_Galaxy").unwrap();
        assert_eq!(seat.key, "RSI_Galaxy");
        assert!(seat.implied.is_empty(), "the base class names no module");
        let cargo = d.family_of("RSI_Galaxy_TEMP_Cargo").unwrap();
        assert_eq!(cargo.implied, sel(&[("module", "cargo")]));

        let opts: Vec<(&str, bool)> = d.slots("RSI_Galaxy")[0]
            .options
            .iter()
            .map(|o| (o.id.as_str(), o.planned))
            .collect();
        assert_eq!(
            opts,
            vec![
                ("none", false),
                ("cargo", false),
                ("medical", false),
                ("refinery", true),
                ("base-building", true)
            ]
        );
        assert_eq!(
            d.selection("RSI_Galaxy", Some(&sel(&[("module", "refinery")]))),
            sel(&[("module", "none")]),
            "a planned module is never chosen"
        );

        let s = d.setup("RSI_Galaxy", &sel(&[("module", "cargo")]), false);
        let labels: Vec<&str> = s.grids.iter().map(|g| g.label.as_str()).collect();
        assert_eq!(
            labels,
            vec!["Hangar 1", "Hangar 2", "Main elevator", "Port", "Starboard"]
        );
        assert_eq!(s.grids.iter().map(|g| g.scu).sum::<u32>(), 720);
        let ranks = s.unload.unwrap();
        assert_eq!(
            ranks.values().copied().collect::<Vec<_>>(),
            vec![1, 1, 1, 2, 2]
        );
        assert_eq!(s.swap, Some(["grid-4".to_owned(), "grid-5".to_owned()]));
        let swapped = d.setup("RSI_Galaxy", &sel(&[("module", "cargo")]), true);
        assert_eq!(
            (
                swapped.grids[3].label.as_str(),
                swapped.grids[4].label.as_str()
            ),
            ("Starboard", "Port")
        );

        let base = d.setup("RSI_Galaxy", &sel(&[("module", "none")]), false);
        assert_eq!(base.grids.iter().map(|g| g.scu).sum::<u32>(), 64);
        let medical = d.setup("RSI_Galaxy", &sel(&[("module", "medical")]), false);
        assert_eq!(medical.grids.iter().map(|g| g.scu).sum::<u32>(), 68);
        assert_eq!(medical.unload, None);
    }

    #[test]
    fn the_retaliator_has_a_dropdown_per_bay() {
        let d = data();
        assert_eq!(
            d.family_of("AEGS_Retaliator").unwrap().key,
            "AEGS_Retaliator"
        );
        let bays: Vec<Option<&str>> = d
            .slots("AEGS_Retaliator")
            .iter()
            .map(|s| s.label.as_deref())
            .collect();
        assert_eq!(bays, vec![Some("Front"), Some("Rear")]);
        let empty = d.setup(
            "AEGS_Retaliator",
            &d.selection("AEGS_Retaliator", None),
            false,
        );
        assert!(empty.grids.is_empty());
        let both = sel(&[("front", "cargo"), ("rear", "cargo")]);
        let s = d.setup("AEGS_Retaliator", &both, false);
        assert_eq!(s.grids.len(), 1, "the front bay's shape is not settled");
        let rear = &s.grids[0];
        assert_eq!(
            (rear.cells.w, rear.cells.h, rear.cells.d, rear.scu),
            (3, 2, 6, 36)
        );
        assert_eq!(rear.max_box_scu.scu(), 24.0);
        assert!(rear.unconfirmed.is_some());
        assert_eq!(s.unsettled.len(), 1);
        assert!(
            s.unsettled[0].starts_with("Front: Cargo, 38 SCU"),
            "{:?}",
            s.unsettled
        );
        assert_ne!(
            d.setup_key("AEGS_Retaliator", &both),
            d.setup_key(
                "AEGS_Retaliator",
                &sel(&[("front", "cargo"), ("rear", "unladen")])
            )
        );
    }

    #[test]
    fn the_aurora_mk_ii_cargo_module_adds_six() {
        let d = data();
        let s = d.setup("RSI_Aurora_Mk2", &sel(&[("module", "cargo")]), false);
        assert_eq!(s.grids.iter().map(|g| g.scu).sum::<u32>(), 8);
        let m = s.grids.last().unwrap();
        assert_eq!((m.cells.w, m.cells.h, m.cells.d), (2, 1, 3));
        assert!(m.unconfirmed.is_some());
        let plain = d.setup(
            "RSI_Aurora_Mk2",
            &d.selection("RSI_Aurora_Mk2", None),
            false,
        );
        assert_eq!(plain.grids, d.ships["RSI_Aurora_Mk2"].grids);
    }
}
