"use strict";
// Section 2a: toggles read and set as modes, where a toggle is moving, lamps, the app's own values.
const test = require("node:test");
const assert = require("node:assert/strict");
global.HP_GAUGES = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");

const lay = { W: 144, H: 144, cell: 72, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 } };
const make = (binds, more = {}) => {
  const names = Object.keys(binds);
  const c = E.compile({ format: 1, id: "t", version: "1", name: "T", tip: "", size: { w: 2, h: 2 }, binds,
    layers: names.map((n, i) => ({ type: "text", x: 0, y: 10 + i * 10, text: `known(${n}) ? ${n} : '-'` })), ...more });
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return c.widget;
};
const read = (w, vals) => {
  const f = E.frame(E.instance(w), { vals, layout: lay, t: 1 });
  return { texts: f.layers.map((o) => (o.on ? o.text : null)), state: f.state, missing: f.missing };
};

test("2a: a toggle reads as a mode with on and off, and where it is moving", () => {
  const w = make({ pos: { mode: "power.shields", as: "position" }, to: { mode: "power.shields", as: "movingTo" } });
  assert.deepEqual(read(w, { modes: { "power.shields": { freshness: "fresh", position: "off", movingTo: "on" } } }).texts, ["off", "on"]);
  const still = read(w, { modes: { "power.shields": { freshness: "fresh", position: "on" } } });
  // A toggle that is still has no movingTo; that is not missing data while its position is known.
  assert.deepEqual([still.texts, still.state, still.missing], [["on", "-"], "", []]);
  assert.equal(read(w, { modes: {} }).state, "nd");
  const gear = make({ g: { mode: "gear", as: "movingTo" } });
  assert.deepEqual(read(gear, { modes: { gear: { freshness: "stale", position: "off", movingTo: "on" } } }).texts, ["-"]);
});

test("2a: a press sets a toggle by position; mode and toggle ids are checked", () => {
  const w = make({ pos: { mode: "door_locks", as: "position" } }, { press: [{ id: "lock", x: 0, y: 0, w: 10, h: 10, send: { state: "door_locks", position: "on" } }] });
  assert.deepEqual(w.press[0].send, { state: "door_locks", position: "on" });
  const bad = E.compile({ format: 1, id: "t", version: "1", name: "T", tip: "", size: { w: 2, h: 2 }, binds: { a: { mode: "Power..x", as: "position" } }, layers: [] });
  assert.equal(bad.errors[0].key, "binds.a.mode");
});

test("2a: a value's lamp, and unknown lamps are missing", () => {
  const w = make({ l: { value: "caution.pwr", as: "lamp" } });
  assert.deepEqual(read(w, { values: { "caution.pwr": { text: "PWR", tone: "warn", lamp: "minor-flash" } } }).texts, ["minor-flash"]);
  assert.deepEqual(read(w, { values: { "caution.pwr": { text: "PWR", tone: "unknown", lamp: "unknown" } } }).texts, ["-"]);
  assert.deepEqual(read(w, { values: { "caution.pwr": { text: "PWR", lamp: "<b>" } } }).texts, ["-"]);
});

test("2a: the app's own values bind like any value", () => {
  const w = make({ link: { value: "app.link", as: "text" }, ship: { value: "app.in_ship", as: "on" } });
  assert.deepEqual(read(w, { values: { "app.link": { text: "LIVE", tone: "ok", on: true }, "app.in_ship": { text: "ON FOOT", tone: "ok", on: false } } }).texts, ["LIVE", "false"]);
});
