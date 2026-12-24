// A board widget that names a broken file shows it on its own tile: which fault a tile meets, and
// that a broken tile mounts no view, so it sends no presses. Lifted out of dash.html as it is.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const src = fs.readFileSync(path.join(__dirname, "../../pages/dash.html"), "utf8");
const take = (re) => { const m = re.exec(src); assert.ok(m, String(re)); return m[0]; };

function faultOf({ faults, report, entries = {}, files = {}, fallbacks = [] }) {
  const code = take(/    function faultOf\(w\) \{[\s\S]*?\n    }\n/) + take(/    function fault3\(report, id, choice, file\) \{[\s\S]*?\n    }\n/);
  const line = take(/    function reportLine3\(f\) \{[\s\S]*?\n    }\n/) + take(/    function keptOf3\(e\) \{[\s\S]*?\n    }\n/);
  const shownChoice3 = (e, w) => (e && e.looks.find((l) => l.name === w.look)) || null;
  const entry3 = (id) => entries[id] || null;
  const W3 = { f3: { report: report || [] } };
  return new Function("lastWidgets", "shownChoice3", "entry3", "W3", "widgetFiles", `${code}${line} return faultOf;`)({ faults, fallbacks }, shownChoice3, entry3, W3, new Map(Object.entries(files)));
}

const refused = (o) => ({ level: "refused", file: "types.json", reason: "is not JSON", ...o });

test("a tile meets its type's, its file's or its widget's refusal, the root first", () => {
  const entries = { "my.pulse": { looks: [{ name: "big", f3: { type: "my-readout" } }] } };
  const w = { kind: "widget", widget: "my.pulse", look: "big" };
  assert.equal(faultOf({ entries })(w), null);
  assert.equal(faultOf({ entries, report: [{ level: "note", widget: "my.pulse", file: "a", reason: "r" }] })(w), null, "a note is not a fault");
  assert.equal(faultOf({ entries, report: [refused({ type: "my-readout", reason: "draws nothing" })] })(w).reason, "draws nothing");
  // A widget the service refused is not in the list: its own line names it, and its type's line is the root.
  const report = [refused({ file: "widgets/my-pulse.json", widget: "my.pulse", type: "my-readout", reason: "names a type that was refused" }), refused({ type: "my-readout", reason: "draws nothing" })];
  assert.equal(faultOf({ report })(w).reason, "draws nothing");
  assert.equal(faultOf({ report: [report[0]] })(w).file, "widgets/my-pulse.json");
  // A widget whose file stops reading: the file it came from is the root.
  const gone = faultOf({ files: { "my.pulse": "widgets/my-pulse.json" }, report: [refused({ file: "widgets/my-pulse.json", reason: "is not JSON" })] })(w);
  assert.equal(gone.file, "widgets/my-pulse.json");
  // A shipped file beside the exe that did not read: its last good version runs, and the tile says so.
  const shipped = { "my.pulse": { file: "widgets/my-pulse.json", source: "built-in", looks: [{ name: "big", f3: { type: "my-readout" } }] } };
  const lastGood = (file) => [{ file, key: "", reason: "does not read; the last good version is in use" }];
  assert.equal(faultOf({ entries: shipped, fallbacks: lastGood("shipped/format3/types.json") })(w).kept, "last-good");
  assert.equal(faultOf({ entries: shipped, fallbacks: lastGood("shipped/format3/widgets/my-pulse.json") })(w).file, "shipped/format3/widgets/my-pulse.json");
  const mine = { "my.pulse": { ...entries["my.pulse"], source: "player" } };
  assert.equal(faultOf({ entries: mine, fallbacks: lastGood("shipped/format3/types.json") })(w), null, "a player's widget is not marked by the shipped types file");
  assert.equal(faultOf({ entries: shipped, fallbacks: [{ file: "shipped/format3/types.json", reason: "does not read; the copy built into Hardpoint is in use" }] })(w), null);
  // A format 1 widget by its file's id.
  assert.equal(faultOf({ faults: { files: { old: { file: "f", key: "", reason: "r" } } } })({ kind: "file", bind: { kind: "file", id: "old" } }).file, "f");
  assert.equal(faultOf({ faults: { files: { old: { file: "f" } } } })({ kind: "lamp", bind: { id: "old" } }), null);
});

test("a broken tile draws no stand-in, so nothing on it can be pressed", () => {
  const draw = take(/    function drawWidget3\(w, content\) \{[\s\S]*?\n    }\n/);
  assert.match(draw, /fault && !fault\.kept \? \{ why: 'broken' \} : def3\(w\)/);
  assert.match(draw, /if \(view\) \{ view\.destroy\(\); fileViews\.delete\(w\.id\); \}[\s\S]*?return brokenTile\(/);
  const tile = take(/    function brokenTile\(content, f, why\) \{[\s\S]*?\n    }\n/);
  assert.match(tile, /BROKEN/);
  assert.match(tile, /Fix the file, then press Reload files/);
  assert.match(take(/    const keptText = [^\n]*\n/), /Running on the last good version of \$\{f\.file\}/);
});
