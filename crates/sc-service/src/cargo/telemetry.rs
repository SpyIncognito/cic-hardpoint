//! What the Cargo and Map tabs read from telemetry: the ship's class, where the player is, the
//! quantum destination. The tracked contract reaches the ledger through the contract inputs. Read only: nothing here sends a game action.

use serde::Serialize;
use serde_json::Value;

use sc_cargo::TelemetryPlace;
use sc_core::state::StateModel;

/// The live readings the tabs use.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    /// `vehicle.state.class_name` while the player is in a ship.
    pub class_name: Option<String>,
    /// `actor.state.location.hierarchy`, outermost first.
    pub hierarchy: Vec<TelemetryPlace>,
    /// `vehicle.state.quantum_travel.destination`.
    pub heading: Option<TelemetryPlace>,
}

fn place(v: &Value) -> Option<TelemetryPlace> {
    let id = v
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let name = v.get("display_name").and_then(Value::as_str).unwrap_or(id);
    Some(TelemetryPlace {
        id: id.to_owned(),
        display_name: name.to_owned(),
    })
}

pub fn read(state: &StateModel) -> Live {
    let class_name = state
        .in_vehicle()
        .then(|| state.read("vehicle.state.class_name", None).value)
        .flatten()
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let hierarchy = state
        .read("actor.state.location.hierarchy", None)
        .value
        .and_then(Value::as_array)
        .map(|levels| levels.iter().filter_map(place).collect())
        .unwrap_or_default();
    let heading = state
        .read("vehicle.state.quantum_travel.destination", None)
        .value
        .and_then(place);
    Live {
        class_name,
        hierarchy,
        heading,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_ship_place_and_heading() {
        let mut s = StateModel::default();
        s.ingest(&json!({
            "vehicle": { "state": { "class_name": "DRAK_Golem_OX", "quantum_travel": { "destination": { "id": "RR_JP_NyxCastra", "display_name": "Stanton Gateway" } } } },
            "actor": { "state": { "location": { "hierarchy": [{ "id": "NyxSolarSystem", "display_name": "Nyx System" }, { "id": "Nyx_Levski", "display_name": "Levski" }] } } },
        }));
        let live = read(&s);
        assert_eq!(live.class_name.as_deref(), Some("DRAK_Golem_OX"));
        assert_eq!(live.hierarchy.len(), 2);
        assert_eq!(live.heading.unwrap().display_name, "Stanton Gateway");
    }

    /// Plan 1d: Cargo and contracts are native. A player's catalog entry that moves a value they
    /// read changes nothing here.
    #[test]
    fn a_catalog_entry_never_changes_what_cargo_reads() {
        let values = json!({ "format": 1, "values": [{
            "id": "ship.class_name", "label": "Class", "short": "CLASS", "kind": "text",
            "path": "vehicle.state.other_class", "vehicle": true, "fallback": ""
        }] })
        .to_string();
        let c = sc_core::engine::player::from_texts(Some(&values), None, None);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        sc_core::engine::player::install_on_this_thread(c);
        let mut s = StateModel::default();
        s.ingest(&json!({ "vehicle": { "state": {
            "class_name": "DRAK_Golem_OX", "other_class": "ANVL_Hornet"
        } } }));
        assert_eq!(read(&s).class_name.as_deref(), Some("DRAK_Golem_OX"));
        sc_core::engine::player::install_on_this_thread(Default::default());
    }

    /// No catalog or widget JSON reaches the Cargo and contract readers: their code names none of
    /// the ways in.
    #[test]
    fn the_cargo_and_contract_readers_take_no_catalog_or_widget_json() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let folders = [
            root.join("src/cargo"),
            root.join("src/contracts"),
            root.join("../sc-cargo/src"),
            root.join("../sc-cargo/src/places"),
        ];
        let ways_in = [
            "player::",
            "overrides",
            "widgets::",
            "format2",
            "read_value",
            "value_def",
            "list_by_id",
            "VALUES",
            "shipped::",
            "telemetry::check",
        ];
        let mut read = 0;
        for folder in folders {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_none_or(|e| e != "rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let code = text.split("#[cfg(test)]").next().unwrap_or_default();
                read += 1;
                for way in ways_in {
                    assert!(!code.contains(way), "{} names {way}", path.display());
                }
            }
        }
        assert!(read > 10, "read {read} files");
        let cargo_toml = std::fs::read_to_string(root.join("../sc-cargo/Cargo.toml")).unwrap();
        assert!(
            !cargo_toml.contains("sc-core"),
            "sc-cargo stays apart from the catalog"
        );
    }
}
