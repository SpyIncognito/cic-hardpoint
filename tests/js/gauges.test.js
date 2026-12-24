// The dashboard gauges' logic (pages/gauges.js): bands, the dial past its scale and in quantum
// travel, and the compass card through north.
const test = require("node:test");
const assert = require("node:assert/strict");
const G = require("./catalog-scales.js");

test("health takes the library's bands and has no number while the game sends none", () => {
  assert.equal(G.tone("actor.health", 86), "ok");
  assert.equal(G.tone("actor.health", 40), "warn");
  assert.equal(G.tone("actor.health", 10), "bad");
  assert.equal(G.tone("actor.health", undefined), "unknown");
  assert.equal(G.fraction("actor.health", 50), 0.5);
});

test("G within the game's limit: caution from 80 % of it, alarm at it, the limit shown", () => {
  assert.deepEqual([2.4, 8, 9.5].map((x) => G.dial("ship.g_force", x, { limit: 9.5 }).tone), ["ok", "warn", "bad"]);
  const d = G.dial("ship.g_force", 2.39, { limit: 9.5 });
  assert.equal(d.text, "2.4");
  assert.equal(d.limit, 9.5);
});

test("a G spike past the scale pins the needle, reads as over, and alarms outside quantum travel", () => {
  // From a real flight (19 Dec): g_meter.current 203.94 with max 211.46, at a jump.
  const d = G.dial("ship.g_force", 203.94, { limit: 211.46, quantum: false });
  assert.equal(d.f, 1);
  assert.equal(d.over, true);
  assert.equal(d.text, ">12");
  assert.equal(d.tone, "bad");
  // A limit off the scale is not the game's real limit: the fixed bands stand.
  assert.equal(d.limit, undefined);
  assert.deepEqual(d.bands.bad, [[9, 12]]);
});

test("the same spike during quantum travel raises no alarm", () => {
  const d = G.dial("ship.g_force", 203.94, { limit: 211.46, quantum: G.quantumActive("TRAVELING") });
  assert.equal(d.f, 1);
  assert.equal(d.text, ">12");
  assert.equal(d.tone, "ok");
  assert.equal(G.dial("ship.g_force", undefined, { quantum: true }).tone, "unknown");
});

test("quantum travel is active while the drive's state is known and not OFF", () => {
  assert.deepEqual(["TRAVELING", "ALIGNING", "READY", "COOLDOWN", "OFF", "—", undefined].map(G.quantumActive), [true, true, true, true, false, false, false]);
});

test("G under the scale and pressure keep their own reading", () => {
  const under = G.dial("ship.g_force", -5);
  assert.equal(under.f, 0);
  assert.equal(under.text, "<-3");
  const p = G.dial("actor.pressure", 1);
  assert.equal(p.text, "1.00");
  assert.equal(p.unit, "atm");
  assert.equal(p.tone, "ok");
  assert.equal(G.dial("actor.pressure", 0.3).tone, "bad");
});

test("the compass card turns the short way through north, both ways", () => {
  assert.equal(G.turn(undefined, 359), 359);
  assert.equal(G.turn(359, 1), 361);
  assert.equal(G.turn(361, 358), 358);
  assert.equal(G.turn(5, 355), -5);
  assert.equal(G.turn(720 + 10, 20), 740);
  // A run from 350 through 0 to 10 never steps by more than the change itself.
  let a;
  const steps = [350, 355, 359, 0, 3, 10].map((h) => (a = G.turn(a, h)));
  assert.deepEqual(steps, [350, 355, 359, 360, 363, 370]);
  assert.equal(G.turn(42, undefined), 42);
});

test("a heading reads as three digits, 000 to 359", () => {
  assert.deepEqual([0, 7.4, 247, 359.6, 360, undefined].map(G.headingText), ["000", "007", "247", "000", "000", "---"]);
});

test("a reading gets one dimmed zero before a short number, none when its digit is already 0", () => {
  assert.equal(G.leadPad("195 m/s"), "0");
  assert.equal(G.leadPad("2.3"), "0");
  assert.equal(G.leadPad("0.00"), "");
  assert.equal(G.leadPad("0"), "");
  assert.equal(G.leadPad("0 m/s"), "");
  assert.equal(G.leadPad("1240 m"), "");
  assert.equal(G.leadPad("88%"), "");
  assert.equal(G.leadPad("—"), "");
  assert.equal(G.leadPad("-4"), "");
});

test("the altitude gets one dimmed zero under five digits, none at exactly zero", () => {
  assert.equal(G.altPad(30), "0");
  assert.equal(G.altPad(-30), "0");
  assert.equal(G.altPad(9999), "0");
  assert.equal(G.altPad(10000), "");
  assert.equal(G.altPad(0), "");
  assert.equal(G.altPad(0.4), "");
  assert.equal(G.altPad(undefined), "");
});

test("the altitude is sized for at least four digits, wider only for the digits it shows", () => {
  assert.equal(G.altWidth(30, true), 4);
  assert.equal(G.altWidth(0, true), 4);
  assert.equal(G.altWidth(undefined, true), 4);
  assert.equal(G.altWidth(999, true), 4);
  assert.equal(G.altWidth(3185, false), 5);
  assert.equal(G.altWidth(3185, true), 5.5);
  assert.equal(G.altWidth(12500, true), 5.5);
  assert.equal(G.altWidth(-30, true), 4);
  assert.equal(G.altWidth(-3185, false), 6);
  assert.equal(G.altWidth(1761, true, 1), 6);
  assert.equal(G.altWidth(12500, true, 1), 6);
});

test("a round lamp keeps its words readable: on a big face, beside a small one, or the label alone", () => {
  // 72 and 64 px cells, one cell high: label and NO DATA on the face.
  assert.equal(G.roundWords(210, 66), "inside");
  assert.equal(G.roundWords(186, 58), "inside");
  // 48 px cells, three wide and one high: the face is the light, the words beside it.
  assert.equal(G.roundWords(138, 42), "beside");
  // One cell square at 48 px: no room beside, the label alone.
  assert.equal(G.roundWords(42, 42), "small");
});
