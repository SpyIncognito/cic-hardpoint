"use strict";
// The Power panel's columns and pip stacks fill while the game reports a system on, are empty and
// dim while off, and dashed with no reading. The game sends no pips: a full column means on.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
global.HP_GAUGES = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");

const WIDGETS = path.join(__dirname, "../../pages/widgets");
const read = (name) => JSON.parse(fs.readFileSync(path.join(WIDGETS, name), "utf8"));
const TYPES = read("types.json").definitions.types;
const LOOKS = read("looks-p1-panels.json").definitions.looks;
const W = read("widget-panel-power.json").widget;
const FS = { label: 12, small: 14, value: 20, big: 32 };

function slot() {
  const slots = {};
  for (const [name, t] of Object.entries(TYPES[W.type].slots)) slots[name] = { type: t.replace(/\?$/, ""), of: W.data[name], label: name, short: name.toUpperCase(), optional: t.endsWith("?"), shareable: false };
  return { type: W.type, of: W.type, label: W.name, short: "P", slots };
}
function rects(look, vals) {
  const r = E.compileLook(look, slot(), {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const [w, h] = look.size;
  const f = E.frame(E.instance(r.widget), { vals, layout: { W: w * 72, H: h * 72, cell: 72, pad: 9, fs: FS, mono: false, label: "", options: {} }, t: 1 });
  const out = [];
  const walk = (o) => {
    if (!o || o.on === false || o.hidden) return;
    if (o.items) return o.items.forEach(walk);
    out.push(o);
    (o.kids || []).forEach(walk);
  };
  f.layers.forEach(walk);
  return { f, out };
}

for (const id of ["power-columns", "power-pip-stack"]) {
  test(`${id}: an on system fills lit, an off one is empty and dim, an unknown one dashed`, () => {
    const look = LOOKS[id];
    // Weapons on, life support off, the rest not reported.
    const vals = { values: { "power.weapons": { on: true, value: true, text: "ON" }, "power.life_support": { on: false, value: false, text: "OFF" }, "app.link": { on: true, value: true, text: "LIVE" } }, modes: {} };
    const { f, out } = rects(look, vals);
    assert.equal(f.failed, undefined, f.failed);
    const json = JSON.stringify(out);
    assert.ok(json.includes("lamp-on"), "a lit column");
    const fills = out.map((o) => JSON.stringify(o));
    const lit = fills.filter((s) => /"fill":"[^"]*lamp-on|lamp-on/.test(s)).length;
    const none = rects(look, { values: {}, modes: {} }).out.map((o) => JSON.stringify(o));
    const litNone = none.filter((s) => s.includes("lamp-on")).length;
    assert.ok(lit > litNone, `${lit} lit parts with weapons on, ${litNone} with nothing reported`);
    assert.ok(none.some((s) => s.includes("dash")), "no reading draws dashed");
    const offOnly = rects(look, { values: { "power.life_support": { on: false, value: false, text: "OFF" } }, modes: {} }).out.map((o) => JSON.stringify(o));
    assert.ok(offOnly.some((s) => s.includes("0.5")), "an off column is dim");
  });
}

test("the power columns keep the note that the game sends no pips", () => {
  assert.ok(JSON.stringify(LOOKS["power-columns"]).includes("pips are not in the game API"));
});
