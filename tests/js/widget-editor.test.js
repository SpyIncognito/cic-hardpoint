// Duplicate and edit: the preview's made-up recording covers every bind and never the game's values;
// the editor's text is checked by the page's own parser; a copy gets a new id and says where it came from.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const E = require("../../pages/widget-engine.js");
const W = require("../../pages/widget-editor.js");
const { widgetFile } = require("./widget-file.js");

const read = (n) => JSON.parse(fs.readFileSync(widgetFile(n), "utf8"));
const LAYOUT = { W: 280, H: 130, cell: 72, pad: 9 };
const positions = (id) => (id === "master_mode" ? ["nav", "scm"] : []);

test("the made-up recording gives every bind a value, and nothing at all for no data", () => {
  for (const n of ["pulse", "heading-tape", "combat-shields", "nav-scm-rocker"]) {
    const w = E.compile(read(n)).widget;
    for (const [pin] of W.PINS.filter(([p]) => p !== "nodata")) {
      const binds = E.readBinds(w, W.synthetic(w, pin, 2.5, positions));
      for (const b of w.binds) {
        if (b.as === "scale" || (b.mode && b.as === "movingTo" && pin !== "moving")) continue;
        assert.notEqual(binds[b.name], undefined, `${n} ${b.name} at ${pin}`);
      }
    }
    const none = E.readBinds(w, W.synthetic(w, "nodata", 2.5, positions));
    for (const b of w.binds.filter((x) => x.as !== "scale")) {
      const v = none[b.name];
      assert.ok(v === undefined || (Array.isArray(v) && v.length === 0), `${n} ${b.name} with no data`);
    }
    assert.equal(E.frame(E.instance(w), { vals: W.synthetic(w, "nodata", 1, positions), layout: LAYOUT, t: 1 }).state, "nd");
  }
});

test("pins hold a state; play moves through them", () => {
  const w = E.compile(read("nav-scm-rocker")).widget;
  const pos = (pin, t) => E.readBinds(w, W.synthetic(w, pin, t, positions)).pos;
  assert.notEqual(pos("play", 0.5), pos("play", 3.5));
  const tape = E.compile(read("heading-tape")).widget;
  const val = (pin, t) => Object.values(E.readBinds(tape, W.synthetic(tape, pin, t)))[0];
  assert.equal(val("low", 1), val("low", 5));
  assert.ok(val("low", 1) < val("high", 1));
});

test("the preview compiles the text with the page's own checks; errors name the key", () => {
  const ok = W.prepare(JSON.stringify(read("pulse")), {}, E);
  assert.ok(ok.widget);
  assert.match(W.prepare("{ nope", {}, E).errors[0].reason, /not JSON/);
  assert.equal(W.prepare(JSON.stringify({ ...read("pulse"), cls: "x" }), {}, E).errors[0].key, "file.cls");
  assert.match(W.prepare("x".repeat(W.MAX_TEXT + 1), {}, E).errors[0].reason, /larger than 256 KiB/);
  const bad = read("pulse");
  bad.layers.push({ type: "text", text: "<img src=x onerror=alert(1)>", x: 0, y: 0, size: 12 });
  assert.equal(W.prepare(JSON.stringify(bad), {}, E).errors[0].key, "layers[" + (bad.layers.length - 1) + "].text");
});

test("icons: a file's names borrow the original's geometry; a copy without the files keeps the original's", () => {
  const geo = { viewBox: [0, 0, 24, 24], shapes: [{ t: "circle", cx: 12, cy: 12, r: 4 }] };
  const def = { format: 1, id: "c", name: "c", tip: "", icons: { cap: { idle: "cap.svg" } }, layers: [{ type: "icon", file: "cap", x: 0, y: 0, size: 24 }] };
  assert.ok(W.prepare(JSON.stringify(def), { cap: { idle: geo } }, E).widget);
  assert.match(W.prepare(JSON.stringify(def), {}, E).errors[0].reason, /service has not read this icon/);
  const noIcons = { ...def };
  delete noIcons.icons;
  assert.ok(W.prepare(JSON.stringify(noIcons), { cap: { idle: geo } }, E, true).widget);
  assert.ok(W.prepare(JSON.stringify(noIcons), { cap: { idle: geo } }, E, false).errors);
});

test("a copy gets a free id and says what it was copied from", () => {
  const raw = { ...read("pulse"), icons: { x: {} } };
  const taken = new Set(["pulse", "pulse-copy"]);
  const id = W.freeId("pulse", taken);
  assert.equal(id, "pulse-copy-2");
  const c = JSON.parse(W.copyText(raw, null, id));
  assert.equal(c.id, "pulse-copy-2");
  assert.deepEqual(c.copiedFrom, { id: "pulse", version: raw.version });
  assert.equal(c.icons, undefined);
  assert.deepEqual(Object.keys(c).slice(0, 3), ["format", "id", "copiedFrom"]);
  const fromSource = JSON.parse(W.copyText(null, JSON.stringify({ format: 1, id: "a", version: "2", copiedFrom: { id: "old", version: "1" }, icons: { cap: { idle: "cap.svg" } } }), "a-copy"));
  assert.deepEqual(fromSource.copiedFrom, { id: "a", version: "2" });
  assert.deepEqual(fromSource.icons, { cap: { idle: "cap.svg" } });
  assert.ok(W.freeId("x".repeat(40), new Set()).length <= 40);
});

test("the editor never reads the game's values, never sends, and builds no markup from the file", () => {
  const src = fs.readFileSync(path.join(__dirname, "../../pages/widget-editor.js"), "utf8");
  for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "eval(", "new Function", "vals.values =", "widget.press", "WebSocket", "fetch("]) assert.equal(src.includes(bad), false, bad);
  assert.match(src, /send\(\) \{\}/);
  assert.match(src, /enabled: \(\) => false/);
});
