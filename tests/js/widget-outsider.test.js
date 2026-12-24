"use strict";
// Three widgets written from the format doc alone: a landing-gear key, fuel with a warning level the
// player sets, and G-force with a peak mark. They needed two draft additions, number options and
// peak(); no new kind of press.
const test = require("node:test");
const assert = require("node:assert/strict");
global.HP_GAUGES = require("./catalog-scales.js");
global.HP_KEY = require("../../pages/widget-key.js");
const E = require("../../pages/widget-engine.js");
const { widgetFile } = require("./widget-file.js");

const FS = { label: 12, small: 14, value: 20, big: 32 };
const lay = (w, h, more = {}) => ({ W: w * 72 - 8, H: h * 72 - 8, cell: 72, pad: 9, fs: FS, mono: false, label: "", ...more });
const load = (name) => {
  const c = E.compile(require(widgetFile(name)));
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return c.widget;
};
const refusedAt = (def) => (E.compile({ format: 1, id: "t", version: "1.0.0", name: "T", tip: "", layers: [], ...def }).errors || [{}])[0].key;
const shown = (f) => f.layers.filter((o) => o.key && !o.hidden);
const centre = (f, id) => { const P = f.press.find((p) => p.id === id); return [P.x + P.w / 2, P.y + P.h / 2]; };

test("gear key: up offers lowering, down offers raising, each by the toggle's position", () => {
  const w = load("gear-key");
  const gear = (m) => ({ modes: { gear: { freshness: "fresh", ...m } } });
  for (const [m, word, meaning, icon, area, position] of [
    [{ position: "off" }, "UP", "off", "gear-up", "deploy", "on"],
    [{ position: "on" }, "DOWN", "on", "gear-down", "retract", "off"],
    [{ position: "off", movingTo: "on" }, "DEPLOYING", "arm", "gear-moving", "deploy", "on"],
    [{ position: "on", movingTo: "off" }, "RETRACTING", "arm", "gear-moving", "retract", "off"],
  ]) {
    const inst = E.instance(w);
    const f = E.frame(inst, { vals: gear(m), layout: lay(3, 2), t: 1 });
    const keys = shown(f);
    assert.equal(keys.length, 1, word);
    assert.deepEqual([keys[0].words[0], keys[0].m, keys[0].icon, keys[0].press], [word, meaning, icon, area], word);
    assert.deepEqual(E.press(inst, f, ...centre(f, area), 1).send, { state: "gear", position }, word);
  }
});

test("gear key: no data while the game does not report the gear; the press then lowers only", () => {
  const w = load("gear-key");
  const f = E.frame(E.instance(w), { vals: {}, layout: lay(3, 2), t: 1 });
  assert.equal(f.state, "nd");
  assert.deepEqual(shown(f).map((k) => k.press), ["deploy"]);
});

test("fuel: a bar turns to warn below the player's level; a level outside the range keeps the default", () => {
  const w = load("fuel-low-warn");
  const vals = (h2, qt) => ({ values: { "ship.hydrogen_fuel": { text: "", tone: "ok", fraction: h2 }, "ship.quantum_fuel": { text: "", tone: "ok", fraction: qt } } });
  const fills = (f) => f.layers[1].items.map((it) => it.kids[2].paint.fill);
  const at = (v, options) => E.frame(E.instance(w), { vals: v, layout: lay(5, 2, { options }), t: 1 });
  assert.deepEqual(fills(at(vals(0.2, 0.8))), ["warn", "bar"], "default 25 %");
  assert.equal(at(vals(0.2, 0.8)).state, "warn");
  assert.deepEqual(fills(at(vals(0.2, 0.8), { warnBelow: 15 })), ["bar", "bar"], "the player set 15 %");
  assert.equal(at(vals(0.2, 0.8), { warnBelow: 15 }).state, "");
  assert.deepEqual(fills(at(vals(0.5, 0.4), { warnBelow: 45 })), ["bar", "warn"]);
  assert.deepEqual(fills(at(vals(0.2, 0.8), { warnBelow: 90 })), ["warn", "bar"], "past the range: the default");
  assert.deepEqual(fills(at(vals(0.2, 0.8), { warnBelow: "15" })), ["warn", "bar"], "not a number: the default");
  assert.equal(at({ values: {} }).state, "nd");
});

test("number options: a plain name in the formula names, a default in its range, refused otherwise", () => {
  const opt = (o) => ({ options: { lvl: o } });
  assert.equal(refusedAt(opt({ number: 70, min: 0, max: 60 })), "options.lvl.number");
  assert.equal(refusedAt(opt({ number: 5, min: 10, max: 10 })), "options.lvl.max");
  assert.equal(refusedAt(opt({ number: 5, min: 0, max: 10, step: 0 })), "options.lvl.step");
  assert.equal(refusedAt(opt({ number: 5, min: 0, max: 10, colour: "red" })), "options.lvl.colour");
  assert.equal(refusedAt(opt({ number: "5", min: 0, max: 10 })), "options.lvl.number");
  assert.equal(refusedAt({ options: { lvl: { number: 5, min: 0, max: 10 } }, binds: { lvl: { value: "ship.g_force" } } }), "binds.lvl");
  assert.equal(refusedAt({ options: { W: { number: 5, min: 0, max: 10 } } }), "options.W");
  for (const name of ["_lvl", "app_level"]) assert.equal(refusedAt({ options: { [name]: { number: 5, min: 0, max: 10 } } }), `options.${name}`, "the board's rule for a name");
  assert.equal(refusedAt({ options: { orientation: { number: 5, min: 0, max: 10 } } }), "options.orientation");
});

test("g-force: the peak mark holds the highest load for 10 seconds, then follows the load down", () => {
  const w = load("g-force-peak");
  const inst = E.instance(w);
  const g = (x) => ({ values: { "ship.g_force": { text: `${x} g`, tone: "ok" } } });
  const peakText = (f) => f.layers[2].text;
  let f;
  for (const [t, x] of [[0, 2], [1, 7.4], [2, 3], [5, -4]]) f = E.frame(inst, { vals: g(x), layout: lay(5, 2), t });
  assert.equal(peakText(f), "PEAK 7.4 g");
  assert.equal(f.moving, true, "a held peak keeps the widget drawing until it comes down");
  f = E.frame(inst, { vals: g(-4), layout: lay(5, 2), t: 11.5 });
  assert.equal(peakText(f), "PEAK 4.0 g", "past 10 s the 7.4 is gone; -4 g is a 4 g load");
  f = E.frame(inst, { vals: g(1), layout: lay(5, 2), t: 30 });
  assert.equal(peakText(f), "PEAK 1.0 g");
  assert.equal(f.moving, false);
  f = E.frame(inst, { vals: {}, layout: lay(5, 2), t: 31 });
  assert.equal(f.state, "nd");
  assert.ok(!peakText(f), "missing starts the peak again");
});

test("peak is a clock function: refused where a press area reads it", () => {
  assert.equal(refusedAt({ binds: { g: { value: "ship.g_force" } }, press: [{ id: "p", x: "peak(g, 5)", y: 0, w: 10, h: 10, send: { action: "v_atc_request" } }] }), "press[0].x");
});
