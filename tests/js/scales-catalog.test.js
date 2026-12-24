"use strict";
// The scales moved from pages/gauges.js into the catalog (now actions.json): every value that had a
// gauges.js entry reads the same tone, dial, arc bands, dial marks and scale bind at the same
// readings as before the catalog, whose readings are recorded in fixtures/scales-before-catalog.json by the
// same functions below run on the pages of that time.
const test = require("node:test");
const assert = require("node:assert/strict");
const G = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");
const BEFORE = require("./fixtures/scales-before-catalog.json");

const MOVED = ["ship.g_force", "actor.body_temperature", "actor.gravity", "actor.pressure", "actor.external_temperature"];
const r6 = (x) => Math.round(x * 1e6) / 1e6;
const lay = { W: 288, H: 216, cell: 72, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 }, mono: false, label: "" };
const texts = (f) => f.layers.flatMap((l) => (l.items ? l.items : [l])).filter((o) => o.on && o.text !== undefined).map((o) => o.text);

/** The dial's marks and the arc's bands as dash.html draws them, as fractions along the scale. */
function marks(id) {
  const s = G.SCALES[id];
  const step = s.step || (s.max - s.min) / 4;
  const ticks = [];
  for (let v = s.min; v <= s.max + 1e-9; v += step) ticks.push([v.toFixed(step < 1 ? 1 : 0), r6(G.fraction(id, v))]);
  const arc = [["warn", s.warn], ["bad", s.bad]].flatMap(([cls, list]) => (list || []).map(([lo, hi]) => [cls, r6(G.fraction(id, lo)), r6(G.fraction(id, Math.min(hi, s.max)))]));
  return { ticks, arc, unit: s.unit };
}

/** The engine's scale bind, and its tone and reading of each value. */
function engine(id, xs) {
  const c = E.compile({
    format: 1, id: "t", version: "1", name: "T", tip: "", size: { w: 4, h: 3 },
    binds: { s: { value: id, as: "scale" }, t: { value: id, as: "tone" }, v: { value: id } },
    layers: [
      { type: "text", repeat: { each: "s", as: "b" }, x: 0, y: 10, text: "b.tone + '|' + fmt(b.from, 4) + '|' + fmt(b.to, 4) + '|' + (known(b.step) ? fmt(b.step, 4) : '-') + '|' + fmt(b.d, 0) + '|' + b.unit" },
      { type: "text", x: 0, y: 30, text: "(known(t) ? t : '-') + '|' + (known(v) ? v : '-')" },
    ],
  });
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  const inst = E.instance(c.widget);
  const scale = texts(E.frame(inst, { vals: { values: {} }, layout: lay, t: 1 }));
  const reads = xs.map((x) => texts(E.frame(inst, { vals: { values: { [id]: { text: String(x), tone: "ok" } } }, layout: lay, t: 1 })).slice(-1)[0]);
  return { scale, reads };
}

function record(id, xs) {
  const dial = (x, o) => {
    const d = G.dial(id, x, o);
    return [d.tone, r6(d.f), d.text, d.over, d.under, d.limit === undefined ? null : d.limit];
  };
  const row = { xs, tone: xs.map((x) => G.tone(id, x)), dial: xs.map((x) => dial(x)), ...marks(id), engine: engine(id, xs) };
  if (id === "ship.g_force") {
    for (const [k, o] of [["limit9_5", { limit: 9.5 }], ["limit6", { limit: 6 }], ["limit20", { limit: 20 }], ["quantum", { quantum: true }]]) row[k] = xs.map((x) => dial(x, o));
  }
  return row;
}

test("every value gauges.js had a scale for is recorded, the five that had no catalog scale among them", () => {
  for (const id of MOVED) assert.ok(BEFORE[id], id);
  assert.equal(Object.keys(BEFORE).length, 13);
});

for (const id of Object.keys(BEFORE)) {
  test(`${id}: the same tone, dial, arc bands and marks from the catalog as from gauges.js before the catalog`, () => {
    assert.ok(G.SCALES[id], `${id} has a catalog scale`);
    assert.deepEqual(record(id, BEFORE[id].xs), BEFORE[id]);
  });
}

test("a scale without bands, the heading's, gives no tone or dial reading of its own", () => {
  assert.deepEqual({ ...G.SCALES["ship.heading"] }, { min: 0, max: 360, unit: "°", warn: [], bad: [] });
  assert.equal(G.gauged("ship.heading"), false);
  assert.equal(G.gauged("ship.g_force"), true);
});

test("before the service sends the scales, a value has none and the gauges still read", () => {
  const sent = Object.fromEntries(Object.entries(G.SCALES).map(([id, s]) => [id, { min: s.min, max: s.max, unit: s.unit, warning: s.warn, danger: s.bad, step: s.step, decimals: s.d }]));
  try {
    G.setScales(undefined);
    assert.equal(G.SCALES["ship.g_force"], undefined);
    assert.equal(G.tone("ship.g_force", 11), "ok");
    assert.equal(G.fraction("ship.g_force", 11), 0);
    assert.equal(G.dial("ship.g_force", 11).text, "11");
    assert.equal(G.dial("ship.g_force", undefined).tone, "unknown");
  } finally {
    G.setScales(sent);
  }
  assert.deepEqual(record("ship.g_force", BEFORE["ship.g_force"].xs), BEFORE["ship.g_force"]);
});
