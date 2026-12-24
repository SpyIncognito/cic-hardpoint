//! The format 3 part of GET /api/widgets: the fonts, themes, drawings and types as loaded, every
//! widget file's widget resolved, the generated widgets as a compact list, and the load report.

use serde_json::{Map, Value, json};

use super::{FORMAT, Loaded};

fn owned_map(m: &std::collections::BTreeMap<String, super::Owned>) -> Map<String, Value> {
    m.iter().map(|(k, o)| (k.clone(), o.json.clone())).collect()
}

/// The page's model. A generated widget comes whole only when `whole` says so (a player's own
/// catalog entry, or one the page asked for); the rest stay a compact list, `[id, name,
/// category, dataKind]`, so the list a companion gets stays small.
pub fn model(loaded: &Loaded, whole: &dyn Fn(&str) -> bool) -> Value {
    let l = &loaded.layers;
    let types: Map<String, Value> = l
        .type_order
        .iter()
        .filter_map(|id| Some((id.clone(), l.types.get(id)?.json.clone())))
        .collect();
    let widgets: Vec<Value> = loaded
        .widgets
        .iter()
        .filter(|w| !w.generated || whole(&w.id))
        .map(crate::json::to_js_value)
        .collect();
    let generated: Vec<Value> = loaded
        .widgets
        .iter()
        .filter(|w| w.generated)
        .map(|w| json!([w.id, w.name, w.category, w.data_kind]))
        .collect();
    let marks: Vec<Value> = l
        .actions
        .iter()
        .chain(&l.data)
        .filter(|(_, e)| e.overridden)
        .map(|(id, e)| json!({ "id": id, "file": e.file, "repaired": e.repaired }))
        .collect();
    json!({
        "format": FORMAT,
        "fonts": owned_map(&l.fonts),
        "themes": owned_map(&l.themes),
        "drawings": owned_map(&l.drawings),
        "types": types,
        "widgets": widgets,
        "generated": generated,
        "overrides": marks,
        "report": loaded.report.iter().map(|f| {
            let mut v = crate::json::to_js_value(f);
            v["line"] = Value::from(f.line());
            v
        }).collect::<Vec<_>>(),
    })
}
