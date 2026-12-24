// Hold is a key on the action only, never on the button, theme or widget: a press holds when the action it sends does, as the
// service resolves it, and a press that enters a state holds as the action entering it does, as
// the values push says it now. A sequence never holds. No pane control sets a hold.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const dash = fs.readFileSync(path.join(__dirname, "../../pages/dash.html"), "utf8");

// The page source from `start` to `end`, inclusive.
const slice = (start, end) => {
  const at = dash.indexOf(start);
  assert.ok(at >= 0, start);
  return dash.slice(at, dash.indexOf(end, at) + end.length);
};
const block = (start) => slice(start, "\n    };\n");
const fn = (start) => slice(start, "\n    }\n");

test("a sequence never holds: its button runs it at once and is sent as a plain run", () => {
  assert.doesNotMatch(dash, /seqHolds|holdSequences/);
  assert.match(dash, /else if \(w\.kind === 'sequence'\) runSequence\(w\.bind\.id\);/);
  const src = fn("    function runSequence(id) {");
  const sent = [];
  const runSequence = new Function("seqResults", "send", "notice", "drawAll", `${src}\nreturn runSequence;`)(new Map(), (m) => sent.push(m), () => {}, () => {});
  runSequence("open");
  assert.deepEqual(JSON.parse(JSON.stringify(sent)), [{ type: "run", sequence: "open" }]);
});

// A format 3 press enters a state; the last frame names it, with the hold of the state it enters.
function pressOf(press, controls, vals = null) {
  const src = [fn("    function press3(w, pressId) {"), fn("    function holds3(w, pressId) {")].join("\n");
  const entry = { looks: [{ name: "latch", f3: { controls } }] };
  const fileViews = new Map([["t", { last: { press } }]]);
  return new Function("entry3", "shownChoice3", "fileViews", "vals", `${src}\nreturn { press3, holds3 };`)(() => entry, (e, w) => e.looks.find((l) => l.name === w.look), fileViews, vals);
}
const LOCKS = [{ name: "main", states: [{ name: "locked", send: { action: "v_lock_all_doors" } }, { name: "unlocked", send: { action: "v_unlock_all_doors" } }] }];

test("a latch holds only to enter the state whose action is set to hold, as the last frame says", () => {
  const w = { id: "t", widget: "door_locks", look: "latch" };
  const locked = pressOf([{ id: "push", control: "main", state: "unlocked", hold: true }], LOCKS);
  assert.equal(locked.holds3(w, "push"), true, "locked: unlocking holds");
  assert.equal(locked.press3(w, "push").action, "v_unlock_all_doors");
  const unlocked = pressOf([{ id: "push", control: "main", state: "locked", hold: false }], LOCKS);
  assert.equal(unlocked.holds3(w, "push"), false, "unlocked: locking is a plain press");
  assert.equal(unlocked.press3(w, "push").action, "v_lock_all_doors");
  assert.equal(unlocked.holds3(w, "nope"), false, "a press the frame does not name sends nothing");
  assert.equal(pressOf(undefined, LOCKS).press3(w, "push"), null, "before a frame, no press");
});

// A flip has no action of its own: the values push says which action it sends now when that
// holds, and the hold is timed for it (the doors' Toggle key unlocking).
test("a flip whose hold follows the reading holds for the action the values push names", () => {
  const FLIP = [{ name: "main", states: [{ name: "pressed", holdFollows: true, send: { kind: "flip", data: "door_locks" } }] }];
  const w = { id: "t", widget: "door_locks", look: "latch" };
  const frame = [{ id: "push", control: "main", state: "pressed", hold: false }];
  const locked = pressOf(frame, FLIP, { holds: { "door_locks|latch|main|pressed": "v_unlock_all_doors" } });
  assert.equal(locked.holds3(w, "push"), true);
  assert.equal(locked.press3(w, "push").action, "v_unlock_all_doors");
  const unlocked = pressOf(frame, FLIP, { holds: { "door_locks|latch|main|pressed": false } });
  assert.equal(unlocked.holds3(w, "push"), false);
  assert.equal(unlocked.press3(w, "push").action, "");
});

test("a press goes by the service's resolved hold, with no board option over it", () => {
  const { press3 } = pressOf([{ id: "go", control: "main", state: "unlocked", hold: false }], LOCKS);
  const w = (options) => ({ id: "t", widget: "x", look: "latch", options });
  assert.equal(press3(w(undefined), "go").hold, false, "the state's hold");
  assert.equal(press3(w({ hold: true }), "go").hold, false, "a stale board hold is not read");
  assert.equal(press3(w({ does: "toggle" }), "go").hold, false, "a stale Press does is not read");
});

test("every press site goes by the action's hold", () => {
  assert.doesNotMatch(dash, /holdOf\(|filePressOf|options\.hold/);
  // A plain click sends only what does not hold.
  assert.match(dash, /w\.kind === 'action' && !isConfirm\(w\.bind\.id\)\) send\(\{ type: 'press'/);
  assert.match(dash, /if \(p && !p\.hold\) send\(\{ type: 'press', action: p\.action \}/);
  // The hold starts for the same; a widget press's hold is the one it has now.
  assert.match(dash, /w\.kind === 'action' && isConfirm\(w\.bind\.id\) \? w\.bind\.id : port && port\.hold \? port\.action/);
  assert.match(dash, /filePress\(w\.bind\.id, filePressId\)/);
  assert.match(dash, /holds: \(pressId\) => Boolean\(filePress\(w\.bind\.id, pressId\) && filePress\(w\.bind\.id, pressId\)\.hold\)/);
  assert.match(dash, /holds: \(pressId\) => holds3\(w, pressId\)/);
  // A toggle tile and a bezel button hold by the action that enters the state.
  assert.match(dash, /if \(!t \|\| t\.hold\) return;/);
  assert.match(dash, /if \(togHold\) send\(\{ \.\.\.togHold\.click, confirmed: true \}\);/);
  assert.match(dash, /if \(b\.to\) return t\.holdTo && t\.holdTo\[b\.to\]/);
  assert.match(dash, /if \(!hold\.sent && hold\.action\) send\(\{ type: 'hold\.end'/);
});

test("no edit pane or bezel panel offers Hold to press", () => {
  assert.doesNotMatch(dash, /Hold to press/);
  assert.doesNotMatch(dash, /p-hold|bz-hold|holdSelect|holdPick|NATIVE_HOLD/);
});
