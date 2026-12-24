"use strict";
// p1's widgets (Ship and Power switches, the power flags and cautions, the power, doors and
// configuration panels, port locks): every look compiles against its widget's slot and draws, with a
// reading and without one, and the converted file looks draw what their old files drew.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
global.HP_GAUGES = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");

const WIDGETS = path.join(__dirname, "../../pages/widgets");
const read = (name) => JSON.parse(fs.readFileSync(path.join(WIDGETS, name), "utf8"));
const TYPES = read("types.json").definitions.types;
const PRESS_TYPES = read("press-types.json").definitions.types;
const LOOKS = Object.assign({}, ...fs.readdirSync(WIDGETS).filter((f) => f.startsWith("looks-")).map((f) => read(f).definitions.looks));
const FILES = ["widget-lights.json", "widget-decoupled.json", "widget-door-locks.json", "widget-esp.json", "widget-gsafe.json", "widget-light-amp.json",
  "widget-proximity.json", "widget-vtol.json", "widget-power-shields.json", "widget-power-thrusters.json", "widget-power-weapons.json",
  "widget-panel-power.json", "widget-panel-doors.json", "widget-panel-configuration.json", "widget-port-locks.json", "widgets-p1-power.json", "widgets-p1-caution.json",
  "widgets-settings-switches.json", "widget-panel-status-grid.json"];
const WIDGETS_P1 = FILES.flatMap((f) => { const j = read(f); return j.widgets || [j.widget]; });
// A widget file may carry its own looks too.
for (const f of FILES) Object.assign(LOOKS, read(f).definitions?.looks);
const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 64: { label: 11, small: 13, value: 18, big: 28 }, 48: { label: 11, small: 12, value: 15, big: 22 } };
const layout = (W, H, cell, mono) => ({ W, H, cell, pad: 9, fs: FS[cell], mono, label: "" });
const ONOFF = [{ name: "on", label: "ON", settable: true }, { name: "off", label: "OFF", settable: true }];
const LIVE = { "app.link": { text: "LIVE", tone: "ok", on: true } };

function slotOf(w) {
  if (w.type.startsWith("panel:")) {
    const slots = {};
    for (const [name, t] of Object.entries(TYPES[w.type].slots)) {
      const kind = t.replace(/\?$/, "");
      const of = w.data[name] || "";
      slots[name] = { type: kind, of, label: name, short: name.toUpperCase(), optional: t.endsWith("?"), shareable: false };
      if (kind === "switch") slots[name].positions = ONOFF;
    }
    return { type: w.type, of: w.type, label: w.name, short: "P", slots };
  }
  const of = w.data.state || w.data.value || w.data.action;
  const s = { type: w.type, of, label: w.name, short: w.name.toUpperCase().slice(0, 8), word: w.name.toUpperCase().slice(0, 8), reported: true };
  if (w.type === "switch") s.positions = w.id === "esp" ? [] : ONOFF;
  return s;
}

// A reading for every catalog id the widget reads: on for switches and flags, a caution amber.
function reading(w) {
  const values = { ...LIVE };
  const modes = {};
  const ids = w.type.startsWith("panel:") ? Object.values(w.data) : [w.data.state || w.data.value];
  for (const id of ids.filter(Boolean)) {
    if (w.data.state === id || ["lights", "decoupled", "door_locks", "esp", "gsafe", "light_amp", "proximity", "vtol", "power.shields", "power.thrusters", "power.weapons", "flight.cruise", "flight.gravity_compensation", "flight.speed_limiter", "weapons.gimbals_locked", "weapons.precision_lines", "weapons.use_lag_pips", "weapons.use_fading_pips", "weapons.magnified_ui", "weapons.staggered_fire", "ship.doors"].includes(id)) modes[id] = { position: "on" };
    values[id] = id.startsWith("caution.") ? { text: "CAUTION", tone: "warn", lamp: "minor" } : id === "ship.doors" ? { text: "SHUT", tone: "ok" } : { text: "ON", tone: "ok", on: true, lamp: "on" };
  }
  return { values, modes };
}

/** Each child as the page gets it: the look, its slot with its press type, and its options. */
function looksOf(w) {
  const out = [];
  for (const [name, c] of Object.entries(w.looks)) {
    if (name === "*") continue;
    const look = c.layers ? Object.fromEntries(Object.entries(c).filter(([k]) => k !== "type" && k !== "fill")) : LOOKS[c.use || name];
    assert.ok(look, `${w.id} ${name}: its look exists`);
    const typeName = typeof c.press === "string" ? c.press : c.layers && PRESS_TYPES[c.type] ? c.type : null;
    const slot = slotOf(w);
    if (c.type === "action") Object.assign(slot, { type: "action", parentType: w.type });
    if (typeName) {
      const t = PRESS_TYPES[typeName];
      Object.assign(slot, { press: `${w.id}|${name}`, sided: Boolean(t.sides), pressImages: [...new Set([...Object.values(t.states).map((s) => s.image), t.nullImage].filter(Boolean))] });
      if (t.sides) slot.positions = Object.keys(t.sides).map((n) => ({ name: n, label: n.toUpperCase(), settable: true }));
    }
    out.push({ name, look, slot, options: c.options || {}, size: c.size || look.size });
  }
  return out;
}

const texts = (f) => {
  const out = [];
  const walk = (o) => {
    if (!o || o.on === false || o.hidden) return;
    if (o.items) return o.items.forEach(walk);
    if (o.text !== undefined) out.push(o.text);
    if (o.words) out.push(...o.words.filter(Boolean));
    (o.kids || []).forEach(walk);
  };
  f.layers.forEach(walk);
  return out;
};

for (const w of WIDGETS_P1) {
  test(`${w.id}: every look compiles and draws, with a reading and without`, () => {
    const looks = looksOf(w);
    assert.ok(looks.length >= 1);
    assert.ok(looks.some((l) => l.name === w.default), `${w.id}: its default ${w.default} is one of its looks`);
    for (const l of looks) {
      const r = E.compileLook(l.look, l.slot, l.options);
      assert.equal(r.errors, undefined, `${w.id} ${l.name}: ${JSON.stringify(r.errors)}`);
      for (const [cell, k] of [[48, 1], [72, 1], [48, 2]]) {
        const [W, H] = [l.size[0] * cell * k, l.size[1] * cell * k];
        for (const mono of [false, true]) {
          const presses = l.slot.press ? { [l.slot.press]: { state: null, image: l.slot.pressImages.find((i) => /up|centre|level/.test(i)) || l.slot.pressImages[0] } } : {};
          const withData = E.frame(E.instance(r.widget), { vals: { ...reading(w), presses }, layout: layout(W, H, cell, mono), t: 0 });
          assert.equal(withData.failed, undefined, `${w.id} ${l.name} ${W}x${H}: ${withData.failed}`);
          assert.notEqual(withData.state, "nd", `${w.id} ${l.name}: a reading is drawn, not NO DATA`);
          // A key that sends an action draws its words whatever the game reports.
          if (l.slot.press || l.slot.type === "action" || /button$|-key$/.test(l.name)) continue;
          const none = E.frame(E.instance(r.widget), { vals: { values: LIVE, modes: {} }, layout: layout(W, H, cell, mono), t: 0 });
          assert.equal(none.failed, undefined);
          assert.equal(none.state, "nd", `${w.id} ${l.name}: without a reading the tile says no data`);
        }
      }
    }
  });
}

test("no look strip repeats a name", () => {
  for (const w of WIDGETS_P1) {
    const names = looksOf(w).map((l) => w.looks[l.name].name || l.look.name || l.name);
    assert.equal(new Set(names).size, names.length, `${w.id}: ${names.join(", ")}`);
  }
});

test("each switch keeps a key per action it took in, pressing that action's position or the toggle", () => {
  for (const w of WIDGETS_P1.filter((x) => x.type === "switch")) {
    assert.equal(w.looks["action-button"].use, "action-button", `${w.id}: the toggle`);
    if (w.id === "esp") continue;
    // The 0.4.2 settings switches take the shared on and off keys.
    const [on, off] = w.looks["on-button"] ? [w.looks["on-button"], w.looks["off-button"]] : [LOOKS[w.looks["on-key"].use], LOOKS[w.looks["off-key"].use]];
    assert.deepEqual(on.press[0].send, { set: "on" }, w.id);
    assert.deepEqual(off.press[0].send, { set: "off" }, w.id);
  }
  for (const n of ["push-round-lock", "push-square-lock", "push-wide-lock"]) {
    const c = read("widget-door-locks.json").widget.looks[n];
    assert.equal(c.type, "single");
    assert.deepEqual(c.fill, { action: "v_lock_all_doors" });
  }
});

/** Every drawn shape of a frame, for comparing two looks. */
function shapes(f) {
  const out = [];
  const walk = (o, at) => {
    if (!o) return;
    if (o.items) return o.items.forEach((x, i) => walk(x, `${at}.${i}`));
    out.push(JSON.stringify({ at, type: o.type, a: o.a, paint: o.paint, text: o.text, words: o.words, hidden: o.hidden, on: o.on }));
    (o.kids || []).forEach((k, i) => walk(k, `${at}/${i}`));
  };
  f.layers.forEach((L, i) => walk(L, String(i)));
  return out;
}

// The old file and its look over the same reading: the file's binds as the service filled them,
// the look's slots as the panel fills them.
function sameAsFile(file, widget, look, cases, label = "") {
  const old = E.compile(read(`${file}.json`));
  assert.equal(old.errors, undefined, JSON.stringify(old.errors));
  const w = WIDGETS_P1.find((x) => x.id === widget);
  const l = looksOf(w).find((x) => x.name === look);
  const now = E.compileLook(l.look, l.slot, {});
  assert.equal(now.errors, undefined, JSON.stringify(now.errors));
  for (const [name, vals] of cases) {
    for (const [cell, cw, ch] of [[72, ...l.size], [48, ...l.size], [64, l.size[0] + 1, l.size[1] + 1]]) {
      const input = { vals, layout: { ...layout(cell * cw, cell * ch, cell, false), label }, t: 0 };
      const a = E.frame(E.instance(old.widget), input);
      const b = E.frame(E.instance(now.widget), input);
      assert.equal(b.state, a.state, `${file} ${name} ${cw}x${ch}@${cell}: state`);
      assert.deepEqual(shapes(b), shapes(a), `${file} ${name} ${cw}x${ch}@${cell}`);
    }
  }
}

test("the doors panel's selector draws what the doors file drew", () => {
  sameAsFile("doors", "panel.doors", "selector", [
    ["no data", { values: {}, modes: {} }],
    ["shut and locked", { values: { "ship.doors": { text: "SHUT", tone: "ok" } }, modes: { door_locks: { position: "on" } } }],
    ["open, locks moving", { values: { "ship.doors": { text: "OPEN", tone: "ok" } }, modes: { door_locks: { position: "off", movingTo: "on" } } }],
  ], "Crew doors");
});

// The pips no longer draw as the pip-stack file did: they fill while a system is on
// (power-columns.test.js), where the file left them empty.
test("the power panel's pip-stack keys press their slots", () => {
  const look = LOOKS["power-pip-stack"];
  assert.deepEqual(look.press.map((p) => p.send), [
    { slot: "thrusters", set: "on" }, { slot: "thrusters", set: "off" }, { slot: "weapons_switch", set: "on" }, { slot: "weapons_switch", set: "off" },
    { slot: "shields_switch", set: "on" }, { slot: "shields_switch", set: "off" }]);
});

test("the shields and thrusters rockers draw what their files drew, pressing on and off", () => {
  for (const [file, id] of [["rocker-shields", "power.shields"], ["rocker-thrusters", "power.thrusters"]]) {
    sameAsFile(file, id, "rocker-window", ["on", "off", undefined].map((p) => [String(p), { values: {}, modes: p ? { [id]: { position: p } } : {}, label: "" }]));
    const look = read(`widget-${id.replace(".", "-")}.json`).widget.looks["rocker-window"];
    assert.deepEqual(look.press.map((p) => p.send), [{ set: "on" }, { set: "off" }]);
  }
});

test("the configuration list draws every row, ticks what is on, and presses Coupled and G-safe", () => {
  const w = WIDGETS_P1.find((x) => x.id === "panel.configuration");
  const l = looksOf(w)[0];
  const r = E.compileLook(l.look, l.slot, {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  for (const [W, H] of [[288, 432], [432, 288]]) {
    const f = E.frame(E.instance(r.widget), { vals: { values: { "flight.cruise": { text: "ON", on: true, tone: "ok" } }, modes: { decoupled: { position: "off" } } }, layout: layout(W, H, 48, false), t: 0 });
    const shown = texts(f);
    for (const word of ["FLIGHT", "HUD", "GUNNERY", "Coupled", "G-safe"]) assert.ok(shown.some((t) => t.includes(word)), `${W}x${H}: ${word} in ${shown.join(", ")}`);
    assert.equal(shown.length, 3 + 16);
  }
  assert.deepEqual(l.look.press.map((p) => p.send), [{ slot: "decoupled", toggle: true }, { slot: "gsafe", toggle: true }]);
});
