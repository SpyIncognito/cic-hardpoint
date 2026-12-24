// The phone portal and the dashboard hold what the action's option says (decision J: needsHold
// and holdActions, the confirm group and any action a catalog file marks).
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const portal = fs.readFileSync(path.join(__dirname, "../../pages/portal.html"), "utf8");
const dash = fs.readFileSync(path.join(__dirname, "../../pages/dash.html"), "utf8");

test("the portal lists actions.json's actions and holds by their needsHold", () => {
  const line = /    const holds = \(a\) => [^\n]*\n/.exec(portal);
  assert.ok(line);
  const holds = new Function(`${line[0]} return holds;`)();
  assert.equal(holds({ needsHold: true }), true, "an action whose hold is set");
  assert.equal(holds({ needsHold: false }), false);
  assert.equal(holds({ confirm: true }), false, "the old confirm group is not read");
  // The list is catalog.actions (actions.json, the player's included), not the game's own list.
  assert.match(portal, /const pickable = \(\) => \(cat && Array\.isArray\(cat\.actions\) \? cat\.actions : \[\]\);/);
  assert.doesNotMatch(portal, /gameActions/);
  assert.match(portal, /\$\{holds\(a\)\n\s*\? `<button class="act hold"/);
  // The Sequences editor is gone (spec 4): sequences are widgets in JSON.
  assert.doesNotMatch(portal, /id="sequences"|new-seq|seq\.save|\b[ax]\.confirm\b/);
});

test("the dashboard's action pickers and bezel list mark a hold by the service's holdActions", () => {
  assert.equal((dash.match(/\ba\.confirm\b/g) || []).length, 0);
  assert.match(dash, /const isConfirm = \(name\) => Boolean\(meta && meta\.holds\.has\(name\)\);/);
  assert.match(dash, /holds: new Set\(Array\.isArray\(m\.holdActions\) \? m\.holdActions : m\.confirmGroup \|\| \[\]\)/);
});

test("a bezel button holds as the action it sends does, and its mapping carries no hold of its own", () => {
  const at = dash.indexOf("    function bezelHoldOf(m) {");
  assert.ok(at >= 0);
  const src = dash.slice(at, dash.indexOf("\n    }\n", at) + 6);
  const vals = { toggles: {
    door_locks: { click: { type: "set", toggle: "door_locks", to: "off" }, hold: "v_unlock_all_doors", holdTo: { off: "v_unlock_all_doors" } },
    lights: { click: { type: "set", toggle: "lights", to: "on" } },
  } };
  const bezelHoldOf = new Function("isConfirm", "vals", `${src} return bezelHoldOf;`)((a) => a === "v_eject", vals);
  const action = (id, hold) => ({ bind: { kind: "action", id }, ...(hold === undefined ? {} : { hold }) });
  assert.deepEqual(bezelHoldOf(action("v_eject")), { action: "v_eject", msg: { type: "press", action: "v_eject" } }, "the action's hold");
  assert.ok(bezelHoldOf(action("v_eject", false)), "a stale mapping hold is not read");
  assert.equal(bezelHoldOf(action("v_lights", true)), null);
  assert.equal(bezelHoldOf({ bind: { kind: "sequence", id: "x" } }), null, "a sequence never holds");
  const toggle = (id, to) => ({ bind: { kind: "toggle", id, ...(to ? { to } : {}) } });
  assert.equal(bezelHoldOf(toggle("door_locks", "off")).action, "v_unlock_all_doors", "unlocking holds");
  assert.equal(bezelHoldOf(toggle("door_locks", "on")), null, "locking does not");
  assert.deepEqual(bezelHoldOf(toggle("door_locks")).msg, vals.toggles.door_locks.click, "a flip holds as its click does");
  assert.equal(bezelHoldOf(toggle("lights")), null);
  assert.match(dash, /const held = bezelHoldOf\(m\);\n\s*if \(held\) startBezelHold\(m, held\);/);
  assert.match(dash, /send\(\{ \.\.\.held\.msg, confirmed: true \}\);/);
  assert.match(dash, /const entry = \{ button: mapping\.button, bind, \.\.\.\(label \? \{ label \} : \{\}\) \};/);
});
