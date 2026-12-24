"use strict";
// Shields is one panel widget, panel.shields, over the shield total and the faces and
// countermeasures lists. Each look loads, draws its readings and says NO DATA without them; the
// looks copied from the combat-shields, shield-ring and shield-face-bars files draw what the files drew.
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
const LISTS = require("./shipped-catalog.js").lists;
const LOOKS = read(path.join(WIDGETS, "looks-shields.json")).definitions.looks;
const W = read(path.join(WIDGETS, "widget-panel-shields.json")).widget;
const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 64: { label: 11, small: 13, value: 18, big: 28 }, 48: { label: 11, small: 12, value: 15, big: 22 } };
const layout = (Wd, H, cell, mono) => ({ W: Wd, H, cell, textStep: cell, pad: 9, fs: FS[cell], mono, label: "" });
const NATIVE = read(path.join(WIDGETS, "looks-native.json")).definitions.looks;
const GAUGES = read(path.join(WIDGETS, "looks-gauges.json")).definitions.looks;
// A child's options are its choices, as the page passes them; its other keys sit over the look's.
const lookOf = (c) => (c.use ? { ...(LOOKS[c.use] || NATIVE[c.use] || GAUGES[c.use]), ...Object.fromEntries(Object.entries(c).filter(([k]) => !["use", "slot", "options"].includes(k))) } : c);
const list = (id) => {
  const l = LISTS.find((x) => x.id === id);
  assert.ok(l, `${id} is in actions.json`);
  return { type: "list", of: l.id, label: l.label, short: l.short, fields: Object.keys(l.fields) };
};
const SLOT = {
  type: "panel:shields", of: "panel:shields", label: W.name, short: W.name,
  slots: {
    total: { type: "number", of: "ship.shields", label: "Shields", short: "SHLD", scale: [0, 100] },
    faces: list(W.data.faces),
    countermeasures: { ...list(W.data.countermeasures), optional: true },
  },
};

// The same readings as the service gives format 1 (shieldFaces, weapons.countermeasures) and format 2 (lists).
function cases() {
  const one = (total, faces, cms) => ({
    old: { values: total === undefined ? {} : { "ship.shields": { fraction: total, text: `${Math.round(total * 100)}%` } },
      shieldFaces: faces.map((f) => (f >= 0 && f <= 1 ? { fraction: f } : {})), weapons: cms ? { countermeasures: cms.map(([type, amount]) => ({ type, amount })) } : undefined },
    now: { values: total === undefined ? {} : { "ship.shields": { fraction: total, text: `${Math.round(total * 100)}%` } },
      lists: { "shields.faces": faces.map((value) => ({ value })), ...(cms ? { countermeasures: cms.map(([type, amount]) => (amount ? { type: `COUNTERMEASURE_TYPE_${type}`, amount } : { type: `COUNTERMEASURE_TYPE_${type}` })) } : {}) } },
  });
  return [
    one(undefined, [], null),
    one(1, [1, 1, 1, 1], [["DECOY", 8], ["NOISE", 4]]),
    one(0.41, [0.8, 0.3, 0.1, 0.6], [["DECOY", 2], ["NOISE", 0]]),
    one(0.12, [0.2, 0.04], null),
    one(0.66, [0.9, 0.7, 0.5, 0.49, 0.25, 0], [["NOISE", 3]]),
    one(0.5, [1.4, -2, 0.5, 0.5], null),
  ];
}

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
function texts(f) {
  const out = [];
  const walk = (o) => {
    if (!o || o.on === false || o.hidden) return;
    if (o.items) return o.items.forEach(walk);
    if (o.text !== undefined) out.push(String(o.text));
    (o.kids || []).forEach(walk);
  };
  f.layers.forEach(walk);
  return out;
}

test("Shields is one panel widget with its face looks, the level's looks on its total slot, then every shared look that suits it", () => {
  assert.equal(W.id, "panel.shields");
  assert.equal(W.type, "panel:shields");
  assert.deepEqual(Object.keys(W.looks), ["plan", "combat", "ring", "face-bars", "outline-bars", "arc", "readout", "bar", "*"]);
  assert.deepEqual(["arc", "readout", "bar"].map((n) => W.looks[n].slot), ["total", "total", "total"]);
  assert.ok(W.looks[W.default]);
  const names = Object.entries(W.looks).filter(([n]) => n !== "*").map(([n, c]) => lookOf(c).name || n);
  assert.equal(new Set(names).size, names.length, "no look strip repeats a name");
});

// A look on the total slot draws the level as the shield level's own widget did.
for (const [name, child] of Object.entries(W.looks).filter(([, c]) => c.slot)) {
  test(`Shields ${name}: draws the shield level from the total slot, and says NO DATA without it`, () => {
    const look = lookOf(child);
    assert.ok(look.fits.includes("number"));
    const slot = SLOT.slots[child.slot];
    const r = E.compileLook(look, slot, child.options || {});
    assert.equal(r.errors, undefined, JSON.stringify(r.errors));
    for (const cell of [48, 64, 72]) {
      const lay = layout(cell * look.size[0], cell * look.size[1], cell, false);
      const on = E.frame(E.instance(r.widget), { vals: cases()[2].now, layout: lay, t: 0 });
      assert.equal(on.failed, undefined, `${name}@${cell}`);
      // The arc prints the number in its middle and the % under it.
      const shown = texts(on).join(" | ");
      assert.ok(name === "arc" ? shown.includes("41 | %") : shown.includes("41%"), `${name}@${cell}: ${shown}`);
      const off = E.frame(E.instance(r.widget), { vals: cases()[0].now, layout: lay, t: 0 });
      assert.equal(off.state, "nd", `${name}@${cell} without a reading is NO DATA`);
    }
  });
}

for (const [name, child] of Object.entries(W.looks).filter(([n, c]) => n !== "*" && !c.slot)) {
  test(`Shields ${name}: compiles against the slot, draws the total and each face, and says NO DATA without them`, () => {
    const look = lookOf(child);
    assert.deepEqual(look.fits, ["panel:shields"]);
    const r = E.compileLook(look, SLOT, {});
    assert.equal(r.errors, undefined, JSON.stringify(r.errors));
    for (const mono of [false, true]) {
      for (const cell of [48, 64, 72]) {
        const lay = layout(cell * look.size[0], cell * look.size[1], cell, mono);
        const on = E.frame(E.instance(r.widget), { vals: cases()[2].now, layout: lay, t: 0 });
        assert.equal(on.failed, undefined, `${name}@${cell}`);
        assert.notEqual(on.state, "nd");
        const shown = texts(on).join(" | ");
        // The ring draws each face as a bar under its letter; the others print each face's level.
        for (const want of name === "ring" ? ["41%", "F", "B", "L", "R"] : ["41%", "80%", "30%", "10%"]) assert.ok(shown.includes(want), `${name}@${cell}${mono ? " mono" : ""}: ${want} in ${shown}`);
        const off = E.frame(E.instance(r.widget), { vals: cases()[0].now, layout: lay, t: 0 });
        assert.equal(off.failed, undefined);
        assert.equal(off.state, "nd", `${name}@${cell} without a reading is NO DATA`);
      }
    }
  });
}

test("the combat look counts decoys and noise from the countermeasures list, a missing amount as none", () => {
  const look = lookOf(W.looks.combat);
  const r = E.compileLook(look, SLOT, {});
  const f = E.frame(E.instance(r.widget), { vals: cases()[2].now, layout: layout(432, 432, 72, false), t: 0 });
  const shown = texts(f);
  assert.ok(shown.includes("2") && shown.includes("0"), shown.join(" | "));
});

for (const [file, name] of [["combat-shields", "combat"], ["shield-ring", "ring"], ["shield-face-bars", "face-bars"]]) {
  test(`Shields ${name} draws the same as the old ${file} file widget`, () => {
    const old = E.compile(read(widgetFile(file)));
    assert.equal(old.errors, undefined, JSON.stringify(old.errors));
    const look = lookOf(W.looks[name]);
    const now = E.compileLook(look, SLOT, {});
    assert.equal(now.errors, undefined, JSON.stringify(now.errors));
    for (const mono of [false, true]) {
      for (const cell of [48, 64, 72]) {
        for (const c of cases()) {
          const lay = layout(cell * look.size[0], cell * look.size[1], cell, mono);
          const a = E.frame(E.instance(old.widget), { vals: c.old, layout: lay, t: 0 });
          const b = E.frame(E.instance(now.widget), { vals: c.now, layout: lay, t: 0 });
          const what = `${cell}${mono ? " mono" : ""} ${JSON.stringify(c.now.lists).slice(0, 80)}`;
          assert.equal(b.state, a.state, `${what}: state`);
          assert.deepEqual(shapes(b), shapes(a), what);
        }
      }
    }
  });
}

test("every shields retire row lands on a look the widget names, and each old entry is retired once", () => {
  const rows = read(path.join(PAGES, "retire/retire-shields.json")).rows;
  const others = fs.readdirSync(path.join(PAGES, "retire")).filter((n) => n !== "retire-shields.json").flatMap((n) => read(path.join(PAGES, "retire", n)).rows);
  for (const r of rows) {
    assert.equal(r.widget, "panel.shields");
    assert.ok(W.looks[r.to], `${r.kind} ${r.look} -> ${r.to}`);
    assert.ok(!others.some((o) => o.kind === r.kind && o.look === r.look && o.of === r.of), `${r.kind} ${r.look} ${r.of} retired once`);
  }
  assert.deepEqual(rows.filter((r) => r.kind === "shields").map((r) => r.look).sort(), ["combat", "facebars", "outline", "ring"]);
  assert.deepEqual(rows.filter((r) => r.kind === "file").map((r) => r.of).sort(), ["combat-shields", "shield-face-bars", "shield-ring"]);
});

test("one face is labelled as the overall level and two faces as two; four and six draw each", () => {
  const faceLooks = ["shields-plan", "shields-combat", "shields-ring", "shields-face-bars"];
  for (const id of faceLooks) {
    const r = E.compileLook(LOOKS[id], SLOT, {});
    assert.equal(r.errors, undefined, `${id}: ${JSON.stringify(r.errors)}`);
    const words = (faces) => {
      const f = E.frame(E.instance(r.widget), { vals: { values: { "ship.shields": { fraction: 0.5, text: "50%" } }, lists: { "shields.faces": faces.map((value) => ({ value })) } }, layout: layout(432, 432, 72, false), t: 1 });
      assert.equal(f.failed, undefined, `${id} ${faces.length}: ${f.failed}`);
      const out = [];
      const walk = (o) => { if (!o || o.on === false || o.hidden) return; if (o.items) return o.items.forEach(walk); if (o.text !== undefined) out.push(String(o.text)); (o.kids || []).forEach(walk); };
      f.layers.forEach(walk);
      return out;
    };
    const one = words([0]);
    assert.ok(one.includes("ALL"), `${id} with one face: ${one.join(", ")}`);
    assert.ok(!one.includes("1") && !one.includes("F") && !one.includes("FRONT"), `${id} names no face: ${one.join(", ")}`);
    const two = words([0.4, 0.6]);
    assert.ok(!two.includes("ALL"), `${id} with two faces: ${two.join(", ")}`);
    for (const n of [4, 6]) assert.ok(!words(Array(n).fill(0.5)).includes("ALL"), `${id} with ${n}`);
  }
});
