"use strict";
// The engine's side of the key tile: it hands widget-key.js formulas, parents, press ids and data.
const test = require("node:test");
const assert = require("node:assert/strict");
const E = require("../../pages/widget-engine.js");

const calls = [];
const FAKE = {
  KEYS: ["type", "show", "x", "y", "w", "h", "label", "words", "meaning", "icon", "file", "press"],
  compile(l, at, { formula, parents, fail }) {
    for (const k of Object.keys(l)) if (!this.KEYS.includes(k)) fail(`${at}.${k}`, "not a key");
    if (parents.some((p) => p.tilt !== undefined)) fail(`${at}.type`, "no key under a tilt");
    return { f: { meaning: formula(l.meaning, `${at}.meaning`), x: formula(l.x, `${at}.x`) }, press: l.press };
  },
  link(keys, ids, fail) {
    for (const K of keys) if (!ids.has(K.press)) fail(`${K.at}.press`, "no such area");
  },
  overlapping: false,
  overlap() { return this.overlapping; },
  out(L, o) {
    calls.push(o);
    return { m: o.nd ? "nd" : "", x: o.run(L.f.x) + o.ox, y: o.oy };
  },
};
const file = (layers, press = [{ id: "go", x: 0, y: 0, w: 10, h: 10, send: { action: "v_x" } }]) => ({
  format: 1, id: "k", version: "1", name: "K", tip: "", size: { w: 2, h: 2 },
  binds: { a: { value: "a.b" }, c: { value: "c.d" } }, let: { both: "a + c" }, layers, press,
});
const lay = { W: 144, H: 144, cell: 72, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 } };

test("a key layer: compiled by the key module, linked to its press area, given its data and place", (t) => {
  globalThis.HP_KEY = FAKE;
  t.after(() => { delete globalThis.HP_KEY; });
  const key = { type: "key", x: 3, meaning: "both", press: "go" };
  const c = E.compile(file([{ type: "group", x: 10, y: 20, layers: [key] }]));
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  const inst = E.instance(c.widget);
  const out = (binds) => E.frame(inst, { binds, layout: lay, t: 1 }).layers[0].kids[0];
  assert.deepEqual([out({ a: 1, c: 2 }).x, out({ a: 1, c: 2 }).y], [13, 20]);
  assert.equal(out({ a: 1, c: 2 }).m, "");
  // Through the let, the meaning reads a and c: one missing is the small mark, both NO DATA.
  out({ a: 1 });
  assert.deepEqual([calls.at(-1).nd, calls.at(-1).part, calls.at(-1).W, calls.at(-1).H], [false, true, 144, 144]);
  assert.equal(out({}).m, "nd");

  FAKE.overlapping = true;
  const stopped = E.frame(E.instance(c.widget), { binds: { a: 1, c: 2 }, layout: lay, t: 1 });
  FAKE.overlapping = false;
  assert.equal(stopped.failed, "keys overlap");

  const refused = (f) => E.compile(f).errors[0];
  assert.equal(refused(file([{ type: "group", tilt: 5, axis: "x", layers: [key] }])).reason, "no key under a tilt");
  assert.equal(refused(file([{ ...key, press: "gone" }])).key, "layers[0].press");
});
