use prost_reflect::{Kind, MessageDescriptor};
use serde_json::Value as Json;

use crate::additions::{FieldAddition, seen_additions};
use crate::schema;
use crate::types::Frame;

/// A copy of the frame without what identifies the player: the aUEC balance becomes 0, and
/// ship, seat, weapon and preset names become generic. Fields absent in the frame stay absent.
/// Every field a player's schema additions brought since start is left out too: nobody has
/// checked what the game puts there.
pub fn scrub_frame(frame: &Frame) -> Frame {
    let mut scrubbed = frame.clone();
    let additions = seen_additions();
    if !additions.is_empty() {
        drop_added(
            &mut scrubbed,
            &schema::message("TelemetryStreamResponse"),
            &additions,
        );
    }

    if let Some(actor_state) = section(&mut scrubbed, &["actor", "state"]) {
        replace(actor_state, "uec_balance", "0");
        replace(actor_state, "seat_name", "Seat");
        // The schema does not decode the handle; a frame from elsewhere may still carry it.
        if let Some(state) = actor_state.as_object_mut() {
            state.remove("player_name");
        }
    }

    if let Some(vehicle_state) = section(&mut scrubbed, &["vehicle", "state"]) {
        replace(vehicle_state, "name", "Ship");
        replace(vehicle_state, "class_name", "SHIP_CLASS");
        replace(vehicle_state, "manufacturer", "Manufacturer");
    }

    if let Some(weapons_frame) = section(&mut scrubbed, &["weapons"]) {
        replace(weapons_frame, "preset_name", "Preset");
        if let Some(Json::Array(weapons)) = weapons_frame.get_mut("weapons") {
            for (index, weapon) in weapons.iter_mut().enumerate() {
                if weapon.is_object() {
                    replace(weapon, "name", &format!("Weapon {}", index + 1));
                }
            }
        }
    }

    scrubbed
}

/// The object at `path`, if every step is an object.
fn section<'a>(value: &'a mut Json, path: &[&str]) -> Option<&'a mut Json> {
    let mut current = value.is_object().then_some(value)?;
    for key in path {
        current = current.get_mut(*key).filter(|child| child.is_object())?;
    }
    Some(current)
}

fn replace(object: &mut Json, key: &str, with: &str) {
    if let Some(value) = object.get_mut(key) {
        *value = with.into();
    }
}

/// Removes, at every depth, the fields `additions` added to the message `value` is decoded as.
pub(crate) fn drop_added(
    value: &mut Json,
    message: &MessageDescriptor,
    additions: &[FieldAddition],
) {
    let Some(fields) = value.as_object_mut() else {
        return;
    };
    fields.retain(|key, _| {
        !additions
            .iter()
            .any(|a| a.message == message.name() && a.name == *key)
    });
    for (key, child) in fields.iter_mut() {
        let Some(field) = message.get_field_by_name(key) else {
            continue;
        };
        let Kind::Message(inner) = field.kind() else {
            continue;
        };
        if field.is_map() {
            if let Kind::Message(entry) = inner.map_entry_value_field().kind()
                && let Some(map) = child.as_object_mut()
            {
                for v in map.values_mut() {
                    drop_added(v, &entry, additions);
                }
            }
        } else if let Some(items) = child.as_array_mut() {
            for item in items {
                drop_added(item, &inner, additions);
            }
        } else {
            drop_added(child, &inner, additions);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_field_an_addition_brought_never_reaches_a_recording() {
        let additions = [
            FieldAddition {
                message: "VehicleFlightSettings".into(),
                name: "auto_land".into(),
                number: 900,
                kind: "bool".into(),
            },
            FieldAddition {
                message: "ActorState".into(),
                name: "mood".into(),
                number: 960,
                kind: "int32".into(),
            },
        ];
        let mut frame = json!({
            "vehicle": { "state": { "health": 1, "flight": { "settings": { "auto_land": true, "esp": { "active": true } } } } },
            "actor": { "state": { "mood": 3, "seat_name": "Pilot" } },
            // The same name on another message is that message's own field, and stays.
            "game": { "auto_land": 1 },
        });
        drop_added(
            &mut frame,
            &schema::message("TelemetryStreamResponse"),
            &additions,
        );
        assert_eq!(
            frame,
            json!({
                "vehicle": { "state": { "health": 1, "flight": { "settings": { "esp": { "active": true } } } } },
                "actor": { "state": { "seat_name": "Pilot" } },
                "game": { "auto_land": 1 },
            })
        );
    }
}
