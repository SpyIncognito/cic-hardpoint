//! Catalog and widget JSON reads only the game's telemetry frame (plan 1d): every path is a plain
//! dotted path into it, and no entry names another source. There is no list of roots, so a path
//! into a section the game adds later loads with no build and shows no data until it is sent.

use serde_json::Value;

/// Keys that would name a source other than the telemetry frame.
pub const OTHER_SOURCES: [&str; 3] = ["source", "file", "log"];

/// Refuses an entry with a key that names another source.
pub fn check_entry(entry: &Value) -> Result<(), String> {
    match OTHER_SOURCES.iter().find(|k| entry.get(**k).is_some()) {
        Some(key) => Err(format!(
            "{key} is not a key here: catalog paths are read only from the game's telemetry"
        )),
        None => Ok(()),
    }
}

/// Dotted segments of letters, digits and `_`: never a file path, a URL or a drive, since `/`,
/// `\`, `:` and spaces are never part of one.
pub fn is_path(path: &str) -> bool {
    path.split('.')
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
}

pub fn check_path(path: &str) -> Result<(), String> {
    if is_path(path) {
        Ok(())
    } else {
        Err(format!(
            "{path} is not a telemetry path: letters, digits and _, joined by dots"
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_path_is_dotted_telemetry_and_never_a_file_a_url_or_a_drive() {
        for good in ["vehicle.state.health", "ship2.new_thing", "a"] {
            assert!(is_path(good), "{good}");
        }
        for bad in [
            "",
            "C:\\Games\\Game.log",
            "c:.game",
            "../logs/game.log",
            "logs/game.log",
            "https://example.com/x",
            "vehicle..state",
            ".vehicle",
            "vehicle.state.health ",
        ] {
            assert!(check_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn capital_letters_pass_and_capitalised_files_urls_and_drives_do_not() {
        for good in ["Vehicle.State", "actor.HeartRate", "ship.QT_Fuel"] {
            assert!(is_path(good), "{good}");
        }
        for bad in [
            "C:\\Game.log",
            "C:/Games/Game.log",
            "D:.vehicle",
            "\\\\Server\\Share",
            "file://C:/Game.log",
            "HTTPS://Example.com/X",
            "Logs/Game.log",
            "Vehicle.State/..",
            "Vehicle .State",
        ] {
            assert!(check_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_entry_that_names_another_source_is_refused() {
        for key in OTHER_SOURCES {
            let mut entry = json!({ "id": "x", "path": "vehicle.x" });
            entry[key] = json!("Game.log");
            assert!(check_entry(&entry).unwrap_err().starts_with(key));
        }
        assert!(check_entry(&json!({ "id": "x", "path": "vehicle.x" })).is_ok());
    }
}
