// The widget library's looks (pages/looks-library.js): spikes clamp to the scale, absent values
// read as no data, and the picker uses the library's names.
const test = require("node:test");
const assert = require("node:assert/strict");
require("./catalog-scales.js");
const L = require("../../pages/looks-library.js");

const DASH = "—";
const num = (text, extra = {}) => ({ text, tone: "info", ...extra });
const vals = (values = {}, more = {}) => ({ link: "live", inShip: true, values, toggles: {}, shieldFaces: [], weapons: null, config: [], ...more });

test("body temperature: a spike pins the column and alarms, absent reads no data", () => {
  const hot = L.column(vals({ "actor.body_temperature": num("80.0 °C") }));
  assert.deepEqual([hot.f, hot.tone, hot.text, hot.over], [1, "bad", ">42", true]);
  const cold = L.column(vals({ "actor.body_temperature": num("-5 °C") }));
  assert.deepEqual([cold.f, cold.tone, cold.text], [0, "bad", "<32"]);
  assert.equal(L.column(vals({ "actor.body_temperature": num("36.6 °C") })).tone, "ok");
  assert.equal(L.column(vals({ "actor.body_temperature": num("38.2 °C") })).tone, "warn");
  for (const v of [vals(), vals({ "actor.body_temperature": { text: DASH, tone: "unknown" } }), null]) {
    const g = L.column(v);
    assert.deepEqual([g.known, g.tone, g.f], [false, "unknown", 0]);
  }
});

test("pulse: the drawn rate is held to the scale, so a spike cannot crowd the beats; no rate draws no beats", () => {
  const spike = L.pulse(vals({ "actor.heart_rate": num("900 bpm") }));
  assert.equal(spike.gap, 60 / 200);
  assert.deepEqual([spike.tone, spike.text], ["bad", ">200"]);
  assert.equal(L.pulse(vals({ "actor.heart_rate": num("72.4 bpm") })).gap, 60 / 72.4);
  assert.equal(L.pulse(vals({ "actor.heart_rate": num("0 bpm") })).gap, undefined);
  const none = L.pulse(vals());
  assert.deepEqual([none.gap, none.tone, none.known], [undefined, "unknown", false]);
  // The phase carries on when the rate changes: beats already laid stay where they were.
  const a = [...L.beatsUntil("t", 10, 1, 4)];
  const b = L.beatsUntil("t", 10.5, 0.5, 4);
  assert.ok(a.filter((s) => s > 10.5 - 4 - 0.58).every((s) => b.includes(s)));
  assert.ok(b.length > a.length - 1);
});

test("compass tape: never 179 degrees or more, and no marks without a heading", () => {
  for (const half of [100, 400, 2000]) assert.ok(L.tapeGeometry(half, 72).D < 89.6);
  assert.deepEqual(L.tapeMarks(undefined, 300, 72), []);
  const marks = L.tapeMarks(359, 300, 72);
  assert.ok(marks.some((m) => m.word === "N"));
  assert.ok(marks.every((m) => m.op > 0 && m.op <= 1));
});

test("atmosphere and gravity tiles: NO AIR alarms, thin air cautions, absent is no data", () => {
  const air = (on, press = "1.00 atm", ext = "21 °C") => L.atmosphere(vals({ "actor.breathable": num(on ? "BREATHABLE" : "NOT BREATHABLE", { on }), "actor.pressure": num(press), "actor.external_temperature": num(ext) }));
  assert.equal(air(true).word, "AIR OK");
  assert.equal(air(true).m, "on");
  assert.deepEqual([air(false).word, air(false).m], ["NO AIR", "bad"]);
  assert.deepEqual([air(true, "0.62 atm").word, air(true, "0.62 atm").m], ["THIN AIR", "warn"]);
  assert.equal(air(true, "1.00 atm", "-60 °C").m, "warn");
  assert.equal(L.atmosphere(vals()).m, "nd");
  assert.deepEqual(L.gravity(vals({ "actor.gravity": num("9.81 g") })), { m: "bad", word: ">3 G", sub: "LOCAL" });
  assert.equal(L.gravity(vals({ "actor.gravity": num("1.00 g") })).m, "off");
  assert.equal(L.gravity(vals()).m, "nd");
});

test("gear tile and doors: states from the toggles, landed only with the gear down, absent is no data", () => {
  const gear = (t, landed) => L.gearTile(vals({ "ship.landed": num(landed ? "YES" : "NO", { on: landed }) }, { toggles: { gear: t } }));
  assert.deepEqual([gear({ on: true }, true).word, gear({ on: true }, true).landed], ["LANDED", true]);
  assert.equal(gear({ on: true }, false).word, "DOWN");
  assert.equal(gear({ on: false }, true).word, "UP");
  assert.equal(gear({ movingTo: true }, false).m, "arm");
  assert.equal(L.gearTile(vals()).m, "nd");
  assert.deepEqual(L.doors(vals({ "ship.doors": num("OPEN") }, { toggles: { door_locks: { on: false } } })), { open: "OPEN", lock: "UNLOCKED" });
  assert.deepEqual(L.doors(vals({ "ship.doors": { text: DASH, tone: "unknown" } })), { open: undefined, lock: undefined });
});

test("status tiles: each setting on or off, annunciators by lamp, inverted coupled, absent no data", () => {
  const t = L.tiles(vals({ "flight.cruise": num("ON", { on: true }), "caution.pwr": num("WARNING", { lamp: "major-flash" }) }, { toggles: { decoupled: { on: false }, esp: { on: true } } }));
  const by = Object.fromEntries(t.map((x) => [`${x.caution ? "c" : "s"}:${x.word}`, x.m]));
  assert.equal(by["s:COUPLED"], "on");
  assert.equal(by["s:ESP"], "on");
  assert.equal(by["s:CRUISE"], "on");
  assert.equal(by["c:PWR"], "bad");
  assert.equal(by["s:LIMITER"], "nd");
  assert.ok(L.tiles(null).every((x) => x.m === "nd"));
});

test("shields: faces past full or below empty clamp, absent faces and total read no data", () => {
  const s = L.shields(vals({ "ship.shields": num("140%", { fraction: 1.4 }) }, { shieldFaces: [{ fraction: 1.7 }, { fraction: -0.2 }, { fraction: 0.4 }, { text: DASH }] }));
  assert.equal(s.total, 1);
  assert.deepEqual(s.faces.map((f) => f.f), [1, 0, 0.4, undefined]);
  assert.deepEqual(s.faces.map((f) => f.tone), ["ok", "bad", "warn", "unknown"]);
  assert.ok(s.named);
  const none = L.shields(vals());
  assert.deepEqual([none.total, none.text, none.faces.length], [undefined, "--", 0]);
});

test("countermeasures: a count at 2 or fewer cautions, no weapons section is no data", () => {
  const v = vals({}, { weapons: { preset: "", rows: [], countermeasures: [{ type: "DECOY", amount: 2 }, { type: "NOISE", amount: 9 }] } });
  assert.deepEqual(L.counter(v, "DECOY"), { text: "2", tone: "warn" });
  assert.deepEqual(L.counter(v, "NOISE"), { text: "9", tone: "ok" });
  assert.deepEqual(L.counter(vals(), "DECOY"), { text: "--", tone: "unknown" });
});

test("power pips: never a set pip, since the game sends only on and off", () => {
  const p = L.power(vals({ "power.powerplants": num("ON", { on: true }) }, { toggles: { "power.weapons": { on: false } } }));
  assert.equal(p.length, 9);
  assert.ok(p.every((x) => x.pips === 0 && x.of > 0));
  assert.equal(p.find((x) => x.name === "PLNT").on, true);
  assert.equal(p.find((x) => x.name === "WPN").on, false);
  assert.equal(p.find((x) => x.name === "LIFE").on, undefined);
});

test("boost: reserves clamp, critical alarms, output only while engaged, absent is no data", () => {
  const b = (res, extra = {}) => L.boost(vals({ "ship.boost_reserves": num("x", { fraction: res }), ...extra }));
  assert.deepEqual([b(1.6).f, b(1.6).text], [1, "100%"]);
  assert.equal(b(-1).f, 0);
  assert.equal(b(0.2).tone, "warn");
  assert.equal(b(0.9, { "ship.boost_critical": num("YES", { on: true }) }).word, "CRITICAL");
  assert.equal(b(0.9, { "ship.boost_output": num("x", { fraction: 0.5 }) }).out, undefined);
  assert.equal(b(0.9, { "ship.boost_engaged": num("YES", { on: true }), "ship.boost_output": num("x", { fraction: 3 }) }).out, 1);
  assert.equal(L.boost(vals()).known, false);
});

test("session, body and zones: dashes for what the game does not send", () => {
  assert.deepEqual(L.session(vals({ "ship.name": num("Drake Cutter"), "actor.seat": { text: DASH, tone: "unknown" } })).map((r) => r[1]), ["LIVE", "Drake Cutter", "--", "--", "--"]);
  assert.equal(L.session(null)[0][1], "--");
  const b = L.body(vals({ "actor.health": num("150%", { fraction: 1.5 }), "actor.heart_rate": num("400 bpm") }));
  assert.deepEqual(b.map((r) => r.text), ["100 %", ">200 BPM", "--"]);
  assert.deepEqual(L.zones(vals({ "location.armistice": num("ARMISTICE", { on: true }), "location.jurisdiction": num("Stanton") })), [{ word: "ARMISTICE", m: "on" }, { word: "STANTON", m: "off" }]);
  assert.deepEqual(L.zones(vals()), []);
});

test("the picker names each look as the library does, with its starting size", () => {
  const rows = L.palette();
  const name = (look, id) => rows.find((r) => r.look === look && (!id || r.bind.id === id));
  assert.deepEqual([name("column").text, name("column").extra], ["Body temperature", "Column"]);
  assert.deepEqual([name("dial", "actor.external_temperature").text, name("dial").extra], ["Outside temperature", "Scale dial"]);
  assert.deepEqual([name("combat").text, name("combat").extra], ["Shields", "Quadrants with combat corners"]);
  assert.deepEqual([name("state-tile", "actor.gravity").text, name("state-tile", "actor.breathable").text], ["Gravity", "Atmosphere"]);
  assert.deepEqual(name("tape").size, { w: 8, h: 2 });
  assert.ok(L.picks("trace", "actor.heart_rate") && !L.picks("dial", "ship.g_force"));
  assert.equal(L.lookName("state-tile", { bind: { id: "actor.gravity" } }), "State tile");
  assert.equal(L.lookName("number", { bind: { id: "ship.speed" } }), undefined);
  assert.equal(L.defaultLabel({ look: "dial", bind: { id: "actor.external_temperature" } }), "Outside temp");
  assert.equal(L.defaultLabel({ look: "dial", bind: { id: "ship.g_force" } }), undefined);
});

test("ring, boost and chips fill their panel rather than leave bands empty", () => {
  // The 6 x 6 ring at each cell: the arc takes the box's width or height, and stays inside both.
  for (const cell of [48, 64, 72]) {
    const W = 6 * cell, top = 26, bottom = 6 * cell - 9, pad = 9;
    const g = L.ringLayout(W, top, bottom, pad, 4);
    const tall = g.r * (1.06 + Math.SQRT1_2 + 0.06);
    assert.ok(g.cy - g.r * 1.06 >= top && g.cy + g.r * (Math.SQRT1_2 + 0.06) <= bottom + 0.01);
    assert.ok(g.cx + g.r * 1.06 <= W - pad + 0.01);
    assert.ok(tall >= (bottom - top) * 0.9 || 2.12 * g.r >= (W - 2 * pad) * 0.99);
    // The bars sit inside the ring, under the number, and span most of its inside.
    assert.ok(g.by > g.num && g.by + g.bh < g.cy + g.r * Math.SQRT1_2);
    assert.ok(g.span >= g.r);
  }
  // Boost: the bar takes the height under the word, up to a cell; the rest is shared above and below.
  const b = L.boostLayout(26, 183, 28, 64);
  assert.equal(b.bh, 64);
  assert.ok(Math.abs(b.wordTop - 28 - (183 - (b.by + b.bh + 2))) < 0.01);
  assert.equal(L.boostLayout(26, 80, 15, 64).bh, 25);
  // Chips share the width, each at least as wide as its word, and drop when no room is left.
  assert.deepEqual(L.chipWidths(["NO ARMISTICE"], 300, 6, () => 120), [300]);
  assert.deepEqual(L.chipWidths(["ARMISTICE", "A VERY LONG JURISDICTION"], 300, 6, (w) => (w.length > 10 ? 220 : 90)), [147, 147]);
  assert.deepEqual(L.chipWidths(["A", "B"], 300, 6, (w) => (w === "A" ? 250 : 90)), [250, 44]);
  assert.deepEqual(L.chipWidths(["A", "B"], 300, 6, (w) => (w === "A" ? 260 : 90)), [260]);
});

test("shield face letters draw at 14 px or not at all", () => {
  assert.ok(!L.faceMarkShown(L.FACE_MARK * 0.94));
  assert.ok(!L.faceMarkShown(13.9));
  assert.ok(L.faceMarkShown(L.FACE_MARK * 1.26));
});
