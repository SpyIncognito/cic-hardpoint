// Widget format 3 (pages/widget-engine.js resolveWidget and compileType): the samples and the
// player samples draw, and the rules of spec sections 2 to 5 hold on the page.
const test = require("node:test");
const assert = require("node:assert/strict");
const E = require("../../pages/widget-engine.js");
const { sampleLayers } = require("./format3-layers.js");

const LAY = { W: 96, H: 96, cell: 48, label: "" };
const LIVE = { "app.link": { on: true, text: "ON" } };
const clone = (x) => JSON.parse(JSON.stringify(x));

function build(layers, widget, type, boxes) {
  const r = E.resolveWidget(layers, widget, type);
  assert.equal(r.errors, undefined, `${widget} as ${type}: ${JSON.stringify(r.errors)}`);
  const c = E.compileType(r.model, boxes || {});
  assert.equal(c.errors, undefined, `${widget} as ${type}: ${JSON.stringify(c.errors)}`);
  return { model: r.model, report: r.report, widget: c.widget };
}
const frameOf = (w, vals, lay) => E.frame(E.instance(w), { vals: { values: LIVE, ...vals }, layout: { ...LAY, ...lay }, t: 1 });
/** Every text drawn, groups and repeats opened. */
const texts = (out) => [...JSON.stringify(out.layers).matchAll(/"text":"((?:[^"\\]|\\.)*)"/g)].map((m) => JSON.parse(`"${m[1]}"`));

test("every sample widget draws as every type it offers, the player's too", () => {
  const { layers } = sampleLayers();
  let n = 0;
  for (const id of Object.keys(layers.widgets)) {
    const offered = E.offeredTypes(layers, id);
    assert.ok(offered.length, `${id} offers a type`);
    for (const o of offered) {
      const { widget } = build(layers, id, o.id);
      const out = frameOf(widget, {}, { W: widget.size.w * 48, H: widget.size.h * 48 });
      assert.equal(out.failed, undefined, `${id} as ${o.id}: ${out.failed}`);
      n++;
    }
  }
  assert.ok(n >= 10, `${n} widget and type pairs`);
});

test("a player file adds beside the shipped files, never replaces; an action override is marked repaired", () => {
  const { shipped, player } = sampleLayers();
  const p = clone(player);
  p.types.types["push-button"] = { name: "Mine", fits: ["switch"], size: [2, 2], drawing: [] };
  p.widgets["power.thrusters"] = { name: "Mine", types: { "*": {} } };
  const { layers, report } = E.mergeLayers(shipped, p);
  assert.equal(layers.types.types["push-button"].name, "Push button");
  assert.equal(layers.widgets["power.thrusters"].name, "Thrusters");
  assert.ok(report.some((r) => r.id === "push-button" && r.refused));
  assert.ok(report.some((r) => r.id === "power.thrusters" && r.refused));
  const gimbal = report.find((r) => r.id === "v_weapon_gimbals_state_toggle");
  assert.ok(gimbal && gimbal.repaired.includes("short"));
  assert.equal(layers.actions.actions.v_weapon_gimbals_state_toggle.repaired, true);
  assert.ok(layers.types.types["x-shield-station"], "a new player type adds");
});

test("presses name states: the latching push sends on while off and off while on", () => {
  const { layers } = sampleLayers();
  const { widget } = build(layers, "power.thrusters", "push-button-latching");
  const inst = E.instance(widget);
  let out = E.frame(inst, { vals: { values: LIVE, modes: { "power.thrusters": { position: "off" } } }, layout: LAY, t: 1 });
  assert.equal(out.press[0].state, "on");
  assert.deepEqual(E.pressArea(inst, out.press[0].id, 1).resolved, { action: "v_power_set_thrusters_on" });
  out = E.frame(inst, { vals: { values: LIVE, modes: { "power.thrusters": { position: "on" } } }, layout: LAY, t: 5 });
  assert.equal(out.press[0].state, "off");
  assert.deepEqual(E.pressArea(inst, out.press[0].id, 5).send, { control: "main", state: "off" });
});

test("hold is the state's: a latching type with a hold on its off action only holds one way", () => {
  const { shipped, player } = sampleLayers();
  const p = clone(player);
  p.actions.actions.v_power_set_thrusters_off = { hold: true };
  const { layers } = E.mergeLayers(shipped, p);
  const { widget } = build(layers, "power.thrusters", "push-button-latching");
  const inst = E.instance(widget);
  let out = E.frame(inst, { vals: { values: LIVE, modes: { "power.thrusters": { position: "off" } } }, layout: LAY, t: 1 });
  assert.equal(out.press[0].hold, false, "turning it on is a plain press");
  out = E.frame(inst, { vals: { values: LIVE, modes: { "power.thrusters": { position: "on" } } }, layout: LAY, t: 2 });
  assert.equal(out.press[0].hold, true, "turning it off holds");
  assert.equal(E.pressArea(inst, out.press[0].id, 2).hold, true);
});

test("a hold key on a widget is named in the load report and has no effect", () => {
  const { shipped, player } = sampleLayers();
  const s = clone(shipped);
  s.widgets["power.thrusters"].types["push-button-latching"].hold = true;
  const { layers } = E.mergeLayers(s, player);
  const { report, widget } = build(layers, "power.thrusters", "push-button-latching");
  assert.ok(report.some((r) => /hold key on a widget has no effect/.test(r.note || "")));
  const out = frameOf(widget, { modes: { "power.thrusters": { position: "off" } } });
  assert.equal(out.press[0].hold, false);
});

test("the rocker: each side sends its own state's assignment, and swapping sides swaps the send and the words", () => {
  const { shipped, player } = sampleLayers();
  const { layers } = E.mergeLayers(shipped, player);
  const one = build(layers, "master_mode", "rocker-2");
  assert.deepEqual(one.model.controls.main.states.left.send, { set: "nav" });
  assert.equal(one.model.controls.main.states.left.label, "NAV");
  const s = clone(shipped);
  s.widgets.master_mode.types["rocker-2"].states = { left: { action: { set: "scm" } }, right: { action: { set: "nav" } } };
  const swapped = build(E.mergeLayers(s, player).layers, "master_mode", "rocker-2");
  assert.equal(swapped.model.controls.main.states.left.label, "SCM");
  assert.deepEqual(swapped.model.controls.main.states.left.send, { set: "scm" });
  const out = frameOf(swapped.widget, { modes: { master_mode: { position: "scm" } } }, { W: 96, H: 96 });
  const left = out.press.find((p) => p.state === "left");
  assert.ok(left, "a press area for the left state");
  const inst = E.instance(swapped.widget);
  E.frame(inst, { vals: { values: LIVE, modes: { master_mode: { position: "nav" } } }, layout: LAY, t: 1 });
  assert.deepEqual(E.pressArea(inst, left.id, 1).resolved, { set: "scm" });
});

test("the state's live fields follow the game: state.<n>.on, .waiting and the main control's lit", () => {
  const { layers } = sampleLayers();
  const { widget } = build(layers, "master_mode", "rocker-2");
  const inst = E.instance(widget);
  const probe = (modes) => {
    const out = E.frame(inst, { vals: { values: LIVE, modes }, layout: LAY, t: 1 });
    assert.equal(out.failed, undefined);
    return out;
  };
  probe({ master_mode: { position: "nav" } });
  const scopeOf = (modes) => {
    // The frame's names, read through a let the test adds.
    const r = E.resolveWidget(layers, "master_mode", "rocker-2");
    r.model.drawing = { ...r.model.drawing, let: { ...r.model.drawing.let, zz: "(state.left.on ? 'L' : '') + (state.right.on ? 'R' : '') + (control.main.lit ? '*' : '')" }, layers: [...r.model.drawing.layers, { type: "text", x: 1, y: 1, text: "zz" }] };
    const w = E.compileType(r.model, {}).widget;
    return texts(E.frame(E.instance(w), { vals: { values: LIVE, modes }, layout: LAY, t: 1 })).find((t) => /^[LR]?\*?$/.test(t) || t === "L*" || t === "R*");
  };
  assert.equal(scopeOf({ master_mode: { position: "nav" } }), "L*");
  assert.equal(scopeOf({ master_mode: { position: "scm" } }), "R*");
});

test("text boxes: the widget's text, then the type's default, then show; the player's own text wins", () => {
  const { layers } = sampleLayers();
  const thr = build(layers, "power.thrusters", "push-button-latching");
  assert.ok(texts(frameOf(thr.widget, { modes: { "power.thrusters": { position: "off" } } })).includes("THR"));
  const mine = build(layers, "power.thrusters", "push-button-latching", { 1: { text: "ENG" } });
  assert.ok(texts(frameOf(mine.widget, { modes: { "power.thrusters": { position: "off" } } })).includes("ENG"));
  // A title with show "label" shows the widget's name.
  const ss = build(layers, "x.shield_station", "x-shield-station");
  assert.ok(texts(frameOf(ss.widget, {}, { W: 288, H: 336 })).includes("SHIELDS"), "box 5 is placed by the drawing, which reads text.5");
  assert.ok(texts(frameOf(ss.widget, {}, { W: 288, H: 336 })).some((t) => /Shield station/i.test(t)));
});

test("a control's text box shows the label of the action it is given, the player's repair included", () => {
  const { layers } = sampleLayers();
  const { model, widget } = build(layers, "x.shield_station", "x-shield-station");
  assert.equal(model.controls.gimbals.label, "GIMBAL");
  assert.ok(texts(frameOf(widget, {}, { W: 288, H: 336 })).includes("GIMBAL"));
});

test("the pane offers text only for a box the drawing places, and size and move where the type allows", () => {
  const { layers } = sampleLayers();
  const rocker = E.resolveWidget(layers, "master_mode", "rocker-2").model;
  const c = E.boxControls3(rocker);
  const title = c.find((x) => x.id === "1");
  assert.deepEqual([title.text, title.size, title.move, title.textOnly], [true, [8, 16], 12, false]);
  const side = c.find((x) => x.id === "2");
  assert.deepEqual([side.text, side.size, side.move, side.textOnly], [true, null, 0, true]);
  assert.equal(title.placeholder, "NAV / SCM");
  // No pane choice is hold or inSeat: the controls are text, size and move only.
  for (const x of c) assert.deepEqual(Object.keys(x).filter((k) => /^(hold|inSeat|seat)$/i.test(k)), []);
});

test("placement_center takes numbers on the type, scaled with the tile, or formulas in the tile's pixels; left align is the left edge", () => {
  const { layers } = sampleLayers();
  const { widget } = build(layers, "actor.heart_rate", "readout-number");
  const at = (W, H) => {
    const out = frameOf(widget, { values: { ...LIVE, "actor.heart_rate": { text: "72", tone: "ok" } } }, { W, H, pad: 9 });
    const boxes = out.layers.filter((o) => o.box);
    return Object.fromEntries(boxes.map((o) => [o.box, { x: o.a.x, anchor: o.a.anchor, text: o.text }]));
  };
  const small = at(144, 96), big = at(288, 192);
  assert.equal(small["2"].anchor, "start");
  assert.equal(small["2"].x, 6 * (144 / 144));
  assert.equal(big["2"].x, 6 * (288 / 144));
  assert.equal(small["1"].x, 9, "a formula is the tile's own pixels: pad");
  assert.equal(big["1"].x, 9);
  assert.equal(small["1"].text.toUpperCase(), "HEART RATE");
});

test("fonts: a box's own font from the shared list, else the theme's role font, and an unknown name falls back", () => {
  const { layers } = sampleLayers();
  const { widget } = build(layers, "x.shield_station", "x-shield-station");
  const out = frameOf(widget, { values: { ...LIVE, "ship.shields": { text: "80", fraction: 0.8 } } }, { W: 288, H: 336 });
  const two = out.layers.find((o) => o.box === "2");
  assert.equal(two && two.font, "x-stencil");
  const r = E.resolveWidget(layers, "x.shield_station", "x-shield-station").model;
  r.def = clone(r.def);
  r.def.textBoxes[1].font = "no-such-font";
  const c = E.compileType(r, {});
  assert.equal(c.errors, undefined);
  assert.ok(c.widget.f3.report.some((x) => /no-such-font/.test(x.note)));
  const fell = frameOf(c.widget, { values: { ...LIVE, "ship.shields": { text: "80", fraction: 0.8 } } }, { W: 288, H: 336 }).layers.find((o) => o.box === "2");
  assert.equal(fell.font, "value");
});

test("inSeat greys per control: out of the seat a seated action cannot be pressed, the reading beside it still shows", () => {
  const { shipped, player } = sampleLayers();
  const p = clone(player);
  p.actions.actions.v_weapon_gimbals_state_toggle.inSeat = false;
  const { layers } = E.mergeLayers(shipped, p);
  const { widget } = build(layers, "x.shield_station", "x-shield-station");
  const on = (seated) => Object.fromEntries(frameOf(widget, {}, { W: 288, H: 336, seated }).press.map((x) => [x.id, x.on]));
  assert.deepEqual(on(true), { gimbals: true, stagger: true, power: true });
  const off = on(false);
  assert.equal(off.gimbals, true, "an always-available action stays live");
  assert.equal(off.power, false);
  assert.deepEqual(on(undefined), { gimbals: true, stagger: true, power: true }, "no seat reported counts as available");
});

test("an action not in actions.json loads and sends as written, with a note", () => {
  const { shipped, player } = sampleLayers();
  const s = clone(shipped);
  s.widgets["power.thrusters"].types["push-button"].states.pressed.action = "v_made_up_action";
  const { layers } = E.mergeLayers(s, player);
  const { report, widget } = build(layers, "power.thrusters", "push-button");
  assert.ok(report.some((r) => /v_made_up_action is not in actions.json/.test(r.note || "")));
  const inst = E.instance(widget);
  const out = E.frame(inst, { vals: { values: LIVE }, layout: LAY, t: 1 });
  assert.deepEqual(E.pressArea(inst, out.press[0].id, 1).resolved, { action: "v_made_up_action" });
});

test("sequences: a hold action cannot be a step, more steps than the type has are refused, a pause takes a slot", () => {
  const { shipped, player } = sampleLayers();
  const ok = build(E.mergeLayers(shipped, player).layers, "seq.thrusters_then_scm", "push-button-3-sequence");
  assert.deepEqual(ok.model.controls.main.states.pressed.steps.map((x) => x.action || (x.pause ? "pause" : "")), ["v_power_set_thrusters_on", "pause", "v_master_mode_set_scm"]);
  assert.equal(ok.model.controls.main.states.pressed.hold, false);
  const p = clone(player);
  p.actions.actions.v_power_set_thrusters_on = { hold: true };
  const held = E.resolveWidget(E.mergeLayers(shipped, p).layers, "seq.thrusters_then_scm", "push-button-3-sequence");
  assert.match(held.errors[0].key, /seq.thrusters_then_scm: push-button-3-sequence, control main, state pressed, step 1/);
  assert.match(held.errors[0].reason, /holds/);
  const s = clone(shipped);
  s.widgets["seq.thrusters_then_scm"].types["push-button-3-sequence"].states.pressed.steps.push({ pause: 1 });
  const over = E.resolveWidget(E.mergeLayers(s, player).layers, "seq.thrusters_then_scm", "push-button-3-sequence");
  assert.match(over.errors[0].reason, /4 steps; the type has 3/);
});

test("a sequence type is never offered on a single action, and `*` skips a switch type that does not say which state is on", () => {
  const { layers } = sampleLayers();
  const ids = E.offeredTypes(layers, "power.thrusters").map((o) => o.id);
  assert.ok(!ids.includes("push-button-3-sequence"));
  assert.ok(!ids.includes("rocker-2"), "the sample rocker has no is marks");
  const marked = clone(layers);
  marked.types.types["rocker-2"].states.left.is = "on";
  marked.types.types["rocker-2"].states.right.is = "off";
  assert.ok(E.offeredTypes(marked, "power.thrusters").some((o) => o.id === "rocker-2"));
  const r = E.resolveWidget(marked, "power.thrusters", "rocker-2");
  assert.deepEqual([r.model.controls.main.states.left.send, r.model.controls.main.states.right.send], [{ action: "v_power_set_thrusters_on" }, { action: "v_power_set_thrusters_off" }]);
});

test("faults are named by widget, type, control and state; a state named next is refused", () => {
  const { layers } = sampleLayers();
  const bad = clone(layers);
  bad.types.types["x-shield-station"].controls.gimbals.states.next = { action: null };
  assert.match(E.resolveWidget(bad, "x.shield_station", "x-shield-station").errors[0].reason, /kept as a press target/);
  const none = clone(layers);
  delete none.widgets["x.shield_station"].types["x-shield-station"].controls.gimbals;
  const r = E.resolveWidget(none, "x.shield_station", "x-shield-station");
  assert.equal(r.errors[0].key, "x.shield_station: x-shield-station, control gimbals, state fire");
  assert.equal(r.errors[0].reason, "no action and no default");
  const given = clone(layers);
  given.widgets["power.thrusters"].types["push-button"].states.released = { action: "v_power_toggle_thrusters" };
  assert.match(E.resolveWidget(given, "power.thrusters", "push-button").errors[0].reason, /takes no action in its type/);
});

test("defaults: a state named as a position takes its action; a single action state takes the toggle or next", () => {
  const { layers } = sampleLayers();
  const plain = clone(layers);
  plain.widgets["power.thrusters"].types = { "push-button": {}, "push-button-latching": {} };
  const push = E.resolveWidget(plain, "power.thrusters", "push-button").model;
  assert.deepEqual(push.controls.main.states.pressed.send, { action: "v_power_toggle_thrusters" });
  const latch = E.resolveWidget(plain, "power.thrusters", "push-button-latching").model;
  assert.deepEqual(latch.controls.main.states.on.send, { action: "v_power_set_thrusters_on" });
  const mode = clone(layers);
  mode.widgets.master_mode.types = { "push-button": {} };
  assert.deepEqual(E.resolveWidget(mode, "master_mode", "push-button").model.controls.main.states.pressed.send, { next: true });
});

test("the MFD's ten keys each light from their own switch and press their own control", () => {
  const { layers } = sampleLayers();
  const { widget } = build(layers, "x.mfd_settings", "x-mfd");
  const out = frameOf(widget, { modes: { proximity: { position: "on" }, decoupled: { position: "off" } } }, { W: 480, H: 384 });
  assert.equal(out.failed, undefined);
  assert.equal(out.press.length, 10);
  assert.deepEqual(new Set(out.press.map((p) => p.control)).size, 10);
  const l1 = out.press.find((p) => p.control === "l1");
  assert.equal(l1.state, "off", "proximity is on, so its key turns it off");
});

test("a drawing may ask after a state its type lacks, and keeps its own format 2 options for the type to set", () => {
  const { layers } = sampleLayers();
  const l = clone(layers);
  const rocker = l.types.drawings.rocker;
  rocker.let.three = "known(state.centre.label)";
  rocker.options = { word: { kind: "text", default: "SIDE", label: "Word" } };
  rocker.layers.push({ type: "text", x: 1, y: 1, text: "three ? 'THREE' : word" });
  l.types.types["rocker-2"].drawing.options.word = "MINE";
  const { widget } = build(l, "master_mode", "rocker-2");
  const got = texts(frameOf(widget, { modes: { master_mode: { position: "nav" } } }));
  assert.ok(got.includes("MINE"), "two sides: no centre, and the type's own word");
  assert.ok(!got.includes("THREE"));
});

test("`*` offers only the types whose every action state gets a default on the widget", () => {
  const { layers } = sampleLayers();
  const l = clone(layers);
  l.data = l.actions.data;
  l.widgets["x.atc"] = { name: "ATC", category: "Comms", data: "v_atc_request", types: { "*": {} } };
  l.actions.actions.v_atc_request = { label: "Request ATC", inSeat: true };
  l.types.types["two-action"] = { name: "Two", fits: ["action"], size: [2, 2], drawing: [], states: { a: { action: true }, b: { action: true } } };
  const ids = E.offeredTypes(l, "x.atc").map((o) => o.id);
  assert.ok(ids.includes("push-button"));
  assert.ok(!ids.includes("two-action"));
});

test("the service's resolved widget draws as the page's own resolution does", () => {
  const { layers } = sampleLayers();
  // The service's shape (crates/sc-service/src/widgets/format3/resolve.rs), made from the page's resolution.
  const asSent = (send) => (send === null ? { kind: "nothing" } : send.action ? { kind: "action", action: send.action } : send.set ? { kind: "set", data: "x", position: send.set } : send.next ? { kind: "next", data: "x" } : { kind: "sequence", sequence: send.sequence });
  for (const [wid, tid] of [["power.thrusters", "push-button-latching"], ["master_mode", "rocker-2"], ["x.shield_station", "x-shield-station"]]) {
    const mine = E.resolveWidget(layers, wid, tid).model;
    const choice = { id: tid, type: tid, name: tid, controls: Object.entries(mine.controls).map(([name, c]) => ({ name, slot: c.slot || undefined, data: c.data || undefined, latch: c.latch, inSeat: c.inSeat,
      states: c.order.map((n) => ({ name: n, is: c.states[n].is || undefined, send: asSent(c.states[n].send), hold: c.states[n].hold, label: c.states[n].label, can: c.states[n].can })) })), text: mine.text };
    const svc = { types: layers.types.types, drawings: layers.types.drawings, fonts: layers.themes.fonts };
    const theirs = E.modelFromService(svc, { id: wid, name: layers.widgets[wid].name }, choice, mine.slot);
    const a = E.compileType(mine, {}), b = E.compileType(theirs, {});
    assert.equal(b.errors, undefined, JSON.stringify(b.errors));
    const vals = { values: LIVE, modes: { "power.thrusters": { position: "on" }, master_mode: { position: "scm" } } };
    const fa = E.frame(E.instance(a.widget), { vals, layout: { W: 288, H: 336, cell: 48 }, t: 1 });
    const fb = E.frame(E.instance(b.widget), { vals, layout: { W: 288, H: 336, cell: 48 }, t: 1 });
    assert.deepEqual(fb.press, fa.press, wid);
    assert.deepEqual(texts(fb), texts(fa), wid);
  }
});

test("the shipped format 3 files draw: every widget as every choice it offers", () => {
  const { widgetsIn, read } = require("./format3-layers.js");
  const path = require("node:path");
  const dir = path.join(__dirname, "../../pages/format3");
  const shipped = { themes: read(path.join(dir, "themes.json")), actions: read(path.join(dir, "actions.json")), types: read(path.join(dir, "types.json")), widgets: widgetsIn(path.join(dir, "widgets")) };
  const { layers } = E.mergeLayers(shipped, null);
  let n = 0;
  const bad = [];
  for (const id of Object.keys(layers.widgets)) {
    for (const o of E.offeredTypes(layers, id)) {
      const r = E.resolveWidget(layers, id, o.id);
      const c = r.errors ? r : E.compileType(r.model, {});
      if (c.errors) { bad.push(`${id} as ${o.id}: ${c.errors[0].key}: ${c.errors[0].reason}`); continue; }
      const w = c.widget;
      const out = E.frame(E.instance(w), { vals: { values: LIVE }, layout: { W: w.size.w * 48, H: w.size.h * 48, cell: 48 }, t: 1 });
      if (out.failed) bad.push(`${id} as ${o.id}: ${out.failed}`);
      n++;
    }
  }
  assert.deepEqual(bad, []);
  assert.ok(n >= 700, `${n} widget and choice pairs`);
});

test("the page draws with the service's own slot, so a panel's slot values reach the drawing", () => {
  const DASH = require("node:fs").readFileSync(require("node:path").join(__dirname, "../../pages/dash.html"), "utf8");
  // The widget's slot is the service's (widgets3.get, slot.rs), with no format 2 slot beside it.
  assert.match(DASH, /const slotOf3 = \(w\) => \(w\.slot && typeof w\.slot === 'object' \? w\.slot/);
  assert.doesNotMatch(DASH, /slots2ByOf|format2\.widgets|compileLook\(/);
  // A choice that reads one panel slot draws that slot; else the widget's whole (panel) slot.
  assert.match(DASH, /HP_WIDGETS\.modelFromService\(W3\.f3, e\.f3, c\.f3, c\.slot \|\| e\.slot\)/);
});

test("the gimbals-locked readout shows on foot; its switch neither presses nor shows its status there", () => {
  const { widgetsIn, read } = require("./format3-layers.js");
  const path = require("node:path");
  const dir = path.join(__dirname, "../../pages/format3");
  const shipped = { themes: read(path.join(dir, "themes.json")), actions: read(path.join(dir, "actions.json")), types: read(path.join(dir, "types.json")), widgets: widgetsIn(path.join(dir, "widgets")) };
  const { layers } = E.mergeLayers(shipped, null);
  const vals = { values: { ...LIVE, "weapons.gimbals_locked": { text: "ON", on: true, freshness: "fresh" } }, modes: { "weapons.gimbals_locked": { position: "on" } } };
  const draw = (type, seated, given = vals) => {
    const { model, widget } = build(layers, "weapons.gimbals_locked", type);
    assert.equal(model.slot.inSeat, false, "the reading is not the seat's");
    return E.frame(E.instance(widget), { vals: given, layout: { W: 144, H: 144, cell: 48, seated }, t: 1 });
  };
  const unreported = draw("push", true, { values: LIVE });
  for (const seated of [false, true]) {
    assert.ok(texts(draw("readout", seated)).includes("ON"), `the reading, seated ${seated}`);
    const push = draw("push", seated);
    assert.deepEqual(push.press.map((p) => [p.id, p.on]), [["push", seated]], `the press, seated ${seated}`);
    // Out of the seat the switch shows no status: it draws as with its data not reported.
    assert.equal(JSON.stringify(push.layers) === JSON.stringify(unreported.layers), !seated, `the switch's status, seated ${seated}`);
  }
});
