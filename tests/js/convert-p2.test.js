"use strict";
// The p2 conversion: every look of the p2 widgets compiles against its widget's slot and draws its
// reading, and says no data without one.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
global.HP_GAUGES = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");

const WIDGETS = path.join(__dirname, "../../pages/widgets");
const read = (name) => JSON.parse(fs.readFileSync(path.join(WIDGETS, name), "utf8"));
const TYPES = read("types.json").definitions.types;
const SHARED = Object.assign({}, ...fs.readdirSync(WIDGETS).filter((f) => f.startsWith("looks-")).map((f) => read(f).definitions.looks));
const FILES = ["widget-operator-mode.json", "widget-transform.json", "widget-invoke-ping.json", "widget-g-force.json", "widget-heading.json", "widget-boost.json", "widget-fuel.json", "widget-quantum.json"];
const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 48: { label: 11, small: 12, value: 15, big: 22 } };

const OP = [["qtm", "QTM"], ["scan", "SCAN"], ["flt", "FLT"], ["gun", "GUN"]].map(([name, label]) => ({ name, label, settable: true, reported: true }));
const ONOFF = [{ name: "on", label: "ON", settable: true, reported: true }, { name: "off", label: "OFF", settable: true, reported: true }];
const SINGLE = {
  operator_mode: { type: "mode", label: "Operator mode", short: "OP", positions: OP },
  transform: { type: "switch", label: "Configuration (wings)", short: "CONFIG", positions: ONOFF },
  v_invoke_ping: { type: "action", label: "Invoke ping", short: "PING", word: "PING" },
  "ship.g_force": { type: "number", label: "G-force", short: "G", unit: "g", decimals: 1, min: -3, max: 12 },
  "ship.heading": { type: "number", label: "Heading", short: "HDG", unit: "°", decimals: 0, min: 0, max: 360 },
};
// A reading of each catalog id the p2 widgets show, as the service sends it.
const READING = {
  "ship.g_force": { text: "4.2", value: 4.2, tone: "ok" },
  "ship.heading": { text: "271", value: 271, tone: "ok" },
  "ship.boost_reserves": { text: "62%", value: 62, fraction: 0.62, tone: "ok" },
  "ship.boost_critical": { text: "NO", value: false, on: false },
  "ship.boost_engaged": { text: "YES", value: true, on: true },
  "ship.boost_output": { text: "40%", value: 40, fraction: 0.4 },
  "ship.hydrogen_fuel": { text: "62%", value: 62, fraction: 0.62 },
  "ship.quantum_fuel": { text: "18%", value: 18, fraction: 0.18, tone: "warn" },
  "quantum.destination": { text: "Port Tressler", value: "Port Tressler" },
  "quantum.state": { text: "TRAVELLING", value: "TRAVELLING" },
  "quantum.distance": { text: "1.2 Gm", value: "1.2 Gm" },
  "quantum.eta": { text: "75", value: 75 },
};
// The words that show each widget's reading drawn.
const SHOWS = {
  "ship.g_force": ["4.2"], "ship.heading": ["271"], "panel.boost": ["62%"], "panel.fuel": ["62%", "18%"], "panel.quantum": ["PORT TRESSLER", "18%"],
  operator_mode: ["QTM", "GUN"],
};

function slotOf(w) {
  if (!w.type.startsWith("panel:")) return { of: w.id, ...SINGLE[w.id] };
  const slots = {};
  for (const [name, t] of Object.entries(TYPES[w.type].slots)) slots[name] = { type: t.replace(/\?$/, ""), of: w.data[name] || "", label: name, short: name.toUpperCase(), optional: t.endsWith("?"), shareable: false };
  return { type: w.type, of: w.type, label: w.name, short: "P", slots };
}
function lookOf(child) {
  const { use, type, fill, press, options, size, name, ...own } = child;
  if (use) return { ...SHARED[use], ...(size ? { size } : {}) };
  return { ...own, ...(name ? { name } : {}), ...(size ? { size } : {}), ...(Array.isArray(press) ? { press } : {}) };
}
function texts(f) {
  const out = [];
  const walk = (o) => {
    if (!o || o.on === false || o.hidden) return;
    if (o.items) return o.items.forEach(walk);
    if (o.text !== undefined) out.push(String(o.text));
    if (o.key) out.push(...(o.key.words || []), o.key.label || "");
    (o.kids || []).forEach(walk);
  };
  f.layers.forEach(walk);
  return out;
}
function draw(look, slot, options, vals, cell = 72) {
  const r = E.compileLook(look, slot, options || {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const [w, h] = look.size;
  return E.frame(E.instance(r.widget), { vals, layout: { W: w * cell, H: h * cell, cell, pad: 9, fs: FS[cell], mono: false, label: "", options: options || {} }, t: 1 });
}
const live = (pos) => ({ values: { ...READING, "app.link": { on: true, value: true, text: "LIVE" } }, modes: { operator_mode: { position: pos, raw: pos === "gun" ? "COMBAT" : "QUANTUM_NAVIGATION" }, transform: { position: "on" } } });

for (const file of FILES) {
  const w = read(file).widget;
  test(`${w.name}: every look compiles and draws at both cell sizes`, () => {
    const slot = slotOf(w);
    const named = Object.entries(w.looks).filter(([k]) => k !== "*");
    assert.ok(named.length >= 1);
    for (const [as, child] of named) {
      const look = lookOf(child);
      for (const cell of [72, 48]) {
        const f = draw(look, slot, child.options, live("qtm"), cell);
        assert.equal(f.failed, undefined, `${as} at ${cell}: ${f.failed}`);
      }
    }
  });
}

test("each look that shows a reading draws it, and says no data without one", () => {
  for (const file of FILES) {
    const w = read(file).widget;
    const words = SHOWS[w.id];
    if (!words) continue;
    const slot = slotOf(w);
    for (const [as, child] of Object.entries(w.looks).filter(([k]) => k !== "*")) {
      if (/^set-|button$|^push/.test(as)) continue; // keys and pushes press; they show no reading
      const look = lookOf(child);
      const shown = texts(draw(look, slot, child.options, live("qtm"))).join(" | ");
      const want = w.id === "operator_mode" ? (as.includes("gun") ? [] : ["QTM"]) : as === "low-warn" ? ["62%", "18%"] : words;
      for (const word of want) assert.ok(shown.includes(word), `${w.id} ${as} shows ${word}: ${shown}`);
      if (w.id === "operator_mode" && as.includes("gun")) assert.ok(texts(draw(look, slot, child.options, live("gun"))).join(" ").includes("GUN"), `${as} under guns`);
      const none = draw(look, slot, child.options, { values: {}, modes: {} });
      if (!child.press) assert.equal(none.state, "nd", `${w.id} ${as} without a reading`);
    }
  }
});

test("the gun rockers light MSL only for missile mode, and never press it", () => {
  const w = read("widget-operator-mode.json").widget;
  for (const as of ["rocker-gun-msl", "rocker-gun-centre-msl"]) {
    const look = lookOf(w.looks[as]);
    assert.deepEqual(look.press.map((p) => [p.id, p.send]), [["gun", { set: "gun" }]], as);
    const at = (raw) => draw(look, slotOf(w), {}, { values: { "app.link": { on: true } }, modes: { operator_mode: { raw } } });
    const msl = texts(at("MISSILE")).join(" ");
    assert.ok(msl.includes("MSL"), `${as}: ${msl}`);
  }
});

test("the fuel low warning keeps its option and warns below it", () => {
  const w = read("widget-fuel.json").widget;
  const look = lookOf({ use: w.looks["low-warn"].use });
  assert.equal(look.options.warnBelow.number, 25);
  const slot = slotOf(w);
  assert.equal(draw(look, slot, {}, live("qtm")).state, "warn", "quantum at 18% is below 25");
  // A board saved with its own level keeps it (the retire row keeps the options).
  assert.equal(draw(look, slot, { warnBelow: 10 }, live("qtm")).state, "", "and above 10");
});

// A title too long for one line wraps to two; the rocker's frame starts under the second line and
// its rule, not over them (board-all-01: OPERATOR / MODE ran into the switch).
test("a rocker under a two-line title starts below the title's rule", () => {
  const w = read("widget-operator-mode.json").widget;
  for (const as of ["rocker-qtm-flt", "rocker-qtm-scan-flt", "rocker-gun-msl", "rocker-gun-centre-msl"]) {
    const look = lookOf(w.looks[as]);
    const options = w.looks[as].options || {};
    const r = E.compileLook(look, slotOf(w), options);
    assert.equal(r.errors, undefined, JSON.stringify(r.errors));
    for (const mono of [false, true]) {
      // A 2 x 3 tile on 48 px cells, inside its border.
      const f = E.frame(E.instance(r.widget), { vals: live("qtm"), layout: { W: 90, H: 138, cell: 48, pad: 6, fs: FS[48], mono, label: "Operator mode", options }, t: 1,
        // Drake's spaced mono, about three quarters of an em a letter.
        measureTitle: (t, size) => t.length * size * 0.76 });
      const title = f.layers[0], frame = f.layers[1];
      assert.ok(title.text2, `${as}${mono ? " mono" : ""}: the title wraps at 2 x 3 (${title.text})`);
      assert.ok(frame.a.y >= title.ruleY, `${as}${mono ? " mono" : ""}: frame at ${frame.a.y}, title rule at ${title.ruleY}`);
    }
  }
});

test("the boost meter says EMPTY at 0%, LOW under 15% and READY above, never READY in red", () => {
  const w = read("widget-boost.json").widget;
  const look = lookOf(w.looks[w.default]);
  const at = (pct, engaged = false) => texts(draw(look, slotOf(w), {}, { values: { ...READING,
    "ship.boost_reserves": { text: `${pct}%`, value: pct, fraction: pct / 100, tone: "ok" },
    "ship.boost_engaged": { text: engaged ? "YES" : "NO", value: engaged, on: engaged } } })).join(" ");
  assert.match(at(0), /EMPTY/);
  assert.doesNotMatch(at(0), /READY/);
  assert.match(at(10), /LOW/);
  assert.match(at(62), /READY/);
  assert.match(at(10, true), /ENGAGED/);
});
