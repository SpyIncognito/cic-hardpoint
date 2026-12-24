//! The acceptance dump of the format 3 build: the same shape as old_dump.rs, from the format 3
//! loader. Built as an example of this tree by tools/acceptance-format3/run.sh.

use sc_service::widgets::format3::{self, Assigned, Layers};
use serde_json::{Value, json};

/// The positions of a switch or mode: (name, the action that sets it).
fn positions(layers: &Layers, data: &str) -> Vec<(String, Option<String>)> {
    let Some(e) = layers.data.get(data) else { return Vec::new() };
    match e.str("dataKind") {
        Some("switch") => ["on", "off"]
            .iter()
            .map(|p| (p.to_string(), e.str(p).or_else(|| e.str("toggle")).map(str::to_owned)))
            .collect(),
        Some("mode") => e.json["positions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                (
                    p["name"].as_str().unwrap_or_default().to_owned(),
                    p["set"].as_str().map(str::to_owned),
                )
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn kind(a: &Assigned, lasting: Option<&str>) -> String {
    match a {
        Assigned::Action { .. } => "plain".into(),
        Assigned::Set { .. } => "guard".into(),
        Assigned::Flip { .. } => "flip".into(),
        Assigned::Next { .. } => "next".into(),
        Assigned::Sequence { sequence } => format!("sequence:{sequence}"),
        Assigned::Steps { .. } => format!("sequence:{}", lasting.unwrap_or("")),
        Assigned::Nothing => "nothing".into(),
    }
}

/// What a state's send makes with the game reporting `reported` (a position of its data).
fn sent(layers: &Layers, a: &Assigned, reported: Option<&str>) -> Option<String> {
    match a {
        Assigned::Action { action } => Some(action.clone()),
        Assigned::Set { action, .. } => action.clone(),
        Assigned::Flip { data } => {
            let to = match reported? {
                "on" => "off",
                _ => "on",
            };
            positions(layers, data).into_iter().find(|(p, _)| p == to)?.1
        }
        Assigned::Next { data } => {
            let ps = positions(layers, data);
            let Some(reported) = reported else {
                return layers.data.get(data)?.str("toggle").map(str::to_owned);
            };
            let at = ps.iter().position(|(p, _)| p == reported)?;
            ps.iter().cycle().skip(at + 1).take(ps.len()).find_map(|(_, s)| s.clone())
        }
        _ => None,
    }
}

fn data_of(a: &Assigned) -> Option<&str> {
    match a {
        Assigned::Set { data, .. } | Assigned::Flip { data } | Assigned::Next { data } => Some(data),
        _ => None,
    }
}

/// The drawing's press areas in order: (area id, control, state).
fn pressed(layers: &Layers, t: &Value) -> Vec<(String, String, String)> {
    let drawing = match &t["drawing"] {
        Value::Object(d) => d
            .get("use")
            .and_then(Value::as_str)
            .and_then(|u| layers.drawings.get(u))
            .map_or(&t["drawing"], |o| &o.json),
        d => d,
    };
    let mut out = Vec::new();
    for (i, a) in drawing["press"].as_array().into_iter().flatten().enumerate() {
        let id = a["id"].as_str().map_or_else(|| format!("#{i}"), str::to_owned);
        let control = a["control"].as_str().unwrap_or(format3::MAIN).to_owned();
        let state = a["state"].as_str().unwrap_or(format3::NEXT).to_owned();
        out.push((id, control, state));
    }
    out
}

fn main() {
    let loaded = format3::load(&format3::embedded(), &[]);
    let layers = &loaded.layers;
    let mut out = Vec::new();
    for w in &loaded.widgets {
        let mut looks = Vec::new();
        for c in &w.choices {
            let mut boxes = serde_json::Map::new();
            for b in c.type_json["textBoxes"].as_array().into_iter().flatten() {
                let id = b["id"].to_string();
                let default = c
                    .text
                    .get(&id)
                    .map(|t| json!({ "text": t }))
                    .or_else(|| c.show.get(&id).map(|s| json!({ "value": s })))
                    .or_else(|| b.get("default_text").map(|t| json!({ "text": t })))
                    .or_else(|| b.get("show").map(|s| json!({ "value": s })));
                boxes.insert(id, json!({ "default": default, "title": b["role"] == "title", "editable": b.get("editable") }));
            }
            let mut sends = Vec::new();
            // What each press area of the drawing sends, as the service resolves it.
            for (area, control, state) in pressed(layers, &c.type_json) {
                let Some(ctl) = c.controls.iter().find(|x| x.name == control) else { continue };
                let presses: Vec<(Assigned, bool, &str)> = if state == format3::NEXT {
                    match ctl.next_send() {
                        Some(send) => {
                            let one = ctl.states.iter().find(|s| s.can && s.send == send);
                            vec![(send, one.is_some_and(|s| s.hold), one.map_or("next", |s| s.from))]
                        }
                        // The state after the last press: any of them.
                        None => ctl.states.iter().filter(|s| s.can).map(|s| (s.send.clone(), s.hold, s.from)).collect(),
                    }
                } else {
                    ctl.state(&state).filter(|s| s.can).map(|s| (s.send.clone(), s.hold, s.from)).into_iter().collect()
                };
                for (send, page_hold, from) in presses {
                let mut reports: Vec<Option<String>> = vec![None];
                if let Some(d) = data_of(&send) {
                    reports.extend(positions(layers, d).into_iter().map(|(p, _)| Some(p)));
                }
                for r in &reports {
                    let action = sent(layers, &send, r.as_deref());
                    // A state whose hold follows the reading holds as the action it sends now does.
                    let follows = ctl.states.iter().any(|s| s.hold_follows && s.send == send)
                        || matches!(send, Assigned::Flip { .. } | Assigned::Next { .. });
                    let page_hold = if follows {
                        action.as_deref().is_some_and(|a| layers.holds(a))
                    } else {
                        page_hold
                    };
                    sends.push(json!({
                        "area": area, "control": ctl.name, "state": state,
                        "reported": r.as_ref().map(|p| format!("{}.{p}", data_of(&send).unwrap_or(""))),
                        "sent": action, "hold": action.as_deref().is_some_and(|a| layers.holds(a)),
                        "kind": kind(&send, w.sequence.as_deref()), "inSeat": ctl.in_seat,
                        "pageHold": page_hold, "from": from,
                    }));
                }
                }
            }
            looks.push(json!({ "name": c.id, "title": c.name, "size": c.size, "look": c.type_id, "boxes": boxes, "sends": sends }));
        }
        out.push(json!({ "id": w.id, "name": w.name, "group": w.category, "type": w.data_kind,
            "default": w.default, "generated": w.generated, "looks": looks }));
    }
    let report: Vec<String> = loaded.report.iter().map(format3::Fault::line).collect();
    let migrations: Vec<Value> = sc_service::dashboard::migrate::retire()
        .rows
        .iter()
        .map(|r| json!([r.kind, r.look, r.of, r.widget, r.to, r.title, r.word]))
        .collect();
    println!("{}", serde_json::to_string_pretty(&json!({ "widgets": out, "migrations": migrations, "report": report })).unwrap());
}
