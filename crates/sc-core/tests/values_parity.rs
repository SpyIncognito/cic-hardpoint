//! Parity with the TypeScript core: tables and display output for hand-written frames.
//! The expected file is frozen; its generator (gen-values-parity.mjs, run on the TS core) lives in
//! the Stream Deck plugin repo, which still has the TS core. Values added after the TS core (the
//! 5.0 telemetry) come after the frozen ones and are tested in the Rust core only.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock};

use sc_core::catalog::Catalog;
use sc_core::engine::ToggleDef;
use sc_core::state::{StateModel, StateModelOptions, ValueDef};
use serde_json::{Map, Value, json};

static BUILT_IN: LazyLock<Catalog> = LazyLock::new(Catalog::built_in);
static VALUES: LazyLock<&[ValueDef]> = LazyLock::new(|| BUILT_IN.values());
static TOGGLES: LazyLock<&[ToggleDef]> = LazyLock::new(|| BUILT_IN.toggles());

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/values-parity.json")).expect("fixture is JSON")
}

/// Integers and floats compare as numbers, as they do in JS (`1` and `1.0` are the same value).
fn normalize(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().expect("finite number")),
        Value::Array(items) => Value::Array(items.iter().map(normalize).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(k, v)| (k.clone(), normalize(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// A [`ValueDef`] in the TS object's shape: optional fields only when set.
fn value_def_json(d: &ValueDef) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), json!(d.id));
    o.insert("label".into(), json!(d.label));
    o.insert("short".into(), json!(d.short));
    o.insert("kind".into(), json!(d.kind));
    o.insert("path".into(), json!(d.path));
    let mut opt = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            o.insert(key.into(), value);
        }
    };
    opt("gauge", d.gauge.then_some(json!(true)));
    opt("fallback", d.fallback.clone());
    opt(
        "enumText",
        d.enum_text
            .as_ref()
            .map(|t| t.iter().map(|(k, v)| (k.clone(), json!(v))).collect()),
    );
    opt("vehicle", d.in_seat.then_some(json!(true)));
    opt("unit", d.unit.as_ref().map(|u| json!(u)));
    opt(
        "fractionAsPercent",
        d.fraction_as_percent.then_some(json!(true)),
    );
    opt("sentinelText", d.sentinel_text.as_ref().map(|t| json!(t)));
    opt("words", d.words.as_ref().map(|(yes, no)| json!([yes, no])));
    opt("integer", d.integer.then_some(json!(true)));
    opt("derive", d.derive.map(|x| json!(x)));
    Value::Object(o)
}

fn toggle_def_json(t: &ToggleDef) -> Value {
    let mut o = json!({ "id": t.id, "label": t.label, "short": t.short, "toggle": t.toggle, "path": t.path, "hasMovingTo": t.has_moving() });
    let fields = o.as_object_mut().unwrap();
    for (key, value) in [
        ("on", t.on.as_ref().map(|a| json!(a))),
        ("off", t.off.as_ref().map(|a| json!(a))),
        ("fallback", t.fallback.clone()),
    ] {
        if let Some(value) = value {
            fields.insert(key.into(), value);
        }
    }
    o
}

/// The one change since the TS table: weapons power is one entry in actions.json, a value and a
/// switch, and its short word is the switch's.
const WEAPONS_SHORT: &str = "WPN";

fn with_weapons_short(mut v: Value) -> Value {
    if v["id"] == "power.weapons" {
        v["short"] = json!(WEAPONS_SHORT);
    }
    v
}

#[test]
fn values_table_matches_ts() {
    let expected = fixture()["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| normalize(&with_weapons_short(v.clone())))
        .collect::<Vec<_>>();
    let actual = VALUES
        .iter()
        .map(|d| normalize(&value_def_json(d)))
        .collect::<Vec<_>>();
    assert!(actual.len() >= expected.len());
    for (a, e) in actual.iter().zip(&expected) {
        assert_eq!(a, e);
    }
}

#[test]
fn toggles_table_matches_ts() {
    let mut expected = fixture()["toggles"]
        .as_array()
        .unwrap()
        .iter()
        .map(normalize)
        .collect::<Vec<_>>();
    // The one change since the TS table: door locks unlock by the game's own unlock action.
    let doors = expected
        .iter_mut()
        .find(|t| t["id"] == "door_locks")
        .unwrap();
    doors["off"] = json!("v_unlock_all_doors");
    // Toggles added after the TS core (the 5.0 settings switches) come after the frozen ones.
    assert!(TOGGLES.len() >= expected.len());
    let actual = TOGGLES[..expected.len()]
        .iter()
        .map(|t| normalize(&toggle_def_json(t)))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
}

#[test]
fn views_match_ts_for_every_id_in_every_scenario() {
    let fixture = fixture();
    let stale_ms = fixture["staleMs"].as_i64().unwrap();
    let scenarios = fixture["scenarios"].as_array().unwrap();
    assert!(scenarios.len() >= 10);

    for scenario in scenarios {
        let name = scenario["name"].as_str().unwrap();
        let now = Arc::new(AtomicI64::new(0));
        let clock = Arc::clone(&now);
        let mut state = StateModel::new(StateModelOptions {
            stale_ms,
            now: Arc::new(move || clock.load(Ordering::SeqCst)),
        });
        for step in scenario["steps"].as_array().unwrap() {
            now.store(step["at"].as_i64().unwrap(), Ordering::SeqCst);
            state.ingest(&step["frame"]);
        }
        now.store(scenario["readAt"].as_i64().unwrap(), Ordering::SeqCst);

        let values = scenario["values"].as_object().unwrap();
        let frozen = &VALUES[..values.len()];
        assert!(frozen.iter().all(|d| values.contains_key(&d.id)), "{name}");
        for def in frozen {
            let actual =
                normalize(&serde_json::to_value(BUILT_IN.read_value(&state, &def.id)).unwrap());
            let expected = with_weapons_short(values[&def.id].clone());
            assert_eq!(actual, normalize(&expected), "{name}: {}", def.id);
        }

        let toggles = scenario["toggles"].as_object().unwrap();
        let frozen = &TOGGLES[..toggles.len()];
        assert!(frozen.iter().all(|t| toggles.contains_key(&t.id)), "{name}");
        for t in frozen {
            let actual = serde_json::to_value(BUILT_IN.view_toggle(&state, &t.id)).unwrap();
            assert_eq!(actual, toggles[t.id.as_str()], "{name}: toggle {}", t.id);
        }
    }
}
