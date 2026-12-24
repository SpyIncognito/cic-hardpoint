"use strict";
// Draft theme and language words: bars, bar colours, the stroke cap, the app's scale, upper, words, sweep.
const test = require("node:test");
const assert = require("node:assert/strict");
global.HP_GAUGES = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");

const lay = (more = {}) => ({ W: 288, H: 216, cell: 72, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 }, mono: false, label: "", ...more });
const make = (file) => {
  const c = E.compile({ format: 1, id: "t", version: "1", name: "T", tip: "", size: { w: 4, h: 3 }, ...file });
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return c.widget;
};
const texts = (f) => f.layers.flatMap((l) => (l.items ? l.items : [l])).filter((o) => o.on && o.text !== undefined).map((o) => o.text);

test("draft: bars follows the theme, plain unless it says segmented", () => {
  const w = make({ layers: [{ type: "text", x: 0, y: 10, text: "bars" }] });
  assert.deepEqual(texts(E.frame(E.instance(w), { binds: {}, layout: lay(), t: 1 })), ["plain"]);
  assert.deepEqual(texts(E.frame(E.instance(w), { binds: {}, layout: lay({ bars: "segmented" }), t: 1 })), ["segmented"]);
  assert.deepEqual(texts(E.frame(E.instance(w), { binds: {}, layout: lay({ bars: "<b>" }), t: 1 })), ["plain"]);
});

test("draft: bar and bar-off are colours, and a stroke may be up to 40 px", () => {
  const w = make({ layers: [{ type: "rect", x: 0, y: 0, w: 10, h: 10, fill: "'bar'", stroke: "'bar-off'", strokeWidth: 60 }] });
  const o = E.frame(E.instance(w), { binds: {}, layout: lay(), t: 1 }).layers[0];
  assert.equal(o.paint.fill, "bar");
  assert.equal(o.paint.stroke, "bar-off");
  assert.equal(o.paint.strokeWidth, 40);
});

test("draft: a value's scale comes from the app, the whole scale first and then its bands", () => {
  const w = make({
    binds: { s: { value: "actor.body_temperature", as: "scale" } },
    layers: [
      { type: "text", x: 0, y: 10, text: "fmt(at(s, 0, 'from'), 0) + '..' + fmt(at(s, 0, 'to'), 0) + at(s, 0, 'unit')" },
      { type: "text", repeat: { each: "s", as: "b" }, show: "b.tone != ''", x: 0, y: 30, text: "b.tone" },
    ],
  });
  const f = E.frame(E.instance(w), { vals: { values: {} }, layout: lay(), t: 1 });
  const G = global.HP_GAUGES.SCALES["actor.body_temperature"];
  assert.equal(texts(f)[0], `${G.min}..${G.max}${G.unit}`);
  assert.deepEqual(texts(f).slice(1), [...G.warn.map(() => "warn"), ...G.bad.map(() => "bad")]);
  const none = make({ binds: { s: { value: "no.such", as: "scale" } }, layers: [{ type: "text", x: 0, y: 10, text: "count(s)" }] });
  assert.deepEqual(texts(E.frame(E.instance(none), { vals: { values: {} }, layout: lay(), t: 1 })), []);
});

test("draft: upper and words", () => {
  const w = make({ binds: { s: { value: "actor.state", as: "text" } }, layers: [{ type: "text", x: 0, y: 10, text: "upper(words(s))" }] });
  assert.deepEqual(texts(E.frame(E.instance(w), { binds: { s: "on_foot__now" }, layout: lay(), t: 1 })), ["ON FOOT NOW"]);
  assert.deepEqual(texts(E.frame(E.instance(w), { binds: { s: undefined }, layout: lay(), t: 1 })), []);
});

test("draft: a sweep writes left to right, clears ahead of the pen and keeps the rest of the last pass", () => {
  const w = make({ layers: [{ type: "trace", sweep: true, x0: 0, x1: 100, seconds: 2, y: 50, amp: 10, sample: "1", head: 3 }] });
  const inst = E.instance(w);
  let f;
  for (let t = 0; t <= 2.5 + 1e-9; t += 0.05) f = E.frame(inst, { binds: {}, layout: lay(), t });
  const o = f.layers[0];
  const d = E.sweepD(o);
  const xs = (s) => [...s.matchAll(/[ML]([\d.]+) /g)].map((m) => +m[1]);
  // 2.5 s into a 2 s pass: the pen is a quarter across, the last pass shows from 0.25 s past it.
  assert.ok(Math.abs(Math.max(...xs(d.now)) - 25) < 1, d.now.slice(0, 80));
  assert.ok(Math.min(...xs(d.old)) >= 37, d.old.slice(0, 80));
  assert.ok(Math.abs(o.head.cx - 25) < 1);
  assert.equal(E.compile({ format: 1, id: "t", version: "1", name: "T", tip: "", size: { w: 4, h: 3 }, layers: [{ type: "trace", sweep: "yes", x0: 0, x1: 1, seconds: 1, y: 0, amp: 1, sample: "1" }] }).errors[0].key, "layers[0].sweep");
});

test("draft: role title draws the panel title; titlePre carries the theme's lead-in, capped at 4 characters", () => {
  const w = E.compile({ format: 1, id: "t", version: "1.0.0", name: "T", tip: "", size: { w: 2, h: 2 },
    layers: [{ type: "text", role: "'title'", x: 0, y: 10, size: "fsLabel", text: "titlePre + 'Shields'" }] }).widget;
  const at = (titlePre) => E.frame(E.instance(w), { vals: { values: {} }, layout: { W: 136, H: 136, cell: 72, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 }, mono: false, label: "", titlePre }, t: 0 }).layers[0];
  assert.equal(at("// ").text, "// Shields");
  assert.match(at("// ").cls, /r-title/);
  assert.equal(at(undefined).text, "Shields");
  assert.equal(at("<<<<<<<<").text, "<<<<Shields");
  assert.equal(at(3).text, "Shields");
});
