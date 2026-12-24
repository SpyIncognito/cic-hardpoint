// The dashboard grid's size while editing (pages/dash-grid.js): what is drawn is usable, it
// never cuts a widget, and a drag past the edge scrolls and grows it.
const test = require("node:test");
const assert = require("node:assert/strict");
const G = require("../../pages/dash-grid.js");

const limits = { columns: 24, maxColumns: 96, minRows: 4, maxRows: 48 };
const w = (x, y, ww, h) => ({ x, y, w: ww, h });
// The stage at a window size: under the 36 px bar, beside the 340 px edit pane, at 72 px cells.
const stage = (width, height) => ({ width: width - 340, height: height - 36 });
const at = (width, height, saved = { columns: 24, rows: 14 }, widgets = []) =>
  G.editSize({ saved, widgets, stage: stage(width, height), cell: 72, limits });

test("the grid fills the stage in whole cells, both ways", () => {
  assert.deepEqual(at(1920, 1080), { columns: 24, rows: 14 });
  assert.deepEqual(at(2560, 1440), { columns: 30, rows: 19 });
  assert.deepEqual(at(3840, 2160), { columns: 48, rows: 29 });
  assert.deepEqual(G.editSize({ saved: { columns: 24, rows: 14 }, widgets: [], stage: stage(2560, 1440), cell: 48, limits }), { columns: 46, rows: 29 });
});

test("a smaller screen keeps the tab's columns and its widgets' rows, and scrolls", () => {
  assert.deepEqual(at(1366, 768), { columns: 24, rows: 10 });
  assert.deepEqual(at(1366, 768, undefined, [w(0, 11, 3, 3)]), { columns: 24, rows: 14 });
});

test("a saved row count, 0.2's Min rows, is not read", () => {
  assert.deepEqual(at(1366, 768, { columns: 24, rows: 40 }), { columns: 24, rows: 10 });
  assert.deepEqual(at(1366, 768, { columns: 24, rows: 40 }, [w(0, 0, 4, 4)]), { columns: 24, rows: 10 });
});

test("the grid never shrinks past the outermost widget, right or bottom", () => {
  const far = [w(40, 0, 6, 2), w(0, 30, 3, 3)];
  assert.deepEqual(at(1366, 768, { columns: 46, rows: 33 }, far), { columns: 46, rows: 33 });
  // Even with a saved size that falls short of them, as a hand-edited file might.
  assert.deepEqual(at(1366, 768, { columns: 24, rows: 14 }, far), { columns: 46, rows: 33 });
});

test("the grid stays within the limits", () => {
  assert.deepEqual(G.editSize({ saved: { columns: 24, rows: 4 }, widgets: [], stage: { width: 100, height: 100 }, cell: 72, limits }), { columns: 24, rows: 4 });
  assert.deepEqual(G.editSize({ saved: { columns: 24, rows: 14 }, widgets: [], stage: { width: 20000, height: 8000 }, cell: 48, limits }), { columns: 96, rows: 48 });
});

test("saved columns and rows follow the widgets, never below 24 columns and 4 rows", () => {
  assert.deepEqual(G.savedSize([w(0, 0, 4, 4), w(18, 10, 6, 4)], limits), { columns: 24, rows: 14 });
  assert.deepEqual(G.savedSize([w(30, 15, 6, 3)], limits), { columns: 36, rows: 18 });
  // Moved back, both shrink: within 24 columns the tab is a 0.1.1 tab again.
  assert.deepEqual(G.savedSize([w(0, 0, 4, 4)], limits), { columns: 24, rows: 4 });
  assert.deepEqual(G.savedSize([w(0, 0, 2, 2)], limits), { columns: 24, rows: 4 });
  assert.deepEqual(G.savedSize([], limits), { columns: 24, rows: 4 });
});

test("a drop past the bottom grows the rows and moving it back shrinks them", () => {
  const widgets = [w(0, 0, 4, 4)];
  assert.deepEqual(G.savedSize([...widgets, w(0, 20, 3, 3)], limits).rows, 23);
  assert.deepEqual(G.savedSize([...widgets, w(0, 6, 3, 3)], limits).rows, 9);
  assert.deepEqual(at(1920, 1080, { columns: 24, rows: 23 }, [...widgets, w(0, 6, 3, 3)]), { columns: 24, rows: 14 });
});

// A drag on a 1920 x 1080 window: the stage is 1580 x 1044 px on screen at 0, 36, 24 x 14 drawn.
const view = { left: 0, top: 36, right: 1580, bottom: 1080 };
const step = (pointer, scroll, drawn, node) => G.dragStep({ pointer, view, scroll, drawn, node, cell: 72, limits });
const start = { left: 0, top: 0, width: 1580, height: 1044 };

test("a drag away from the edges neither scrolls nor grows", () => {
  assert.deepEqual(step({ x: 800, y: 500 }, start, { columns: 24, rows: 14 }, w(5, 5, 4, 2)), { drawn: { columns: 24, rows: 14 }, dx: 0, dy: 0 });
});

test("a drag at or past the right edge grows the grid and scrolls into it", () => {
  const near = step({ x: 1570, y: 500 }, start, { columns: 24, rows: 14 }, w(20, 5, 4, 2));
  assert.ok(near.dx > 0 && near.dx < 18, `slower near the edge: ${near.dx}`);
  assert.equal(near.dy, 0);
  assert.equal(near.drawn.columns, 24, "the stage still holds it");
  // Over the edit pane: full speed, one more column drawn to scroll into.
  const past = step({ x: 1700, y: 500 }, { ...start, left: 148 }, { columns: 24, rows: 14 }, w(21, 5, 4, 2));
  assert.deepEqual(past, { drawn: { columns: 25, rows: 14 }, dx: 18, dy: 0 });
});

test("a drag past the bottom edge grows the rows the same way, by mouse or touch", () => {
  const r = step({ x: 800, y: 1100 }, start, { columns: 24, rows: 14 }, w(5, 12, 4, 2));
  assert.deepEqual(r, { drawn: { columns: 24, rows: 15 }, dx: 0, dy: 18 });
});

test("the dragged widget is always drawn inside the grid", () => {
  const r = step({ x: 800, y: 500 }, start, { columns: 24, rows: 14 }, w(25, 13, 4, 3));
  assert.deepEqual(r.drawn, { columns: 29, rows: 16 });
});

test("a drag scrolls back toward the start and stops there", () => {
  assert.equal(step({ x: 10, y: 500 }, { ...start, left: 300 }, { columns: 40, rows: 14 }, null).dx, -14);
  assert.equal(step({ x: 10, y: 500 }, { ...start, left: 5 }, { columns: 40, rows: 14 }, null).dx, -5);
  assert.equal(step({ x: 10, y: 500 }, start, { columns: 40, rows: 14 }, null).dx, 0);
});

test("growth stops at the most a tab may have", () => {
  const full = { left: 96 * 72 - 1580, top: 0, width: 1580, height: 1044 };
  assert.deepEqual(step({ x: 1700, y: 500 }, full, { columns: 96, rows: 14 }, null), { drawn: { columns: 96, rows: 14 }, dx: 0, dy: 0 });
});

test("a dashboard made on a wide, tall window opens on a smaller one with nothing cut", () => {
  // Made at 2560 x 1440: a widget dragged out to the far corner of the filled grid.
  const made = at(2560, 1440);
  const corner = w(made.columns - 4, made.rows - 2, 4, 2);
  const saved = G.savedSize([corner], limits);
  assert.deepEqual(saved, { columns: 30, rows: 19 });
  // On 1366 x 768 the grid is the saved size, larger than the stage: the stage scrolls to it.
  const small = at(1366, 768, saved, [corner]);
  assert.deepEqual(small, saved);
  assert.ok(small.columns * 72 > stage(1366, 768).width && small.rows * 72 > stage(1366, 768).height);
  const r = G.reach([corner]);
  assert.ok(r.columns <= small.columns && r.rows <= small.rows);
});
