// The port lock switch and ATC buttons' logic (pages/controls.js): explicit actions, a light that
// only says what was sent, and nothing sent by the logic itself.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const C = require("../../pages/controls.js");

const push = (sent) => ({ type: "ports", sent });

test("lock and unlock send the explicit actions, unlock only after the hold", () => {
  assert.deepEqual(C.portPress("lock"), { action: "v_lock_all_ports", hold: false });
  assert.deepEqual(C.portPress("unlock"), { action: "v_unlock_all_ports", hold: true });
  assert.equal(C.portPress("toggle"), null);
  const actions = Object.values(C.PORTS).map((p) => p.action);
  assert.ok(!actions.includes("v_toggle_all_portlocks"));
});

test("the port light shows the service's pushed last command: empty before one, then armed", () => {
  assert.deepEqual(C.portLight(C.pushedSent(push(null))), { m: "off", word: "" });
  assert.deepEqual(C.portLight(C.pushedSent(push("v_lock_all_ports"))), { m: "arm", word: "LOCKED" });
  assert.deepEqual(C.portLight(C.pushedSent(push("v_unlock_all_ports"))), { m: "arm", word: "UNLOCKED" });
});

test("the port light never takes the confirmed On style", () => {
  for (const last of [undefined, "LOCKED", "UNLOCKED"]) assert.notEqual(C.portLight(last).m, "on");
});

test("a push with no or an unknown port command leaves the light empty", () => {
  for (const p of [undefined, {}, push(undefined), push("v_toggle_all_portlocks"), push("v_atc_request")]) {
    assert.equal(C.pushedSent(p), undefined);
  }
});

test("an ATC button says request sent for a moment, and never an answer", () => {
  assert.equal(C.showsSent(undefined, 1000), false);
  assert.equal(C.showsSent(1000, 1000), true);
  assert.equal(C.showsSent(1000, 1000 + C.SENT_MS - 1), true);
  assert.equal(C.showsSent(1000, 1000 + C.SENT_MS), false);
  assert.deepEqual([C.atcWord(false), C.atcWord(true)], ["REQUEST", "REQUEST SENT"]);
  for (const w of [C.atcWord(false), C.atcWord(true)]) assert.doesNotMatch(w, /GRANTED|CLEARED|DENIED/);
  assert.deepEqual(Object.keys(C.ATC), ["v_atc_request", "v_atc_loading_area_request", "v_toggle_docking_request"]);
});

test("nothing in the logic sends an action by itself", () => {
  // Every export is data or a pure function: calling each starts no timer. The service test
  // a_dashboard_with_ports_and_atc_buttons_sends_nothing_until_pressed covers the page's socket.
  const timers = [setTimeout, setInterval];
  let started = 0;
  global.setTimeout = () => { started++; };
  global.setInterval = () => { started++; };
  try {
    C.portPress("lock"); C.portPress("unlock"); C.pushedSent(push("v_lock_all_ports"));
    C.portLight("LOCKED"); C.showsSent(0, 10); C.atcWord(true);
  } finally {
    [global.setTimeout, global.setInterval] = timers;
  }
  assert.equal(started, 0);
});

// An action button's label: the user's own, else the game's name from the catalog, else the action
// name made readable with a capital first letter.
const gameActions = [
  { name: "v_master_mode_cycle", label: "Cycle Master Mode (Short Press)" },
  { name: "v_toggle_landing_system", label: "Toggle landing system" },
];

test("an action's default label is the game's own name from the catalog", () => {
  assert.equal(C.actionLabel(undefined, "v_master_mode_cycle", gameActions), "Cycle Master Mode (Short Press)");
});

test("without a catalog name the action name is made readable, capital first", () => {
  assert.equal(C.actionLabel("", "v_toggle_landing_system", []), "Toggle landing system");
  assert.equal(C.actionLabel(undefined, "v_toggle_landing_system", null), "Toggle landing system");
  assert.equal(C.readableAction("toggleEquipHelmet"), "Toggle equip helmet");
  assert.equal(C.readableAction("v_atc_request"), "Atc request");
});

test("the user's own label always wins", () => {
  assert.equal(C.actionLabel("Gear", "v_toggle_landing_system", gameActions), "Gear");
  assert.equal(C.actionLabel("HUD", "v_master_mode_cycle", gameActions), "HUD");
  assert.equal(C.actionLabel("Mode", "v_not_listed", []), "Mode");
});

test("the Add widget picker shows an action by its button's label and still finds it by its raw name", () => {
  const named = C.actionPick({ name: "v_master_mode_cycle", label: "Cycle Master Mode (Short Press)" });
  assert.equal(named.text, "Cycle Master Mode (Short Press)");
  assert.ok(named.search.includes("v_master_mode_cycle"));
  assert.ok(named.search.includes("cycle master mode"));
  const plain = C.actionPick({ name: "v_lock_all_ports" });
  assert.equal(plain.text, "Lock all ports");
  assert.ok(plain.search.includes("v_lock_all_ports"));
  assert.ok(!/_/.test(plain.text));
  // A catalog name over a raw one: the words the raw name read as still find it.
  const renamed = C.actionPick({ name: "foip_cyclechannel", label: "FOIP: cycle channel" });
  assert.equal(renamed.text, "FOIP: cycle channel");
  assert.ok(renamed.search.includes("foip cyclechannel"));
});

test("every shipped action label is plain words, and none stands in for a game name", () => {
  const dir = path.join(__dirname, "../../crates/sc-core/src/engine");
  const file = require("./shipped-catalog.js");
  const names = new Set(JSON.parse(fs.readFileSync(path.join(dir, "action_names.json"), "utf8")).names.map((n) => n.action));
  for (const a of file.actions.filter((x) => x.label)) {
    assert.ok(!/_/.test(a.label) && a.label.trim() === a.label && a.label.length <= 40, a.name);
    assert.ok(!names.has(a.name), `${a.name} has a game name`);
  }
  for (const raw of ["v_flightready", "foip_cyclechannel", "v_ifcs_gravity_compensation_toggle", "v_mining_use_consumable1"]) {
    assert.ok(file.actions.find((a) => a.name === raw).label, raw);
  }
});

test("the picker's kind column names an action's category in words, never its raw id", () => {
  const names = JSON.parse(fs.readFileSync(path.join(__dirname, "../../crates/sc-core/src/groups.json"), "utf8")).categories;
  assert.equal(C.categoryName("seat_general", names), "Seat");
  assert.equal(C.categoryName("spaceship_power", names), "Power");
  assert.equal(C.categoryName("vehicle_new_thing", names), "Vehicle new thing");
  assert.equal(C.categoryName("seat_general"), "Seat general");
  for (const id of new Set(require("./shipped-catalog.js").actions.map((a) => a.category))) assert.ok(!/_/.test(C.categoryName(id, names)), id);
  assert.ok(C.actionPick({ name: "v_lock_all_ports", category: "seat_general" }).search.includes("seat_general"));
});
