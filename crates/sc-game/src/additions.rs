//! Fields a player adds to the embedded schema (`catalog/schema-additions.json`), so a field a
//! game build sends before this app knows it decodes. Each is checked against the schema as
//! built: a used number or name, a reserved one, or anything that names the player is refused.
//! Installing a new list builds the schema again and swaps it in, so Reload applies a change with
//! the app open: a stream already open decodes its next message with the new schema.

use std::sync::{Mutex, PoisonError, RwLock};

use prost::Message;
use prost_reflect::DescriptorPool;
use prost_reflect::prost_types::{
    DescriptorProto, FieldDescriptorProto, FileDescriptorSet, field_descriptor_proto::Label,
    field_descriptor_proto::Type,
};
use serde::Deserialize;

pub const MAX_ADDITIONS: usize = 64;
pub const MAX_ADDITIONS_BYTES: usize = 32 * 1024;
const PACKAGE: &str = "sc.game.telemetry.v1";
/// Protobuf's own limit, and its reserved block.
const MAX_FIELD_NUMBER: i32 = 536_870_911;
const RESERVED: std::ops::RangeInclusive<i32> = 19_000..=19_999;
/// ActorState field 9 is where the game keeps the player's handle.
const BLOCKED_NUMBERS: &[(&str, i32)] = &[("ActorState", 9)];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldAddition {
    /// The message's short name, e.g. "VehicleFlightSettings".
    pub message: String,
    pub name: String,
    pub number: i32,
    /// A scalar type as the proto names it: bool, int32, uint64, float, string, ...
    #[serde(rename = "type")]
    pub kind: String,
}

/// An addition left out: where in the file, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdditionError {
    pub key: String,
    pub reason: String,
}

fn scalar(kind: &str) -> Option<Type> {
    Some(match kind {
        "bool" => Type::Bool,
        "int32" => Type::Int32,
        "int64" => Type::Int64,
        "uint32" => Type::Uint32,
        "uint64" => Type::Uint64,
        "sint32" => Type::Sint32,
        "sint64" => Type::Sint64,
        "float" => Type::Float,
        "double" => Type::Double,
        "string" => Type::String,
        _ => return None,
    })
}

/// An actor or player message: the ones about the person playing.
fn personal(message: &str) -> bool {
    message.starts_with("Actor") || message.to_ascii_lowercase().contains("player")
}

/// Names the player, so never decoded: a field called player_name anywhere, and any field
/// whose name has "name" in it on an actor or player message.
fn names_the_player(message: &str, name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "player_name" || (personal(message) && lower.contains("name"))
}

fn base_set() -> FileDescriptorSet {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/telemetry_descriptor.bin"));
    FileDescriptorSet::decode(bytes.as_slice()).expect("the embedded schema decodes")
}

fn find_message<'a>(set: &'a mut FileDescriptorSet, name: &str) -> Option<&'a mut DescriptorProto> {
    set.file
        .iter_mut()
        .filter(|f| f.package() == PACKAGE)
        .flat_map(|f| f.message_type.iter_mut())
        .find(|m| m.name() == name)
}

fn plain_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The additions a file lists that may be applied, and each one left out with its reason.
pub fn parse_additions(text: &str) -> (Vec<FieldAddition>, Vec<AdditionError>) {
    let fail = |key: &str, reason: String| AdditionError {
        key: key.to_owned(),
        reason,
    };
    if text.len() > MAX_ADDITIONS_BYTES {
        let reason = format!("is larger than {} KiB", MAX_ADDITIONS_BYTES / 1024);
        return (Vec::new(), vec![fail("", reason)]);
    }
    let list: Vec<serde_json::Value> = match serde_json::from_str(text) {
        Ok(list) => list,
        Err(e) => {
            return (
                Vec::new(),
                vec![fail("", format!("must be a JSON list: {e}"))],
            );
        }
    };
    if list.len() > MAX_ADDITIONS {
        let reason = format!("has more than {MAX_ADDITIONS} fields");
        return (Vec::new(), vec![fail("", reason)]);
    }
    let mut set = base_set();
    let mut kept = Vec::new();
    let mut errors = Vec::new();
    for (i, raw) in list.into_iter().enumerate() {
        let key = format!("[{i}]");
        match serde_json::from_value::<FieldAddition>(raw)
            .map_err(|e| e.to_string())
            .and_then(|a| check(&mut set, &a).map(|()| a))
        {
            Ok(a) => kept.push(a),
            Err(reason) => errors.push(fail(&key, reason)),
        }
    }
    (kept, errors)
}

/// Checks one addition against the schema with the ones before it added, then adds it.
fn check(set: &mut FileDescriptorSet, a: &FieldAddition) -> Result<(), String> {
    let kind = scalar(&a.kind).ok_or_else(|| {
        format!("type {} is not one a file may add (bool, int32, int64, uint32, uint64, sint32, sint64, float, double, string)", a.kind)
    })?;
    if !plain_name(&a.name) {
        return Err("name must be lower-case letters, digits and _".into());
    }
    if names_the_player(&a.message, &a.name)
        || BLOCKED_NUMBERS.contains(&(a.message.as_str(), a.number))
    {
        return Err(format!(
            "{}.{} would name the player; it is never decoded",
            a.message, a.name
        ));
    }
    // The field's name is the author's choice, so it is no guard: text about the person playing
    // could be a handle, an org or a message, whatever the field is called.
    if kind == Type::String && personal(&a.message) {
        return Err(format!(
            "{}.{}: text on an actor or player message could name the player; it is never decoded",
            a.message, a.name
        ));
    }
    if !(1..=MAX_FIELD_NUMBER).contains(&a.number) || RESERVED.contains(&a.number) {
        return Err(format!(
            "{} is not a field number a schema may use",
            a.number
        ));
    }
    let message = find_message(set, &a.message)
        .ok_or_else(|| format!("the schema has no message {}", a.message))?;
    if let Some(used) = message.field.iter().find(|f| f.number() == a.number) {
        return Err(format!(
            "{} {} is already {}",
            a.message,
            a.number,
            used.name()
        ));
    }
    if message.field.iter().any(|f| f.name() == a.name) {
        return Err(format!("{} already has a field {}", a.message, a.name));
    }
    let reserved_number = message
        .reserved_range
        .iter()
        .any(|r| (r.start()..r.end()).contains(&a.number));
    if reserved_number || message.reserved_name.contains(&a.name) {
        return Err(format!("{} reserves {}", a.message, a.name));
    }
    message.field.push(FieldDescriptorProto {
        name: Some(a.name.clone()),
        number: Some(a.number),
        label: Some(Label::Optional as i32),
        r#type: Some(kind as i32),
        json_name: Some(a.name.clone()),
        proto3_optional: Some(true),
        ..Default::default()
    });
    Ok(())
}

static INSTALLED: RwLock<Vec<FieldAddition>> = RwLock::new(Vec::new());
/// Every addition installed since start: a frame decoded under any of them may still carry its
/// field, so the scrub leaves out all of them.
static SEEN: Mutex<Vec<FieldAddition>> = Mutex::new(Vec::new());

/// Decode with these additions from now on. The schema is built again only when they differ from
/// those in use; true when it was.
pub fn install_additions(additions: Vec<FieldAddition>) -> bool {
    let mut installed = INSTALLED.write().unwrap_or_else(PoisonError::into_inner);
    if *installed == additions {
        return false;
    }
    {
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        for a in &additions {
            if !seen.contains(a) {
                seen.push(a.clone());
            }
        }
    }
    let pool = DescriptorPool::decode(descriptor_bytes(&additions).as_slice())
        .expect("the embedded schema with checked additions decodes");
    crate::schema::replace_pool(pool);
    *installed = additions;
    true
}

/// The additions the schema decodes with now; none until [`install_additions`].
pub fn installed_additions() -> Vec<FieldAddition> {
    INSTALLED
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Every addition installed since start, the ones no longer in use too.
pub fn seen_additions() -> Vec<FieldAddition> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The embedded schema with `additions`, as descriptor bytes.
pub(crate) fn descriptor_bytes(additions: &[FieldAddition]) -> Vec<u8> {
    let mut set = base_set();
    for a in additions {
        if let Err(reason) = check(&mut set, a) {
            tracing::warn!("[schema] {}.{} left out: {reason}", a.message, a.name);
        }
    }
    set.encode_to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reasons(text: &str) -> Vec<String> {
        parse_additions(text)
            .1
            .into_iter()
            .map(|e| format!("{} {}", e.key, e.reason))
            .collect()
    }

    #[test]
    fn a_new_scalar_field_is_added_and_decodes() {
        let (kept, errors) = parse_additions(
            r#"[{ "message": "VehicleFlightSettings", "name": "auto_land", "number": 900, "type": "bool" }]"#,
        );
        assert!(errors.is_empty(), "{errors:?}");
        let mut set = base_set();
        check(&mut set, &kept[0]).unwrap();
        let pool = DescriptorPool::from_file_descriptor_set(set).unwrap();
        let m = pool
            .get_message_by_name("sc.game.telemetry.v1.VehicleFlightSettings")
            .unwrap();
        assert_eq!(m.get_field_by_name("auto_land").unwrap().number(), 900);
    }

    /// The one test here that installs: the schema is the process's own.
    #[test]
    fn installing_again_swaps_the_schema_and_the_scrub_keeps_every_field_seen() {
        let (kept, _) = parse_additions(
            r#"[{ "message": "VehicleFlightSettings", "name": "auto_land", "number": 900, "type": "bool" }]"#,
        );
        let mut bytes = Vec::new();
        prost::encoding::encode_key(900, prost::encoding::WireType::Varint, &mut bytes);
        prost::encoding::encode_varint(1, &mut bytes);
        let decoded = || {
            let m = crate::schema::message("VehicleFlightSettings");
            crate::schema::to_json(
                &prost_reflect::DynamicMessage::decode(m, bytes.as_slice()).unwrap(),
            )
        };
        assert_eq!(decoded(), serde_json::json!({}));
        assert!(install_additions(kept.clone()));
        assert!(
            !install_additions(kept.clone()),
            "the same list builds nothing"
        );
        assert_eq!(decoded(), serde_json::json!({ "auto_land": true }));
        assert!(install_additions(Vec::new()));
        assert_eq!(decoded(), serde_json::json!({}));
        assert!(installed_additions().is_empty());
        assert_eq!(seen_additions(), kept);
    }

    #[test]
    fn a_used_number_or_name_a_reserved_number_or_an_unknown_message_is_refused() {
        let text = r#"[
            { "message": "VehicleState", "name": "fresh", "number": 1, "type": "bool" },
            { "message": "VehicleState", "name": "class_name", "number": 901, "type": "string" },
            { "message": "VehicleState", "name": "fresh", "number": 19500, "type": "bool" },
            { "message": "VehicleState", "name": "fresh", "number": 0, "type": "bool" },
            { "message": "NoSuchMessage", "name": "fresh", "number": 902, "type": "bool" },
            { "message": "VehicleState", "name": "sub", "number": 903, "type": "VehicleState" },
            { "message": "VehicleState", "name": "Bad-Name", "number": 904, "type": "bool" },
            { "message": "VehicleState", "name": "twice", "number": 905, "type": "bool" },
            { "message": "VehicleState", "name": "twice", "number": 906, "type": "bool" },
            { "message": "VehicleState", "name": "again", "number": 905, "type": "bool" },
            { "message": "VehicleState", "name": "x", "number": 907, "type": "bool", "extra": 1 }
        ]"#;
        let (kept, errors) = parse_additions(text);
        assert_eq!(kept.len(), 1, "only the first twice is kept: {kept:?}");
        assert_eq!(kept[0].name, "twice");
        let keys: Vec<&str> = errors.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "[0]", "[1]", "[2]", "[3]", "[4]", "[5]", "[6]", "[8]", "[9]", "[10]"
            ]
        );
        let all = reasons(text).join("\n");
        assert!(all.contains("VehicleState 1 is already name"), "{all}");
        assert!(all.contains("already has a field class_name"), "{all}");
        assert!(all.contains("no message NoSuchMessage"), "{all}");
        assert!(
            all.contains("type VehicleState is not one a file may add"),
            "{all}"
        );
        assert!(all.contains("unknown field `extra`"), "{all}");
    }

    #[test]
    fn no_text_is_added_on_an_actor_or_player_message() {
        let (kept, errors) = parse_additions(
            r#"[
            { "message": "ActorState", "name": "status_text", "number": 960, "type": "string" },
            { "message": "ActorVitals", "name": "note", "number": 961, "type": "string" },
            { "message": "ActorState", "name": "mood", "number": 962, "type": "int32" },
            { "message": "VehicleState", "name": "paint", "number": 963, "type": "string" }
        ]"#,
        );
        let refused: Vec<String> = errors
            .iter()
            .map(|e| format!("{} {}", e.key, e.reason))
            .collect();
        assert_eq!(
            refused,
            [
                "[0] ActorState.status_text: text on an actor or player message could name the player; it is never decoded",
                "[1] ActorVitals.note: text on an actor or player message could name the player; it is never decoded",
            ]
        );
        let names: Vec<&str> = kept.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["mood", "paint"]);
    }

    #[test]
    fn nothing_that_names_the_player_is_ever_added() {
        let text = r#"[
            { "message": "ActorState", "name": "player_name", "number": 9, "type": "string" },
            { "message": "ActorState", "name": "handle", "number": 9, "type": "string" },
            { "message": "VehicleState", "name": "player_name", "number": 950, "type": "string" },
            { "message": "ActorState", "name": "nickname", "number": 951, "type": "string" },
            { "message": "ActorVitals", "name": "org_name", "number": 952, "type": "string" },
            { "message": "PlayerCard", "name": "display_name", "number": 1, "type": "string" }
        ]"#;
        let (kept, errors) = parse_additions(text);
        assert!(kept.is_empty(), "{kept:?}");
        assert_eq!(errors.len(), 6);
        assert!(
            errors
                .iter()
                .all(|e| e.reason.contains("would name the player")),
            "{errors:?}"
        );
    }

    #[test]
    fn a_huge_or_long_file_is_refused_whole() {
        let huge = format!("[{}]", " ".repeat(MAX_ADDITIONS_BYTES));
        assert_eq!(reasons(&huge), [" is larger than 32 KiB"]);
        let entry = r#"{ "message": "VehicleState", "name": "f", "number": 1000, "type": "bool" }"#;
        let long = format!("[{}]", vec![entry; MAX_ADDITIONS + 1].join(","));
        assert_eq!(reasons(&long), [" has more than 64 fields"]);
        assert_eq!(reasons("{}").len(), 1);
    }
}
