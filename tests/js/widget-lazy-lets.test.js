"use strict";
// Lets run on first read: a phase() nothing drawn reads does not keep a still widget redrawing.
const test = require("node:test");
const assert = require("node:assert/strict");
const E = require("../../pages/widget-engine.js");

const lay = { W: 144, H: 144, cell: 72, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 } };
const compile = (file) => {
  const c = E.compile({ format: 1, id: "t", version: "1", name: "T", tip: "", size: { w: 2, h: 2 }, ...file });
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return c.widget;
};
const gear = (position, movingTo) => ({ modes: { gear: { freshness: "fresh", position, ...(movingTo ? { movingTo } : {}) } } });

test("an unread phase() leaves a still widget still; read, it animates", () => {
  const w = compile({
    binds: { pos: { mode: "gear", as: "position" }, to: { mode: "gear", as: "movingTo" } },
    let: { blink: "phase(1) < 0.5" },
    layers: [
      { type: "text", x: 0, y: 10, text: "pos" },
      { type: "text", x: 0, y: 30, show: "known(to)", text: "blink ? 'MOVING' : ''" },
    ],
  });
  const inst = E.instance(w);
  assert.equal(E.frame(inst, { vals: gear("on"), layout: lay, t: 1 }).moving, false);
  assert.equal(E.frame(inst, { vals: gear("off", "on"), layout: lay, t: 2 }).moving, true);
});
