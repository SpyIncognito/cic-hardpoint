// The dashboard grid's size while editing, with no page: every cell that is drawn takes a widget.
// The grid fills the stage at the tab's cell size, never stops short of a widget, and grows when a
// widget is dragged past its right or bottom edge. Columns and rows both follow the widgets, so
// it shrinks again when they move back.
(function (root, factory) {
  const api = factory();
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.HP_DASH_GRID = api;
})(typeof self !== "undefined" ? self : this, function () {
  "use strict";

  /** The column right of the rightmost widget and the row below the lowest. */
  const reach = (widgets) => ({
    columns: widgets.reduce((n, w) => Math.max(n, w.x + w.w), 0),
    rows: widgets.reduce((n, w) => Math.max(n, w.y + w.h), 0),
  });

  const clamp = (n, min, max) => Math.min(max, Math.max(min, n));

  /**
   * The cells the editing grid draws: the tab's saved columns, every cell its widgets reach and
   * every cell that fits whole in the stage, within the limits. A saved row count (0.2's Min
   * rows) is not read.
   * `limits` is the page's: columns (the least), maxColumns, minRows, maxRows.
   */
  function editSize({ saved, widgets, stage, cell, limits }) {
    const r = reach(widgets);
    return {
      columns: clamp(Math.max(saved.columns, r.columns, Math.floor(stage.width / cell)), limits.columns, limits.maxColumns),
      rows: clamp(Math.max(r.rows, Math.floor(stage.height / cell)), limits.minRows, limits.maxRows),
    };
  }

  /**
   * The tab's size: both follow the widgets. Columns never go below the least, so a tab whose
   * widgets come back within 24 columns is a 0.1.1 tab again.
   */
  function savedSize(widgets, limits) {
    const r = reach(widgets);
    return {
      columns: clamp(r.columns, limits.columns, limits.maxColumns),
      rows: clamp(r.rows, limits.minRows, limits.maxRows),
    };
  }

  /** How near the stage's edge, in px, a dragged pointer starts it scrolling. */
  const EDGE = 40;

  /** Px a frame to scroll on one axis: faster the nearer the edge, full speed past it. */
  function edgeSpeed(at, start, end, step) {
    if (at > end - EDGE) return Math.ceil(step * Math.min(1, (at - (end - EDGE)) / EDGE));
    if (at < start + EDGE) return -Math.ceil(step * Math.min(1, (start + EDGE - at) / EDGE));
    return 0;
  }

  /**
   * One frame of a drag: how far to scroll the stage, and the cells to draw so there is room to
   * scroll into and the dragged widget is in view. `view` is the stage's box on screen, `scroll`
   * its scroll offset and visible size, `node` the dragged widget's cells (or null).
   */
  function dragStep({ pointer, view, scroll, drawn, node, cell, limits }) {
    const step = Math.max(8, Math.round(cell / 4));
    let dx = edgeSpeed(pointer.x, view.left, view.right, step);
    let dy = edgeSpeed(pointer.y, view.top, view.bottom, step);
    if (dx < 0) dx = scroll.left > 0 ? Math.max(dx, -scroll.left) : 0;
    if (dy < 0) dy = scroll.top > 0 ? Math.max(dy, -scroll.top) : 0;
    const want = {
      columns: Math.max(drawn.columns, node ? node.x + node.w : 0, dx > 0 ? Math.ceil((scroll.left + scroll.width + dx) / cell) : 0),
      rows: Math.max(drawn.rows, node ? node.y + node.h : 0, dy > 0 ? Math.ceil((scroll.top + scroll.height + dy) / cell) : 0),
    };
    const next = { columns: Math.min(limits.maxColumns, want.columns), rows: Math.min(limits.maxRows, want.rows) };
    // At the limit there is nothing more to scroll into.
    if (dx > 0) dx = Math.max(0, Math.min(dx, next.columns * cell - scroll.left - scroll.width));
    if (dy > 0) dy = Math.max(0, Math.min(dy, next.rows * cell - scroll.top - scroll.height));
    return { drawn: next, dx, dy };
  }

  return { reach, editSize, savedSize, dragStep, EDGE };
});
