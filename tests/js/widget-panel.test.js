"use strict";
// Panel types (widget format 2): a look over several slots reads slot.<name>.<field>, an optional
// slot left out reads as missing, and NO DATA shows only when none of the slots is there.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
global.HP_GAUGES = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");
const { F1_DIR } = require("./widget-file.js");

const WIDGETS = path.join(__dirname, "../../pages/widgets");
const read = (file) => JSON.parse(fs.readFileSync(file, "utf8"));
const TYPES = read(path.join(WIDGETS, "types.json")).definitions.types;
const PANELS = Object.entries(TYPES).filter(([id]) => id.startsWith("panel:"));
const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 64: { label: 11, small: 13, value: 18, big: 28 }, 48: { label: 11, small: 12, value: 15, big: 22 } };
const layout = (W, H, cell, mono) => ({ W, H, cell, pad: 9, fs: FS[cell], mono, label: "" });

// A slot as the service sends it: each panel slot with the catalog id it reads ("" when left out).
function panelSlot(type, fills, label) {
  const slots = {};
  for (const [name, t] of Object.entries(TYPES[type].slots)) {
    const kind = t.replace(/\?$/, "");
    const of = fills[name] || "";
    slots[name] = { type: kind, of, label: of ? name : "", short: name.toUpperCase(), optional: t.endsWith("?"), shareable: false };
    if (kind === "switch" || kind === "mode") slots[name].positions = [{ name: "on", label: "ON", settable: true }, { name: "off", label: "OFF", settable: true }];
    if (kind === "list") slots[name].fields = ["name"];
  }
  return { type, of: type, label: label || TYPES[type].name, short: "P", slots };
}

// A look that writes one line per slot, reading what that slot's type has.
function readerLook(type) {
  const names = Object.keys(TYPES[type].slots);
  const field = (n) => {
    const kind = TYPES[type].slots[n].replace(/\?$/, "");
    return kind === "list" ? `fmt(slot.${n}.count, 0)` : kind === "number" ? `fmt(slot.${n}.value, 1)` : `slot.${n}.text`;
  };
  return {
    fits: [type], size: [4, 4],
    layers: names.map((n, i) => ({ type: "text", x: "pad", y: `pad + ${(i + 1) * 12}`, size: 10, text: `known(${field(n)}) ? '${n} ' + ${field(n)} : '${n} -'` })),
  };
}

const ID = { number: "ship.speed", flag: "ship.landed", text: "ship.name", state: "game.state", switch: "gear", mode: "master_mode", list: "weapons" };
const fillAll = (type) => Object.fromEntries(Object.entries(TYPES[type].slots).map(([n, t]) => [n, `${ID[t.replace(/\?$/, "")]}`]));
const valuesFor = () => ({
  values: { "ship.speed": { text: "12.5", tone: "ok" }, "ship.landed": { text: "YES", on: true, tone: "ok" }, "ship.name": { text: "Cutter", tone: "ok" }, "game.state": { text: "IN GAME", tone: "ok" } },
  modes: { gear: { position: "on" }, master_mode: { position: "nav" } },
  lists: { weapons: [{ name: "Gun" }] },
});

function texts(f) {
  const out = [];
  const walk = (o) => {
    if (!o || o.on === false || o.hidden) return;
    if (o.items) return o.items.forEach(walk);
    if (o.text !== undefined) out.push(o.text);
    (o.kids || []).forEach(walk);
  };
  f.layers.forEach(walk);
  return out;
}

for (const [type, def] of PANELS) {
  test(`${type}: the type loads, and a look fitting it compiles and draws against a slot set`, () => {
    assert.ok(Object.keys(def.slots).length >= 2, "a panel names several slots");
    const r = E.compileLook(readerLook(type), panelSlot(type, fillAll(type)), {});
    assert.equal(r.errors, undefined, JSON.stringify(r.errors));
    const f = E.frame(E.instance(r.widget), { vals: valuesFor(), layout: layout(288, 288, 72, false), t: 0 });
    assert.equal(f.failed, undefined);
    assert.equal(texts(f).length, Object.keys(def.slots).length);
  });
}

test("a slot reads as its own type: number, flag text, a list's count, a switch's position", () => {
  const r = E.compileLook(readerLook("panel:configuration"), panelSlot("panel:configuration", { decoupled: "gear", cruise: "ship.landed" }), {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const f = E.frame(E.instance(r.widget), { vals: valuesFor(), layout: layout(288, 288, 72, false), t: 0 });
  const shown = texts(f);
  assert.ok(shown.includes("decoupled ON"), shown.join(", "));
  assert.ok(shown.includes("cruise YES"), shown.join(", "));
  assert.ok(shown.includes("gsafe -"), "a slot left out reads as missing");
  assert.equal(f.state, "");
});

test("an optional slot left out compiles and reads missing; NO DATA only when none of the slots is there", () => {
  const look = { fits: ["panel:body"], size: [4, 4], layers: [
    { type: "text", x: 0, y: 12, size: 10, text: "known(slot.health.value) ? 'hp' : 'no hp'" },
    { type: "text", x: 0, y: 24, size: 10, text: "known(slot.heart_rate.value) ? 'hr' : 'no hr'" },
    { type: "text", x: 0, y: 36, size: 10, text: "known(slot.life.text) ? slot.life.text : 'no life'" },
  ] };
  const slot = panelSlot("panel:body", { health: "actor.health", heart_rate: "actor.heart_rate", temperature: "actor.body_temperature" });
  assert.equal(slot.slots.life.of, "");
  const r = E.compileLook(look, slot, {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const frame = (values) => E.frame(E.instance(r.widget), { vals: { values }, layout: layout(288, 288, 72, false), t: 0 });
  assert.equal(frame({}).state, "nd", "none of the slots there");
  const one = frame({ "actor.heart_rate": { text: "72", tone: "ok" } });
  assert.equal(one.state, "", "one slot there is not NO DATA");
  assert.deepEqual(texts(one), ["no hp", "hr", "no life"]);
});

test("slot.<name>.<field> is the panel's alone: no other name takes two dots", () => {
  assert.equal(E.tokenize("slot.health.value")[0].v, "slot.health.value");
  assert.throws(() => E.tokenize("it.name.value"), /unexpected '\.'/);
  const bad = E.compileLook({ fits: ["number"], size: [2, 2], layers: [{ type: "text", x: 0, y: 0, size: 10, text: "slot.value.x" }] }, { type: "number", of: "ship.speed", label: "Speed" }, {});
  assert.ok(bad.errors, "a single slot has no slot.value.x");
});

// The worked example: the body figure, once a format 1 file, is the body panel's figure look.
const BODY_SLOT = panelSlot("panel:body", { health: "actor.health", heart_rate: "actor.heart_rate", temperature: "actor.body_temperature", life: "actor.life" }, "Body");
for (const n of ["health", "heart_rate", "temperature", "life"]) BODY_SLOT.slots[n].label = n;

function shapes(f) {
  const out = [];
  const walk = (o, at) => {
    if (!o) return;
    if (o.items) return o.items.forEach((x, i) => walk(x, `${at}.${i}`));
    out.push(JSON.stringify({ at, type: o.type, a: o.a, paint: o.paint, text: o.text, hidden: o.hidden, on: o.on, cls: o.cls }));
    (o.kids || []).forEach((k, i) => walk(k, `${at}/${i}`));
  };
  f.layers.forEach((L, i) => walk(L, String(i)));
  return out;
}

test("the body panel's figure look draws the same as the old body-figure file widget", () => {
  const old = E.compile(read(path.join(F1_DIR, "body-figure.json")));
  assert.equal(old.errors, undefined, JSON.stringify(old.errors));
  const looks = read(path.join(WIDGETS, "looks-body.json")).definitions.looks;
  const widget = read(path.join(WIDGETS, "widget-body.json")).widget;
  assert.equal(widget.type, "panel:body");
  assert.equal(widget.looks.figure.use, "body-figure");
  const now = E.compileLook(looks["body-figure"], BODY_SLOT, {});
  assert.equal(now.errors, undefined, JSON.stringify(now.errors));
  const CASES = [
    ["no data", {}],
    ["healthy", { "actor.health": { text: "92 %", tone: "ok", fraction: 0.92 }, "actor.heart_rate": { text: "72 bpm", tone: "ok" }, "actor.body_temperature": { text: "36.6 °C", tone: "ok" } }],
    ["low", { "actor.health": { text: "38 %", tone: "warn", fraction: 0.38 }, "actor.heart_rate": { text: "130 bpm", tone: "ok" } }],
    ["critical", { "actor.health": { text: "12 %", tone: "bad", fraction: 0.12 }, "actor.body_temperature": { text: "39.9 °C", tone: "ok" } }],
    ["only temperature", { "actor.body_temperature": { text: "33.1 °C", tone: "ok" } }],
    ["downed", { "actor.health": { text: "40 %", tone: "warn", fraction: 0.4 }, "actor.life": { text: "DOWNED", tone: "warn" } }],
  ];
  let n = 0;
  for (const mono of [false, true]) {
    for (const [cell, cw, ch] of [[72, 6, 8], [64, 6, 8], [48, 6, 8], [72, 4, 4], [48, 4, 4], [72, 3, 3]]) {
      for (const label of ["", "Medic"]) {
        for (const [name, values] of CASES) {
          for (const t of [0, 0.1, 0.5]) {
            const input = { vals: { values }, layout: { ...layout(cell * cw, cell * ch, cell, mono), label }, t };
            const a = E.frame(E.instance(old.widget), input);
            const b = E.frame(E.instance(now.widget), input);
            const what = `${mono ? "mono " : ""}${cw}x${ch}@${cell} ${label || "no label"} ${name} t=${t}`;
            assert.equal(b.state, a.state, `${what}: state`);
            assert.deepEqual(b.missing, a.missing.map((m) => ({ hp: "slot.health.fraction", bpm: "slot.heart_rate.value", hrTone: "slot.heart_rate.tone", hrText: "slot.heart_rate.scaled", bt: "slot.temperature.value", btTone: "slot.temperature.tone", btText: "slot.temperature.scaled" })[m]), `${what}: missing`);
            assert.deepEqual(shapes(b), shapes(a), what);
            n++;
          }
        }
      }
    }
  }
  assert.ok(n > 300);
});

// A format 2 look against the format 1 file it came from: the same shapes in every case.
function sameAsOld(oldFile, look, slot, CASES, sizes, missingAs) {
  const old = E.compile(read(path.join(F1_DIR, oldFile)));
  assert.equal(old.errors, undefined, JSON.stringify(old.errors));
  const now = E.compileLook(look, slot, {});
  assert.equal(now.errors, undefined, JSON.stringify(now.errors));
  let n = 0;
  for (const mono of [false, true]) {
    for (const [cell, cw, ch] of sizes) {
      for (const label of ["", "Medic"]) {
        for (const [name, values] of CASES) {
          for (const t of [0, 0.1, 0.5]) {
            const input = { vals: { values }, layout: { ...layout(cell * cw, cell * ch, cell, mono), label }, t };
            const a = E.frame(E.instance(old.widget), input);
            const b = E.frame(E.instance(now.widget), input);
            const what = `${oldFile} ${mono ? "mono " : ""}${cw}x${ch}@${cell} ${label || "no label"} ${name} t=${t}`;
            assert.equal(b.state, a.state, `${what}: state`);
            assert.deepEqual([...b.missing].sort(), a.missing.map((m) => missingAs[m] || m).sort(), `${what}: missing`);
            assert.deepEqual(shapes(b), shapes(a), what);
            n++;
          }
        }
      }
    }
  }
  return n;
}

test("the body panel's x-ray look draws the same as the old body-xray file widget, masks and all", () => {
  const looks = read(path.join(WIDGETS, "looks-body.json")).definitions.looks;
  const widget = read(path.join(WIDGETS, "widget-body.json")).widget;
  assert.equal(widget.looks["x-ray"].use, "body-xray");
  assert.deepEqual(looks["body-xray"].masks, read(path.join(F1_DIR, "body-xray.json")).images);
  const CASES = [
    ["no data", {}],
    ["healthy", { "actor.health": { text: "92 %", tone: "ok", fraction: 0.92 }, "actor.heart_rate": { text: "72 bpm", tone: "ok" }, "actor.body_temperature": { text: "36.6 °C", tone: "ok" }, "actor.life": { text: "UP", tone: "ok" } }],
    ["low", { "actor.health": { text: "38 %", tone: "warn", fraction: 0.38 }, "actor.heart_rate": { text: "130 bpm", tone: "ok" } }],
    ["critical", { "actor.health": { text: "12 %", tone: "bad", fraction: 0.12 }, "actor.body_temperature": { text: "39.9 °C", tone: "bad" } }],
    ["dead", { "actor.health": { text: "0 %", tone: "bad", fraction: 0 }, "actor.life": { text: "DEAD", tone: "bad" } }],
  ];
  const missingAs = { hpFrac: "slot.health.fraction", hpTone: "slot.health.tone", hp: "slot.health.value", bpm: "slot.heart_rate.value", hrTone: "slot.heart_rate.tone", tTone: "slot.temperature.tone", temp: "slot.temperature.value", life: "slot.life.value" };
  const n = sameAsOld("body-xray.json", looks["body-xray"], BODY_SLOT, CASES, [[72, 6, 8], [48, 6, 8], [72, 4, 5], [48, 3, 4]], missingAs);
  assert.ok(n > 200);
});

const TITLES = { "actor.external_temperature": "Outside temp" };
for (const [file, widgetFile, child, id] of [
  ["body-temp-column.json", "widget-actor-body-temperature.json", "column", "actor.body_temperature"],
  ["dial-outside-temp.json", "widget-actor-external-temperature.json", "dial", "actor.external_temperature"],
]) {
  test(`${widgetFile}'s ${child} look reads the catalog scale from its slot and draws as ${file} did`, () => {
    const w = read(path.join(WIDGETS, widgetFile)).widget;
    assert.equal(w.data.value, id);
    // The shared dial titles itself with the slot's label; the old files gave their own.
    const slot = { type: "number", of: id, label: TITLES[id] || w.name, short: "T", unit: "°C" };
    const CASES = [["no data", {}], ...[-60, -20, 0, 20, 33, 36.6, 38.5, 41, 50, 70].map((x) => [`${x}`, { [id]: { text: `${x} °C`, tone: "ok" } }])];
    const missingAs = { x: "slot.value", tone: "slot.tone", text: "slot.scaled" };
    const shared = read(path.join(WIDGETS, "looks-gauges.json")).definitions.looks;
    const look = w.looks[child].use ? shared[w.looks[child].use] : w.looks[child];
    assert.ok(sameAsOld(file, look, slot, CASES, [[72, 2, 4], [48, 2, 4], [72, 3, 3], [48, 3, 3], [72, 4, 4]], missingAs) > 100);
  });
}
