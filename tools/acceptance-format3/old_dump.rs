//! The acceptance dump of a format 2 build: every add-list widget, the looks it offers,
//! its heading and default, each text box's default, and for every press area what it sends from
//! every state and reported position. Built as an example in a worktree of that commit.

use std::collections::BTreeSet;

use sc_core::catalog;
use sc_service::widgets::{self, format2};
use serde_json::{Value, json};

fn kind_of(r: &format2::Resolved) -> String {
    use format2::Resolved as R;
    match r {
        R::Action(_) => "plain".into(),
        R::Position { .. } => "guard".into(),
        R::Toggle { .. } => "flip".into(),
        R::Next { .. } => "next".into(),
        R::Sequence(id) => format!("sequence:{id}"),
        R::Nothing(_) => "nothing".into(),
        R::Typed(_) => "typed".into(),
    }
}

fn state_of(r: &format2::Resolved) -> Option<String> {
    use format2::Resolved as R;
    match r {
        R::Position { state, .. } | R::Toggle { state } | R::Next { state } => Some(state.clone()),
        _ => None,
    }
}

fn positions(state: &str) -> Vec<String> {
    catalog::current()
        .find_mode(state)
        .map(|m| m.positions.iter().map(|p| p.name.clone()).collect())
        .unwrap_or_default()
}

fn main() {
    let loaded = widgets::load(&widgets::built_in_files(), None);
    let model = widgets::model(&loaded, &|_| true);
    let page = sc_service::json::to_js_value(&model)["format2"].clone();
    let mut all: Vec<Value> = page["widgets"].as_array().cloned().unwrap_or_default();
    let generated = format2::generate(&loaded.v2, &[]);
    for g in page["generated"].as_array().into_iter().flatten() {
        let id = g[0].as_str().unwrap();
        let w = loaded.generated.iter().chain(&generated).find(|w| w.id == id);
        if let Some(m) = w.and_then(|w| format2::widget_model(&loaded.v2, w, &|_| true)) {
            all.push(m);
        }
    }
    let gen_all: Vec<format2::Widget> = loaded.generated.iter().cloned().chain(generated).collect();
    let mut out = Vec::new();
    for w in &all {
        let id = w["id"].as_str().unwrap();
        let mut looks = Vec::new();
        for l in w["looks"].as_array().into_iter().flatten() {
            let name = l["name"].as_str().unwrap();
            let look_json = match l.get("inline") {
                Some(i) => i.clone(),
                None => page["looks"][l["look"].as_str().unwrap_or("")].clone(),
            };
            let mut boxes = serde_json::Map::new();
            for b in look_json["textBoxes"].as_array().into_iter().flatten() {
                let bid = b["id"].as_str().unwrap_or("");
                let over = &l["textBoxes"][bid];
                let pick = |k: &str| over.get(k).or_else(|| b.get(k)).cloned();
                let default = if over.get("text").is_some() || over.get("value").is_some() {
                    over.get("text").map(|t| json!({"text": t})).or_else(|| over.get("value").map(|v| json!({"value": v})))
                } else {
                    b.get("text").map(|t| json!({"text": t})).or_else(|| b.get("value").map(|v| json!({"value": v})))
                };
                boxes.insert(bid.to_owned(), json!({"default": default, "title": pick("title"), "editable": pick("edit")}));
            }
            let mut sends = Vec::new();
            for (area, info) in l["presses"].as_object().into_iter().flatten() {
                let pressed = format2::resolve_pressed(&loaded.v2, &gen_all, id, name, area);
                let Ok(p) = pressed else {
                    sends.push(json!({"area": area, "error": pressed.err()}));
                    continue;
                };
                let (shown_states, fills): (Vec<Option<String>>, Vec<format2::Resolved>) = match &p.resolved {
                    format2::Resolved::Typed(t) => (
                        std::iter::once(None).chain(t.plan.kind.states.iter().map(|s| Some(s.name.clone()))).collect(),
                        t.plan.fills.values().cloned().collect(),
                    ),
                    other => (vec![None], vec![other.clone()]),
                };
                let states: BTreeSet<String> = fills.iter().filter_map(state_of).collect();
                let mut reports: Vec<Option<(String, String)>> = vec![None];
                for s in &states {
                    reports.extend(positions(s).into_iter().map(|pos| Some((s.clone(), pos))));
                }
                for shown in &shown_states {
                    for rep in &reports {
                        let position = |s: &str| rep.as_ref().filter(|(st, _)| st == s).map(|(_, p)| p.clone());
                        let shown_fn = |_: &format2::Typed| shown.clone();
                        let sent = format2::sent_now(&p.resolved, &position, &shown_fn);
                        let fill = match &p.resolved {
                            format2::Resolved::Typed(t) => t
                                .plan
                                .kind
                                .step(shown.as_deref(), t.side.as_deref())
                                .and_then(|st| t.plan.fills.get(&st.fire))
                                .map(kind_of)
                                .unwrap_or_else(|| "nothing".into()),
                            other => kind_of(other),
                        };
                        let side = match &p.resolved {
                            format2::Resolved::Typed(t) => t.side.clone(),
                            _ => None,
                        };
                        sends.push(json!({
                            "area": area, "side": side, "from": shown, "reported": rep.as_ref().map(|(s, p)| format!("{s}.{p}")),
                            "sent": sent, "hold": sent.as_deref().is_some_and(|a| catalog::current().default_hold(a)),
                            "kind": fill, "inSeat": info["inSeat"], "pageHold": info["hold"],
                        }));
                    }
                }
            }
            looks.push(json!({"name": name, "title": l["title"], "size": l["size"], "look": l.get("look"),
                "press": l.get("press").map(|p| &p["type"]["id"]), "boxes": boxes, "sends": sends}));
        }
        out.push(json!({"id": id, "name": w["name"], "group": w["group"], "type": w["type"], "default": w["default"],
            "generated": w["generated"], "looks": looks}));
    }
    let migrations = page["migrations"].clone();
    println!("{}", serde_json::to_string_pretty(&json!({"widgets": out, "migrations": migrations})).unwrap());
}
