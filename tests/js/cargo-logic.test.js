// The Cargo and Map tabs' page logic (pages/tabs/cargo-logic.js): the ghost's support rule, the
// marks, the order after ROUTE, the share hint, the card sizes, the search and the route groups.
const test = require("node:test");
const assert = require("node:assert/strict");
const L = require("../../pages/tabs/cargo-logic.js");

// The Golem OX's one grid: 4 across, 2 high, 8 deep, boxes up to 32 SCU.
const grid = { id: "external", label: "External grid", cells: { w: 4, h: 2, d: 8 }, max_box_scu: 32, blocked: [] };
const box = (id, size, x, y, z, ex) => ({ id, size, grid: "external", cell: { x, y, z }, extent: ex });
const plan = (boxes) => ({ grids: [grid], boxes, queue: [] });

const item = (over) => Object.assign({ id: 0, commodity: "Distilled Spirits", total: 24, done: 0, delivered: false, recorded: 0, aboard: false }, over);
const entry = (over) => Object.assign({ id: "e1", letter: "A", state: "open", items: [item()], steps: [], atFirstDrop: false, shareDismissed: false, largestBox: null }, over);

test("orientations lie flat first and never stand taller than the grid", () => {
  assert.deepEqual(L.orientations(2, 2).map((e) => [e.x, e.y, e.z]), [[2, 1, 1], [1, 2, 1], [1, 1, 2]]);
  assert.ok(L.orientations(32, 2).every((e) => e.z <= 2));
  assert.equal(L.orientationLabel({ x: 1, y: 2, z: 1 }), "2 x 1 x 1, lying");
});

test("the ghost follows the support rule", () => {
  const two = { x: 2, y: 1, z: 1 };
  assert.equal(L.checkPlacement(plan([]), grid, 0, 0, two, 2).ok, true);
  assert.equal(L.checkPlacement(plan([]), grid, 3, 0, two, 2).code, "outside");
  // Half on a box, half on the floor: an overhang.
  const one = [box(1, 1, 0, 0, 0, { x: 1, y: 1, z: 1 })];
  assert.equal(L.checkPlacement(plan(one), grid, 0, 0, two, 2).code, "overhang");
  // On top of a box: level 1; a second layer would be too tall.
  const flat = [box(1, 2, 0, 0, 0, two)];
  const up = L.checkPlacement(plan(flat), grid, 0, 0, two, 2);
  assert.deepEqual([up.ok, up.z], [true, 1]);
  assert.equal(L.checkPlacement(plan([...flat, box(2, 2, 0, 0, 1, two)]), grid, 0, 0, two, 2).code, "tall");
  assert.equal(L.checkPlacement(plan([]), { ...grid, max_box_scu: 8 }, 0, 0, { x: 2, y: 4, z: 2 }, 16).code, "size");
  // A blocked cell holds the column up like a box.
  const blocked = { ...grid, blocked: [[0, 0, 0]] };
  assert.equal(L.checkPlacement(plan([]), blocked, 0, 0, { x: 1, y: 1, z: 1 }, 1).z, 1);
  assert.equal(L.columnHeight(plan(flat), grid, 1, 0), 1);
});

test("the record mark: nothing until boxes are recorded, then match, short or over", () => {
  assert.equal(L.recordMark(entry()), null);
  assert.equal(L.recordMark(entry({ items: [item({ recorded: 24 })] })).cls, "ok");
  assert.equal(L.recordMark(entry({ items: [item({ recorded: 12 })] })).cls, "short");
  assert.equal(L.recordMark(entry({ items: [item({ recorded: 12 }), item({ id: 1, recorded: 30, total: 12 })] })).cls, "over");
  assert.equal(L.amountCheck(item({ recorded: 20 })).text, "20 of 24 SCU, 4 short");
  assert.equal(L.amountCheck(item({ recorded: 2, total: null })).cls, "ok");
});

test("delivered over needed, and the next step only", () => {
  const e = entry({ items: [item({ done: 6 }), item({ id: 1, total: 12, delivered: true })], steps: [2, 5] });
  assert.equal(L.delivered(e), 18);
  assert.equal(L.needed(e), 36);
  assert.equal(L.stepsText(e), "next step 2");
  assert.equal(L.stepsText(entry({ state: "done", steps: [2] })), "");
});

test("after ROUTE the order follows each contract's next stop; letters stay", () => {
  const list = [entry({ id: "a", letter: "A", steps: [4] }), entry({ id: "b", letter: "B", steps: [1, 6] }), entry({ id: "c", letter: "C", state: "done" })];
  assert.deepEqual(L.orderEntries(list, false).map((e) => e.letter), ["A", "B", "C"]);
  assert.deepEqual(L.orderEntries(list, true).map((e) => e.letter), ["B", "A", "C"]);
});

test("the share hint: event mode, first drop-off, all boxes aboard; late once a drop is in", () => {
  const aboard = [item({ recorded: 24, aboard: true })];
  assert.equal(L.shareState(entry({ items: aboard, atFirstDrop: true }), false), null, "event mode only");
  assert.equal(L.shareState(entry({ items: aboard, atFirstDrop: true }), true), "now");
  assert.equal(L.shareState(entry({ items: aboard, atFirstDrop: false }), true), null);
  assert.equal(L.shareState(entry({ items: [item({ recorded: 24, aboard: false })], atFirstDrop: true }), true), null, "boxes still queued");
  assert.equal(L.shareState(entry({ items: [item()], atFirstDrop: true }), true), null, "no boxes recorded: no hint");
  assert.equal(L.shareState(entry({ items: [item({ recorded: 24, aboard: true, done: 6 })], atFirstDrop: true }), true), "late");
  assert.equal(L.shareState(entry({ items: aboard, atFirstDrop: true, shareDismissed: true }), true), null);
});

test("card sizes: up to the contract's largest box, 8 when not known, plus any recorded", () => {
  assert.deepEqual(L.cardSizes(entry(), []), [1, 2, 4, 8]);
  assert.deepEqual(L.cardSizes(entry({ largestBox: 4 }), []), [1, 2, 4]);
  assert.deepEqual(L.cardSizes(entry({ largestBox: 4 }), [16]), [1, 2, 4, 16]);
});

test("place provenance in the mockup's words", () => {
  assert.deepEqual(L.placeState({ source: "title" }), { cls: "sug", text: "from title", confirm: true });
  assert.equal(L.placeState({ source: "corrected", was: "Levski" }).text, "corrected · was Levski");
  assert.equal(L.placeState({ source: "confirmed" }).text, "✓ confirmed");
  assert.equal(L.placeState({ source: "game" }).text, "from the game");
  assert.equal(L.placeState({ source: "typed" }).text, "typed in");
});

test("the place search matches the description, names first, a few at most", () => {
  const list = [
    { id: "a", name: "Port Tressler", desc: "Port Tressler above microTech" },
    { id: "b", name: "NB Int. Spaceport", desc: "NB Int. Spaceport on microTech" },
    { id: "c", name: "Tressler Annex", desc: "Tressler Annex on Calliope" },
  ];
  assert.deepEqual(L.searchPlaces(list, "tress").map((p) => p.id), ["c", "a"]);
  assert.deepEqual(L.searchPlaces(list, "microtech").map((p) => p.id), ["a", "b"]);
  assert.deepEqual(L.searchPlaces(list, "  "), []);
});

test("box tags: commodity initials and a place's first letters", () => {
  assert.equal(L.materialShort("Distilled Spirits"), "DS");
  assert.equal(L.materialShort("Audio-Visual Equipment"), "AVE");
  assert.equal(L.materialShort("Tungsten"), "TUN");
  assert.equal(L.placeShort("NB Int. Spaceport"), "NBI");
});

test("route steps group by system and planet with the gateway between", () => {
  const steps = [
    { n: 1, kind: "pickup", here: true, place: "nyx.levski", name: "Levski", system: "nyx", systemName: "Nyx", group: { id: "nyx.delamar", name: "Levski", kind: "landing_zone" }, scu: 24 },
    { n: 2, kind: "gateway", place: "nyx.stanton-gateway", name: "Stanton Gateway", system: "nyx", systemName: "Nyx", toName: "Nyx Gateway", scu: 0 },
    { n: 3, kind: "pickup", here: false, place: "stanton.port-tressler", name: "Port Tressler", system: "stanton", systemName: "Stanton", group: { id: "stanton.microtech", name: "microTech", kind: "planet" }, scu: 18 },
    { n: 4, kind: "drop", place: "stanton.microtech.nb-int-spaceport", name: "NB Int. Spaceport", system: "stanton", systemName: "Stanton", group: { id: "stanton.microtech", name: "microTech", kind: "planet" }, scu: 42 },
  ];
  assert.deepEqual(L.groupSteps(steps).map((r) => r.kind), ["system", "group", "step", "gate", "system", "group", "step", "step"]);
  assert.equal(L.stepTitle(steps[0]), "Pickup here: Levski 24 SCU");
  assert.equal(L.stepTitle(steps[1]), "Stanton Gateway (Nyx) to Nyx Gateway");
  assert.equal(L.stepTitle(steps[2]), "Pickup at another location: Port Tressler 18 SCU");
  assert.equal(L.stepTitle(steps[3]), "Deliver at NB Int. Spaceport 42 SCU");
});

test("the route line bends round a name plate in its way and keeps a clear bend as it is", () => {
  // microTech above Hurston, its stop names stacked on a plate between them.
  const top = [565, 225], bottom = [557, 423];
  const plate = { x: 480, y: 255, width: 170, height: 50 };
  const straight = [(top[0] + bottom[0]) / 2, (top[1] + bottom[1]) / 2];
  assert.ok(L.curveHits(top, straight, bottom, [plate], 4));
  const area = { x: 0, y: 0, width: 1000, height: 760 };
  const bend = L.clearBend(top, bottom, straight, [plate], area);
  assert.ok(bend);
  assert.ok(!L.curveHits(top, bend, bottom, [plate], 4));
  const clear = [1200, 200];
  assert.ok(!L.curveHits(top, clear, bottom, [plate], 4));
  assert.deepEqual(L.clearBend(top, bottom, clear, [plate], area), clear);
});

test("a route leg no bend can clear is reported, so the page draws it over the plates", () => {
  const a = [100, 100], b = [300, 100];
  const wall = { x: 0, y: 0, width: 400, height: 2000 };
  assert.equal(L.clearBend(a, b, [200, 100], [wall], { x: 0, y: 0, width: 400, height: 400 }), null);
});

test("a share CIC refused says why, in plain words, for each reason", () => {
  assert.equal(L.shareRefused("boardFull"), "Not shared: CIC board is full");
  assert.equal(L.shareRefused("shareLimit"), "Not shared: share limit reached (8 per player)");
  assert.equal(L.shareRefused("other"), "Not shared: CIC refused it");
  assert.equal(L.shareRefused("somethingNewer"), "Not shared: CIC refused it");
});
