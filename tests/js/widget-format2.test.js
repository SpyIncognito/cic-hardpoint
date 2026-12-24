// Widget format 2 (pages/widget-engine.js compileLook): every look in the plan's examples and in the
// shipped files draws against a slot of each type it fits.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const E = require("../../pages/widget-engine.js");

const FIX = path.join(__dirname, "../../crates/sc-service/src/widgets/fixtures");
const WIDGETS = path.join(__dirname, "../../pages/widgets");
const LISTS = require("./shipped-catalog.js").lists;
const positions = [{ name: "a", label: "A", settable: true }, { name: "b", label: "B", settable: true }, { name: "c", label: "C", settable: false }];
const SLOTS = {
  number: { of: "actor.heart_rate", type: "number", label: "Heart rate", short: "HR", unit: "bpm", decimals: 0 },
  flag: { of: "ship.lights", type: "flag", label: "Lights", short: "LGT" },
  text: { of: "ship.name", type: "text", label: "Ship", short: "SHIP" },
  state: { of: "ship.power", type: "state", label: "Power", short: "PWR" },
  switch: { of: "gear", type: "switch", label: "Landing gear", short: "GEAR", positions: positions.slice(0, 2) },
  mode: { of: "master_mode", type: "mode", label: "NAV / SCM", short: "MODE", positions },
  action: { of: "v_atc_request", type: "action", label: "Request ATC", short: "ATC", word: "ATC" },
  list: { of: "list.weapons", type: "list", label: "Weapons", short: "WPN", fields: Object.keys(LISTS.find((l) => l.id === "weapons").fields) },
  sequence: { of: "flight_ready", type: "sequence", label: "Flight ready", short: "FLIGHT READY", word: "FLIGHT READY", steps: 4 },
};
// A panel type's slot, from the shipped types: each of its slots as a single slot of that type.
const TYPES = JSON.parse(fs.readFileSync(path.join(WIDGETS, "types.json"), "utf8")).definitions.types;
for (const [id, t] of Object.entries(TYPES)) {
  if (!id.startsWith("panel:")) continue;
  // A list slot reads the catalog list named like it (faces: shields.faces), else the weapons list.
  const listOf = (n) => LISTS.find((l) => l.id === n || l.id.endsWith(`.${n}`));
  const slotOf = (n, k) => (k.replace("?", "") === "list" && listOf(n) ? { ...SLOTS.list, fields: Object.keys(listOf(n).fields) } : SLOTS[k.replace("?", "")]);
  const slots = Object.fromEntries(Object.entries(t.slots).map(([n, k]) => [n, { ...slotOf(n, k), of: `x.${n}`, optional: k.endsWith("?") }]));
  SLOTS[id] = { of: id, type: id, label: t.name, short: t.name.toUpperCase(), slots };
}
const read = (file) => JSON.parse(fs.readFileSync(file, "utf8"));
const fitsOf = (look) => (Array.isArray(look.fits) ? look.fits : Object.keys(SLOTS)).filter((t) => SLOTS[t]);

function checkLook(where, look, types, options) {
  for (const t of types) {
    const r = E.compileLook(look, SLOTS[t], options || {});
    assert.equal(r.errors, undefined, `${where} as ${t}: ${JSON.stringify(r.errors)}`);
    const inst = E.instance(r.widget);
    assert.ok(inst, `${where} as ${t}`);
  }
}
function checkFile(name, doc) {
  const looks = (doc.definitions && doc.definitions.looks) || {};
  let n = 0;
  for (const [id, look] of Object.entries(looks)) {
    // The plan's definitions sketch names its rocker's options in prose; its runnable form is plan-rocker.json.
    if (name === "plan-definitions.json" && id === "rocker") continue;
    checkLook(`${name} ${id}`, look, fitsOf(look));
    n++;
  }
  for (const w of doc.widget ? [doc.widget] : doc.widgets || []) for (const [as, child] of Object.entries(w.looks || {})) {
    if (as === "*" || child.use) continue;
    // A child's type and fill are the service's (decision F, plan 1e); the page draws the look.
    const { type, fill, ...look } = child;
    checkLook(`${name} ${w.id}.${as}`, look, [w.type], child.options);
    n++;
  }
  return n;
}

test("every look in the plan's examples compiles in the engine", () => {
  let n = 0;
  for (const f of fs.readdirSync(FIX).filter((x) => x.startsWith("plan-"))) n += checkFile(f, read(path.join(FIX, f)));
  assert.ok(n >= 7, `only ${n} looks`);
});

test("every shipped format 2 look compiles for each type it fits", () => {
  let n = 0;
  for (const f of fs.readdirSync(WIDGETS).filter((x) => x.endsWith(".json"))) {
    const doc = read(path.join(WIDGETS, f));
    if (doc.format === 2) n += checkFile(f, doc);
  }
  assert.ok(n >= 20, `only ${n} looks`);
});

test("a board's text in a look's word box changes an action's word, a confirm-group action's too", () => {
  const look = { size: [2, 2], textBoxes: [{ id: "word", value: "slot.word", edit: { text: true } }], layers: [{ type: "text", text: "box.word", x: "W / 2", y: "H / 2" }] };
  const word = (slot, w) => {
    const r = E.compileLook(look, slot, {}, { word: { text: w } });
    assert.equal(r.errors, undefined, JSON.stringify(r.errors));
    return E.frame(E.instance(r.widget), { vals: {}, layout: { W: 96, H: 96, cell: 48, pad: 6, label: "" }, t: 1 }).layers.map((o) => o.text).filter(Boolean);
  };
  assert.deepEqual(word(SLOTS.action, "TOWER"), ["TOWER"]);
  assert.deepEqual(word({ ...SLOTS.action, confirm: true, label: "Self destruct" }, "BOOM"), ["BOOM"]);
  assert.deepEqual(word(SLOTS.action, ""), [SLOTS.action.word], "an empty text shows the box's default");
});

const FS = { 72: { label: 12, small: 14, value: 20, big: 32 } };
const drawn = (look, slot, vals) => {
  const r = E.compileLook(look, slot, {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const f = E.frame(E.instance(r.widget), { vals, layout: { W: 136, H: 136, cell: 72, pad: 9, fs: FS[72], mono: false, label: "" }, t: 1 });
  return f.layers.map((o) => o.text).filter((t) => t !== undefined);
};

test("a switch or mode shows its position's catalog label, not the position's name", () => {
  const look = { size: [2, 2], layers: [{ type: "text", text: "known(slot.text) ? slot.text : '--'", x: "W / 2", y: "H / 2" }] };
  const gear = { ...SLOTS.switch, of: "gear", positions: [{ name: "on", label: "DOWN", settable: true }, { name: "off", label: "UP", settable: true }] };
  assert.deepEqual(drawn(look, gear, { modes: { gear: { position: "on" } } }), ["DOWN"]);
  assert.deepEqual(drawn(look, gear, { modes: { gear: { position: "off" } } }), ["UP"]);
  const mode = { ...SLOTS.mode, of: "op", positions: [{ name: "gun", label: "Guns", settable: true }, { name: "msl", label: "Missiles", settable: false }] };
  assert.deepEqual(drawn(look, mode, { modes: { op: { position: "msl" } } }), ["MISSILES"], "a reported, unsettable position has its label too");
  assert.deepEqual(drawn(look, mode, { modes: { op: { position: "odd" } } }), ["ODD"], "a position the catalog does not know shows its name");
});

test("a value's catalog scale is the slot's min and max", () => {
  const look = { size: [2, 2], layers: [{ type: "text", text: "fmt(slot.min, 0) + '-' + fmt(slot.max, 0)", x: 0, y: 0 }] };
  assert.deepEqual(drawn(look, { ...SLOTS.number, of: "ship.heading", scale: [0, 360] }, {}), ["0-360"]);
});

test("a title too wide at the text floor wraps onto two lines, as the page's titles do, never cut", () => {
  const look = { size: [2, 4], layers: [{ type: "text", role: "'title'", x: "pad", y: "pad + fsLabel", size: "fsLabel", text: "titlePre + slot.label", fit: { width: "W - 2 * pad" } }] };
  const r = E.compileLook(look, { ...SLOTS.switch, label: "Landing gear" }, {});
  const f = E.frame(E.instance(r.widget), { vals: {}, layout: { W: 88, H: 184, cell: 48, pad: 6, fs: { label: 11, small: 12, value: 15, big: 22 }, mono: true, label: "", titlePre: "// " }, t: 1 });
  const title = f.layers.find((o) => o.text !== undefined);
  assert.deepEqual([title.text, title.text2], ["Landing", "gear"]);
  const wide = E.frame(E.instance(r.widget), { vals: {}, layout: { W: 400, H: 184, cell: 48, pad: 6, fs: { label: 11, small: 12, value: 15, big: 22 }, mono: true, label: "", titlePre: "// " }, t: 1 });
  assert.equal(wide.layers.find((o) => o.text !== undefined).text2, undefined);
});

test("a push on a switch latches: it shows pressed while the switch is on and unpressed while off", () => {
  const push = read(path.join(WIDGETS, "looks-push.json")).definitions.looks["push-round"];
  const gear = { ...SLOTS.switch, type: "action", parentType: "switch", of: "gear" };
  const frame = (position) => {
    const r = E.compileLook(push, gear, {});
    assert.equal(r.errors, undefined, JSON.stringify(r.errors));
    const vals = { values: { "app.link": { text: "LIVE", tone: "ok", on: true } }, modes: { gear: { position } } };
    return JSON.stringify(E.frame(E.instance(r.widget), { vals, layout: { W: 136, H: 136, cell: 72, pad: 9, fs: FS[72], mono: false, label: "" }, t: 1, reduced: true }).layers);
  };
  assert.notEqual(frame("on"), frame("off"), "on and off draw differently");
  assert.equal(frame("off"), frame(undefined), "off draws as a switch not yet read: unpressed");
  const atc = E.compileLook(push, SLOTS.action, {});
  assert.equal(atc.errors, undefined, "a plain action's push still compiles");
});

// ------------------------------------------------------------ press types (plan 1e)

const LIVE = { "app.link": { text: "LIVE", tone: "ok", on: true } };
const layersOf = (look, slot, vals, opts) => {
  const r = E.compileLook(look, slot, {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const inst = E.instance(r.widget);
  const f = E.frame(inst, { vals, layout: { W: 136, H: 136, cell: 72, pad: 9, fs: FS[72], mono: false, label: "" }, t: (opts && opts.t) || 1, reduced: true });
  return { inst, f, text: JSON.stringify(f.layers) };
};
const shippedLook = (file, id) => read(path.join(WIDGETS, file)).definitions.looks[id];

test("the gear's latch draws as the push did: pressed while the service shows cap-down", () => {
  const push = shippedLook("looks-push.json", "push-round");
  const gear = { ...SLOTS.switch, type: "action", parentType: "switch", of: "gear" };
  const latch = { ...gear, press: "gear|push", sided: false };
  for (const [position, state, image] of [["on", "pressed", "cap-down"], ["off", "unpressed", "cap-up"]]) {
    const modes = { gear: { position } };
    const before = layersOf(push, gear, { values: LIVE, modes }).text;
    const now = layersOf(push, latch, { values: LIVE, modes, presses: { "gear|push": { state, image } } }).text;
    assert.equal(now, before, position);
  }
  const notYet = layersOf(push, latch, { values: LIVE, modes: {}, presses: { "gear|push": { state: "unpressed", image: "cap-up" } } });
  assert.notEqual(notYet.f.state, "nd", "before the game reports the gear, the latch shows its last press");
});

test("the NAV/SCM rocker on rocker-2 draws as the rocker did, from the side the service shows", () => {
  const rocker = shippedLook("looks-rocker.json", "rocker");
  const mode = { ...SLOTS.mode, positions: [{ name: "nav", label: "NAV", settable: true }, { name: "scm", label: "SCM", settable: true }] };
  const sides = { ...mode, positions: [{ name: "left", label: "NAV", settable: true }, { name: "right", label: "SCM", settable: true }], press: "master_mode|rocker", sided: true };
  for (const [position, side] of [["nav", "left"], ["scm", "right"]]) {
    const modes = { master_mode: { position } };
    const before = layersOf(rocker, mode, { values: LIVE, modes }).text;
    const now = layersOf(rocker, sides, { values: LIVE, modes, presses: { "master_mode|rocker": { state: side, image: `rock-${side}` } } }).text;
    assert.equal(now, before, position);
  }
});

test("a single press shows pressed for its step, then the null state again", () => {
  const push = shippedLook("looks-push.json", "push-round");
  const single = { ...SLOTS.action, press: "v_atc_request|push-round", sided: false };
  const vals = { values: LIVE, presses: { "v_atc_request|push-round": { state: null, image: "cap-up" } } };
  const idle = layersOf(push, single, vals);
  assert.ok(idle.inst.widget.binds.some((b) => b.press === "v_atc_request|push-round" && b.as === "image"), "it reads the state the service shows");
  E.pressArea(idle.inst, "push", 1);
  const layout = { W: 136, H: 136, cell: 72, pad: 9, fs: FS[72], mono: false, label: "" };
  const during = E.frame(idle.inst, { vals, layout, t: 1.1, reduced: true });
  assert.equal(during.step, "pressed");
  assert.notEqual(JSON.stringify(during.layers), idle.text, "pressed draws the cap down");
  const after = E.frame(idle.inst, { vals, layout, t: 9, reduced: true });
  assert.ok(!after.step);
  assert.equal(JSON.stringify(after.layers), idle.text, "back to the null state");
});

test("a NAV/guns rocker shows the last press, lights nothing before one, and the editor warns", () => {
  const rocker = shippedLook("looks-rocker.json", "rocker");
  const slot = { ...SLOTS.mode, positions: [{ name: "left", label: "NAV", settable: true }, { name: "right", label: "GUN", settable: true }], press: "nav-guns|rocker-nav-guns", sided: true };
  const pressId = "nav-guns|rocker-nav-guns";
  const at = (state) => layersOf(rocker, slot, { values: LIVE, modes: { master_mode: { position: "nav" } }, presses: { [pressId]: { state, image: state ? `rock-${state}` : "rock-centre" } } });
  const none = at(null);
  assert.notEqual(none.f.state, "nd", "no press yet is a state, not NO DATA");
  const texts = (f) => f.layers.map((o) => o.text).filter(Boolean);
  assert.ok(texts(at("right").f).some((t) => t.includes("GUN")), JSON.stringify(texts(at("right").f)));
  assert.notEqual(at("left").text, at("right").text);
  assert.notEqual(none.text, at("left").text, "NAV reported does not light a rocker on two modes");
  assert.equal(E.pressWarning({ mixed: true, sides: ["left", "right"] }), "left and right set different modes; the rocker shows the last press");
  assert.equal(E.pressWarning({ mixed: true, sides: ["left", "centre", "right"] }), "left, centre and right set different modes; the rocker shows the last press");
  assert.equal(E.pressWarning({ mixed: false, sides: ["left", "right"] }), "");
});

test("a whole-number readout shows no leading zero and no decimals, in either base", () => {
  const looks = read(path.join(WIDGETS, "looks-native.json")).definitions.looks;
  const vals = { values: { "actor.heart_rate": { text: "64 bpm", value: 64, tone: "" } } };
  for (const name of ["readout", "bar"]) {
    for (const titlePre of ["", "// "]) {
      const r = E.compileLook(looks[name], SLOTS.number, {});
      const f = E.frame(E.instance(r.widget), { vals, layout: { W: 136, H: 136, cell: 72, pad: 9, fs: FS[72], mono: titlePre !== "", label: "", titlePre }, t: 1 });
      const texts = f.layers.filter((o) => o.on && o.text !== undefined).map((o) => o.text);
      assert.ok(texts.includes("64 bpm"), `${name}: ${texts}`);
      assert.ok(!texts.includes("0"), `${name} pads a zero: ${texts}`);
    }
  }
});

test("the lamp look lights for a flag that is on and stays dark while it is off", () => {
  const lamp = shippedLook("looks-native.json", "lamp");
  const flag = (on) => ({ ...LIVE, "ship.lights": { text: on ? "ON" : "OFF", tone: "ok", on, lamp: on ? "on" : "off" } });
  const on = layersOf(lamp, SLOTS.flag, { values: flag(true) }).text;
  const off = layersOf(lamp, SLOTS.flag, { values: flag(false) }).text;
  assert.notEqual(on, off);
  assert.match(on, /"m":"on"/);
  assert.match(off, /"m":"off"/);
});

test("a panel look's press may name its slot, with the slot's own send forms", () => {
  const slot = { type: "panel:pair", of: "panel:pair", label: "Pair", slots: { lights: { type: "switch", of: "lights", label: "Lights" }, master: { type: "mode", of: "master_mode", label: "Master", positions } } };
  const look = (send) => ({ fits: ["panel:pair"], size: [4, 2], layers: [{ type: "rect", x: 0, y: 0, w: "W", h: "H" }], press: [{ id: "go", x: 0, y: 0, w: "W", h: "H", send }] });
  for (const [send, want] of [[{ slot: "lights" }, { slot: "lights" }], [{ slot: "lights", action: true }, { slot: "lights" }], [{ slot: "master", set: "a" }, { slot: "master", set: "a" }], [{ slot: "master", next: true }, { slot: "master", next: true }]]) {
    const r = E.compileLook(look(send), slot, {});
    assert.deepEqual(r.errors || [], [], JSON.stringify(send));
    assert.deepEqual({ ...r.widget.press[0].send }, want);
  }
  for (const send of [{ slot: "Bad-name" }, { slot: "master", action: "v_x" }, { slot: "master", set: "a", next: true }]) {
    assert.ok(E.compileLook(look(send), slot, {}).errors.length, JSON.stringify(send));
  }
});

test("a key given whose card it reads shows the name on its own line, its words unchanged", () => {
  const lamp = shippedLook("looks-native.json", "lamp");
  const values = { ...LIVE, "ship.lights": { text: "ON", tone: "ok", on: true, lamp: "on" } };
  const r = E.compileLook(lamp, SLOTS.flag, {});
  const at = (reads) => E.frame(E.instance(r.widget), { vals: { values }, layout: { W: 136, H: 64, cell: 72, pad: 9, fs: FS[72], mono: false, label: "", reads }, t: 1, reduced: true }).layers[0];
  assert.deepEqual([at("Rook").words, at("Rook").sub], [["Lights"], "Rook"]);
  assert.deepEqual([at(undefined).words, at(undefined).sub], [["Lights"], ""]);
});

test("a readout's number and its caution mark stay inside the tile in a wide theme font, measured by the page", () => {
  const looks = read(path.join(WIDGETS, "looks-native.json")).definitions.looks;
  const slot = { ...SLOTS.number, of: "actor.body_temperature", label: "Body temperature" };
  const wide = (t, size) => t.length * size * 0.8;
  for (const name of ["readout", "bar"]) {
    for (const text of ["-38.2 °C", "8.10 g", "212 m/s"]) {
      for (const tone of ["warn", ""]) {
        const r = E.compileLook(looks[name], slot, {});
        const vals = { values: { "actor.body_temperature": { text, value: 1, tone, fraction: 0.5 } } };
        const layout = { W: 96, H: 96, cell: 48, pad: 6, fs: FS[48] || FS[72], mono: false, label: "", titlePre: "" };
        const f = E.frame(E.instance(r.widget), { vals, layout, t: 1, measureTitle: wide });
        const value = f.layers.find((o) => o.on && /(^| )r-value( |$)/.test(o.cls || ""));
        const right = value.a.x + wide(value.text, value.a.size);
        assert.ok(right <= layout.W - layout.pad, `${name} ${text} ${tone}: ends at ${right}`);
        const mark = f.layers.find((o) => o.on && o.cls === "t-warn" && o.text === undefined);
        if (tone) assert.ok(mark.a.x + mark.a.size <= value.a.x, `${name} ${text}: the mark overlaps the number`);
      }
    }
  }
});

test("a push cap's word too wide for one line breaks in two at its middle space, centred, measured in the theme's font", () => {
  const looks = read(path.join(WIDGETS, "looks-push.json")).definitions.looks;
  const wide = (t, size) => t.length * size * 0.75;
  const words = (word, W, cell) => {
    const r = E.compileLook(looks["push-round"], { ...SLOTS.action, label: word, word }, {});
    const f = E.frame(E.instance(r.widget), { vals: { values: {} }, layout: { W, H: W, cell, textStep: cell, pad: 6, fs: FS[72], mono: false, label: "", titlePre: "" }, t: 1, measureTitle: wide });
    const all = [];
    const walk = (ls) => { for (const o of ls) { if (o.on && o.text) all.push(o); if (o.kids) walk(o.kids); } };
    walk(f.layers);
    return all[all.length - 1];
  };
  for (const [W, cell] of [[96, 48], [144, 72]]) {
    const o = words("MASTER MODE", W, cell);
    assert.deepEqual([o.text, o.text2], ["MASTER", "MODE"], `${W}`);
    assert.ok(o.a.y < W / 2, "the pair moves up half a line to stay centred");
    assert.equal(words("LIGHTS", W, cell).text2, undefined, "one line where it fits");
  }
});

test("a fitted text that is not a title is cut to its width as measured in a wide theme font", () => {
  const wide = (t, size) => t.length * size * 0.8;
  for (const [text, width, line] of [["BOUNTY: ROGUE PILOT", 120, false], ["NEUTRALISE THE TARGET AT THE OUTPOST", 150, true], ["// FLIGHT READY", 70, false]]) {
    const c = E.compile({ format: 1, id: "t", name: "t", tip: "t", layers: [{ type: "text", text: `'${text}'`, x: 0, y: 20, size: 12, role: "label", fit: { width }, ...(line ? { line: 1.2 } : {}) }] });
    assert.equal(c.errors, undefined, JSON.stringify(c.errors));
    const f = E.frame(E.instance(c.widget), { vals: { values: {} }, layout: { W: 200, H: 60, cell: 72, pad: 6, fs: FS[72], mono: false, label: "" }, t: 1, measureTitle: wide });
    const o = f.layers[0];
    assert.ok(o.on && o.text.endsWith("…"), `${text}: cut, got ${o.text}`);
    assert.ok(wide(o.text, 12) <= width, `${text}: ${o.text} measures ${wide(o.text, 12)} in ${width}`);
    assert.ok(wide(`${o.text.slice(0, -1)}${text[o.text.length - 1]}…`, 12) > width || o.text.length >= text.length, `${text}: the longest cut that fits`);
    // Without the page, the estimate still cuts it.
    assert.ok(E.frame(E.instance(c.widget), { vals: { values: {} }, layout: { W: 200, H: 60, cell: 72, pad: 6, fs: FS[72], mono: false, label: "" }, t: 1 }).layers[0].text.length > 0);
  }
});

test("fit.lines is 1 or 2, and textw2 measures the wider of the two lines", () => {
  const at = (lines) => {
    const c = E.compile({ format: 1, id: "t", name: "t", tip: "t", layers: [{ type: "text", text: "'A B'", x: 0, y: 10, size: 10, fit: { width: 20, lines } }] });
    return c.errors && c.errors[0].key;
  };
  assert.equal(at(2), undefined);
  assert.match(at(3), /fit\.lines$/);
  const c = E.compile({ format: 1, id: "t", name: "t", tip: "t", let: { w: "textw2('MASTER MODE', 10)" }, layers: [{ type: "text", text: "'x'", x: 0, y: 10, size: "w" }] });
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  const f = E.frame(E.instance(c.widget), { vals: { values: {} }, layout: { W: 96, H: 96, cell: 48, pad: 6, fs: FS[72], mono: true, label: "" }, t: 1 });
  assert.equal(f.layers[0].a.size, 6 * 10 * 0.6, "MASTER is the wider line");
});

// ------------------------------------------------------------ sequences, masks and scales (shared interfaces)

test("a sequence's key shows RUN, the step while it runs, then how it ended, and is never NO DATA", () => {
  const key = shippedLook("looks-native.json", "sequence-key");
  const seq = SLOTS.sequence;
  const shows = (vals) => layersOf(key, seq, { values: LIVE, ...vals }).text;
  assert.match(shows({}), /"RUN"/);
  const r = E.compileLook(key, seq, {});
  const bare = E.frame(E.instance(r.widget), { vals: {}, layout: { W: 136, H: 136, cell: 72, pad: 9, fs: FS[72], mono: false, label: "" }, t: 1 });
  assert.notEqual(bare.state, "nd", "a sequence that has not run is not NO DATA");
  assert.match(shows({ running: { id: "flight_ready", status: "running", step: 2, of: 4 } }), /RUN 2\/4/);
  assert.match(shows({ running: { id: "landing_prep", status: "running", step: 2, of: 4 } }), /"RUN"/, "another sequence running is not this one");
  assert.match(shows({ sequenceResults: { flight_ready: { id: "flight_ready", status: "done", step: 4, of: 4 } } }), /"DONE"/);
  assert.match(shows({ sequenceResults: { flight_ready: { id: "flight_ready", status: "failed", step: 3, of: 4 } } }), /"FAILED"/);
  assert.deepEqual(r.widget.press.map((p) => [p.id, p.send]), [["run", { slot: "action" }]], "its press is the slot's own: the service runs the sequence");
});

test("a sequence on a push lights its cap while it runs", () => {
  const push = shippedLook("looks-push.json", "push-round");
  const r = E.compileLook(push, SLOTS.sequence, {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const at = (vals) => JSON.stringify(E.frame(E.instance(r.widget), { vals: { values: LIVE, ...vals }, layout: { W: 136, H: 136, cell: 72, pad: 9, fs: FS[72], mono: false, label: "" }, t: 1, reduced: true }).layers);
  assert.notEqual(at({ running: { id: "flight_ready", status: "running", step: 1, of: 4 } }), at({}));
});

test("a format 2 look carries masks as a format 1 file's images, and a mask names one of them", () => {
  const look = { fits: ["number"], size: [2, 2], masks: { skin: "body-skin.webp" },
    layers: [{ type: "group", mask: { image: "skin", x: 0, y: 0, w: "W", h: "H" }, layers: [{ type: "rect", x: 0, y: 0, w: "W", h: "H", fill: "'fg'" }] }] };
  const r = E.compileLook(look, SLOTS.number, {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  assert.deepEqual({ ...r.widget.images }, { skin: "body-skin.webp" });
  const bad = E.compileLook({ ...look, masks: { bones: "body-bones.webp" } }, SLOTS.number, {});
  assert.ok(bad.errors && /mask\.image/.test(bad.errors[0].key), JSON.stringify(bad));
  assert.ok(E.compileLook({ ...look, masks: { skin: "skin.svg" } }, SLOTS.number, {}).errors, "a mask is a PNG or WebP file");
});

test("a number's slot.scale is the catalog scale as format 1's scale bind gives it, empty for other types", () => {
  require("./catalog-scales.js");
  const texts = (f) => f.layers.flatMap((o) => o.items || [o]).map((o) => o.text).filter((x) => x !== undefined);
  const layout = { W: 136, H: 136, cell: 72, pad: 9, fs: FS[72], mono: false, label: "" };
  const drawn = (look, slot) => {
    const r = E.compileLook(look, slot, {});
    assert.equal(r.errors, undefined, JSON.stringify(r.errors));
    return texts(E.frame(E.instance(r.widget), { vals: {}, layout, t: 1 }));
  };
  const row = "b.tone + ':' + fmt(b.from, 1) + '-' + fmt(b.to, 1) + '/' + fmt(b.d, 0)";
  const look = { fits: ["number", "text"], size: [2, 2], layers: [{ type: "text", repeat: { each: "slot.scale", as: "b" }, text: row, x: 0, y: 10 }] };
  const f1 = { format: 1, id: "f1", name: "F1", tip: "", size: { w: 2, h: 2 }, binds: { s: { value: "actor.body_temperature", as: "scale" } }, layers: [{ type: "text", repeat: { each: "s", as: "b" }, text: row, x: 0, y: 10 }] };
  const two = drawn(look, { ...SLOTS.number, of: "actor.body_temperature" }, {});
  const c1 = E.compile(f1);
  assert.equal(c1.errors, undefined, JSON.stringify(c1.errors));
  const one = texts(E.frame(E.instance(c1.widget), { vals: {}, layout, t: 1 }));
  assert.ok(two.length >= 2, JSON.stringify(two));
  assert.deepEqual(two, one);
  assert.deepEqual(drawn(look, SLOTS.text, {}), [], "a text has no scale");
  const panel = { size: [2, 2], fits: ["panel:body"], layers: [{ type: "text", repeat: { each: "slot.temperature.scale", as: "b" }, text: row, x: 0, y: 10 }] };
  const body = { ...SLOTS["panel:body"], slots: { ...SLOTS["panel:body"].slots, temperature: { ...SLOTS.number, of: "actor.body_temperature" } } };
  assert.deepEqual(drawn(panel, body, {}), one, "a panel's number slot has its scale too");
});

test("the rocker draws upright when its child chooses the vertical orientation, and refuses another word", () => {
  const rocker = shippedLook("looks-rocker.json", "rocker");
  const vals = { values: LIVE, modes: { master_mode: { position: "a" } } };
  const drawn = (options) => {
    const r = E.compileLook(rocker, SLOTS.mode, options);
    assert.equal(r.errors, undefined, JSON.stringify(r.errors));
    const f = E.frame(E.instance(r.widget), { vals, layout: { W: 136, H: 204, cell: 72, pad: 9, fs: FS[72], mono: false, label: "" }, t: 1, reduced: true });
    return { options: r.widget.options, text: JSON.stringify(f.layers) };
  };
  const flat = drawn({});
  const upright = drawn({ orientation: "vertical" });
  assert.equal(flat.options.orientation, "horizontal");
  assert.equal(upright.options.orientation, "vertical");
  assert.notEqual(upright.text, flat.text, "the paddle is drawn another way");
  assert.equal(drawn({ orientation: "horizontal" }).text, flat.text);
  const bad = E.compileLook(rocker, SLOTS.mode, { orientation: "sideways" });
  assert.match(JSON.stringify(bad.errors), /options\.orientation/);
});

test("a long text is cut to its width with a bounded number of measures", () => {
  let measures = 0;
  const ctx = { mono: false, measureTitle: (t, size) => { measures++; return t.length * size * 0.5; } };
  const o = { cls: "r-value", asked: 10, a: {} };
  const long = "A very long text value the game might send. ".repeat(100);
  const cut = E.shorten(long, o, 120, ctx);
  assert.ok(cut.endsWith("…"));
  assert.ok(cut.length * 5 <= 120, cut);
  // The longest cut: a letter more does not fit.
  assert.ok(`${long.slice(0, cut.length).trimEnd()}…`.length * 5 > 120 || long.slice(0, cut.length).endsWith(" "), cut);
  // log2 of 4500 letters is under 13: well under one measure a letter.
  assert.ok(measures <= 16, `${measures} measures`);
  measures = 0;
  assert.equal(E.shorten("short", o, 120, ctx), "short");
  assert.equal(measures, 1);
  assert.equal(E.shorten("much too long", o, 4, ctx), "");
});
