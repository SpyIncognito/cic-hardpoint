"use strict";
// Part 3 of the mass conversion: the actor, location and session widgets that were format 1 files
// or native panels are format 2 widgets now, each look reading its slot. Each look loads, draws its
// readings and says NO DATA without them; a look copied from an old file draws what the file drew.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
global.HP_GAUGES = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");
const { widgetFile } = require("./widget-file.js");

const PAGES = path.join(__dirname, "../../pages");
const WIDGETS = path.join(PAGES, "widgets");
const read = (file) => JSON.parse(fs.readFileSync(file, "utf8"));
const TYPES = read(path.join(WIDGETS, "types.json")).definitions.types;
const VALUES = require("./shipped-catalog.js").values;
const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 64: { label: 11, small: 13, value: 18, big: 28 }, 48: { label: 11, small: 12, value: 15, big: 22 } };
const layout = (W, H, cell, mono, label = "") => ({ W, H, cell, pad: 9, fs: FS[cell], mono, label });

const FILES = ["widget-actor-gravity.json", "widget-panel-atmosphere.json", "widget-panel-zones.json", "widget-panel-session.json"];
const P3_LOOKS = read(path.join(WIDGETS, "looks-p3-panels.json")).definitions.looks;
// A child as drawn: its own keys, or the p3 shared look it uses.
const lookOf = (c) => (c.use ? { ...P3_LOOKS[c.use], ...Object.fromEntries(Object.entries(c).filter(([k]) => k !== "use")) } : c);
const widgets = Object.fromEntries(FILES.map((f) => { const w = read(path.join(WIDGETS, f)).widget; return [w.id, w]; }));

const APP = { "app.link": "flag", "app.in_ship": "flag" };
const kindOf = (id) => {
  if (APP[id]) return APP[id];
  const v = VALUES.find((x) => x.id === id);
  return { number: "number", percent: "number", bool: "flag", text: "text", enum: "state" }[v.kind];
};
const one = (id, type) => {
  const v = VALUES.find((x) => x.id === id) || { label: id, short: id };
  const s = v.scale && (Array.isArray(v.scale) ? v.scale : [v.scale.min, v.scale.max]);
  return { type: type || kindOf(id), of: id, label: v.label, short: v.short, unit: v.unit, scale: s, shareable: false };
};
function slotOf(w) {
  if (!w.type.startsWith("panel:")) return one(w.data.value, w.type);
  const slots = {};
  for (const [name, t] of Object.entries(TYPES[w.type].slots)) {
    const id = w.data[name] || "";
    slots[name] = id ? { ...one(id), optional: t.endsWith("?") } : { type: t.replace(/\?$/, ""), of: "", optional: true };
    assert.equal(slots[name].type, t.replace(/\?$/, ""), `${w.id}.${name} is a ${t}`);
  }
  return { type: w.type, of: w.type, label: w.name, short: w.name, slots };
}
const inline = (w) => Object.entries(w.looks).filter(([n]) => n !== "*").map(([n, c]) => [n, lookOf(c)]).filter(([, c]) => c.layers);

function texts(f) {
  const out = [];
  const walk = (o) => {
    if (!o || o.on === false || o.hidden) return;
    if (o.items) return o.items.forEach(walk);
    if (o.text !== undefined) out.push(String(o.text));
    if (Array.isArray(o.words)) out.push(...o.words.map(String));
    if (o.label !== undefined) out.push(String(o.label));
    if (o.sub !== undefined) out.push(String(o.sub));
    (o.kids || []).forEach(walk);
  };
  f.layers.forEach(walk);
  return out;
}

const LIVE = {
  "app.link": { text: "LIVE", on: true, tone: "ok" }, "app.in_ship": { text: "YES", on: true, tone: "ok" },
  "actor.gravity": { text: "0.98", tone: "ok" }, "actor.breathable": { text: "BREATHABLE", on: true, tone: "ok" },
  "actor.pressure": { text: "1.01", tone: "ok" }, "actor.external_temperature": { text: "21", tone: "ok" },
  "location.armistice": { text: "ARMISTICE", on: true, tone: "ok" }, "location.jurisdiction": { text: "Stanton", tone: "ok" },
  "ship.name": { text: "Corsair", tone: "ok" }, "actor.locomotion": { text: "SEATED", tone: "ok" }, "actor.crew_role": { text: "PILOT", tone: "ok" }, "actor.seat": { text: "Pilot seat", tone: "ok" },
};
// Only the app's own values: the game sends nothing.
const IDLE = { "app.link": { text: "IDLE", on: false, tone: "off" }, "app.in_ship": { text: "NO", on: false, tone: "off" } };

// What each look must show with a reading.
const SHOWS = {
  "actor.gravity|gravity-key": ["0.98 G"],
  "panel.atmosphere|air-key": ["AIR OK", "1.01 ATM"],
  "panel.zones|chips": ["ARMISTICE", "STANTON"],
  "panel.session|rows": ["LIVE", "CORSAIR", "SEATED", "PILOT", "PILOT SEAT"],
};

for (const w of Object.values(widgets)) {
  test(`${w.name} (${w.id}): every look compiles against its slot, draws its reading, and says NO DATA without one`, () => {
    const slot = slotOf(w);
    assert.ok(w.looks["*"], "ends with every other shared look that suits it");
    assert.ok(w.looks[w.default], "its default is one of its looks");
    for (const [name, look] of inline(w)) {
      assert.deepEqual(look.fits, [w.type], `${name} fits its widget alone`);
      const r = E.compileLook(look, slot, {});
      assert.equal(r.errors, undefined, `${name}: ${JSON.stringify(r.errors)}`);
      for (const mono of [false, true]) {
        for (const cell of [48, 64, 72]) {
          const [cw, ch] = look.size;
          const lay = layout(cell * cw, cell * ch, cell, mono);
          const on = E.frame(E.instance(r.widget), { vals: { values: LIVE }, layout: lay, t: 0 });
          assert.equal(on.failed, undefined, `${name}@${cell}`);
          assert.notEqual(on.state, "nd", `${name}@${cell} has data`);
          const shown = texts(on).join(" | ");
          for (const want of SHOWS[`${w.id}|${name}`]) assert.ok(shown.includes(want), `${name}@${cell}${mono ? " mono" : ""}: ${want} in ${shown}`);
          const off = E.frame(E.instance(r.widget), { vals: { values: IDLE }, layout: lay, t: 0 });
          assert.equal(off.failed, undefined);
          assert.equal(off.state, "nd", `${name}@${cell} without a reading is NO DATA`);
        }
      }
    }
  });
}

test("no look strip repeats a name", () => {
  for (const w of Object.values(widgets)) {
    const names = Object.entries(w.looks).filter(([n]) => n !== "*").map(([n, c]) => lookOf(c).name || n);
    assert.equal(new Set(names).size, names.length, w.id);
  }
});

function shapes(f) {
  const out = [];
  const walk = (o, at) => {
    if (!o) return;
    if (o.items) return o.items.forEach((x, i) => walk(x, `${at}.${i}`));
    out.push(JSON.stringify({ at, type: o.type, a: o.a, paint: o.paint, text: o.text, hidden: o.hidden, on: o.on, cls: o.cls, words: o.words, label: o.label, m: o.m }));
    (o.kids || []).forEach((k, i) => walk(k, `${at}/${i}`));
  };
  f.layers.forEach((L, i) => walk(L, String(i)));
  return out;
}

// Each look copied from a format 1 file draws the same as the file, with data and without.
const FROM_FILES = [
  ["state-gravity", "actor.gravity", "gravity-key", [{}, { "actor.gravity": { text: "0.98", tone: "ok" } }, { "actor.gravity": { text: "2.71", tone: "bad" } }]],
  ["state-atmosphere", "panel.atmosphere", "air-key", [{}, { "actor.breathable": { text: "BREATHABLE", on: true } }, { "actor.breathable": { text: "BREATHABLE", on: true }, "actor.pressure": { text: "0.62", tone: "warn" } },
    { "actor.breathable": { text: "BREATHABLE", on: true }, "actor.external_temperature": { text: "70", tone: "bad" } }]],
  ["zone-chips", "panel.zones", "chips", [{}, { "location.armistice": { text: "ARMISTICE", on: true } }, { "location.jurisdiction": { text: "Stanton" } },
    { "location.armistice": { text: "NO ARMISTICE", on: false }, "location.jurisdiction": { text: "United Empire of Earth" } }]],
  ["session", "panel.session", "rows", [{ ...LIVE }, { "app.link": LIVE["app.link"], "app.in_ship": { text: "NO", on: false }, "actor.locomotion": { text: "ON FOOT" } }]],
];
for (const [file, id, look, cases] of FROM_FILES) {
  test(`${id}'s ${look} draws the same as the old ${file} file widget`, () => {
    const old = E.compile(read(widgetFile(file)));
    assert.equal(old.errors, undefined, JSON.stringify(old.errors));
    const now = E.compileLook(lookOf(widgets[id].looks[look]), slotOf(widgets[id]), {});
    assert.equal(now.errors, undefined, JSON.stringify(now.errors));
    for (const mono of [false, true]) {
      for (const cell of [48, 64, 72]) {
        for (const values of cases) {
          const [cw, ch] = lookOf(widgets[id].looks[look]).size;
          const input = { vals: { values }, layout: layout(cell * cw, cell * ch, cell, mono), t: 0 };
          const a = E.frame(E.instance(old.widget), input);
          const b = E.frame(E.instance(now.widget), input);
          const what = `${cell}${mono ? " mono" : ""} ${JSON.stringify(values).slice(0, 80)}`;
          assert.equal(b.state, a.state, `${what}: state`);
          assert.deepEqual(shapes(b), shapes(a), what);
        }
      }
    }
  });
}

// The old file put HELMET ON on its sub line, the first text a key drops when short of room, so
// Drake's wide letters lost it; it is a word of its own now, which a key never drops.
test("panel.atmosphere's air-key says HELMET ON as a word when there is no air, and the pressure on its sub line otherwise", () => {
  const now = E.compileLook(lookOf(widgets["panel.atmosphere"].looks["air-key"]), slotOf(widgets["panel.atmosphere"]), {});
  assert.equal(now.errors, undefined, JSON.stringify(now.errors));
  const keyOf = (values, mono) => {
    const f = E.frame(E.instance(now.widget), { vals: { values }, layout: layout(48 * 4, 48 * 2, 48, mono), t: 0 });
    const keys = [];
    const walk = (o) => { if (!o) return; if (o.items) return o.items.forEach(walk); if (o.key) keys.push(o); (o.kids || []).forEach(walk); };
    f.layers.forEach(walk);
    return keys[0];
  };
  for (const mono of [false, true]) {
    const none = keyOf({ "actor.breathable": { text: "NOT BREATHABLE", on: false } }, mono);
    assert.deepEqual(none.words, ["NO AIR", "HELMET ON"]);
    assert.equal(none.sub, "");
    assert.equal(none.m, "bad");
    const air = keyOf({ "actor.breathable": { text: "BREATHABLE", on: true }, "actor.pressure": { text: "0.98", value: 0.98 } }, mono);
    assert.deepEqual(air.words, ["AIR OK"]);
  }
  assert.deepEqual(lookOf(widgets["panel.atmosphere"].looks["air-key"]).size, [4, 2], "room for the icon beside Drake's words");
});

test("every p3 retire row lands on a look its widget names, and no row is in another file", () => {
  const rows = read(path.join(PAGES, "retire/retire-p3.json")).rows;
  const shared = new Set(Object.keys(read(path.join(WIDGETS, "looks-native.json")).definitions.looks));
  const others = fs.readdirSync(path.join(PAGES, "retire")).filter((n) => n !== "retire-p3.json").flatMap((n) => read(path.join(PAGES, "retire", n)).rows);
  for (const r of rows) {
    const w = widgets[r.widget];
    assert.ok(w, `${r.widget} is a p3 widget`);
    assert.ok(w.looks[r.to] || (w.looks["*"] && shared.has(r.to)), `${r.kind} ${r.look} ${r.of} -> ${r.widget} ${r.to}`);
    assert.ok(!others.some((o) => o.kind === r.kind && o.look === r.look && o.of === r.of), `${r.kind} ${r.of} retired once`);
  }
  const files = rows.filter((r) => r.kind === "file").map((r) => r.of).sort();
  assert.deepEqual(files, ["session", "state-atmosphere", "state-gravity", "zone-chips"]);
  assert.ok(rows.some((r) => r.kind === "status" && r.look === "session"), "the Session panel look");
});
