// The Cargo and Map tabs' page logic that needs no page: the support rule as the 3D ghost shows
// it, the marks, the order after ROUTE, the share hint, the card sizes, the place search and the
// route line's bend round the map's name plates.
// The service (sc-cargo) decides; this only previews and words what it sent.
(function (root, factory) {
  const api = factory();
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.HP_CARGO_LOGIC = api;
})(typeof self !== "undefined" ? self : this, function () {
  "use strict";

  // ---------- Boxes (sc-cargo boxes.rs) ----------

  const SIZES = [0.125, 1, 2, 4, 8, 16, 24, 32];
  const CARD_SIZES = [1, 2, 4, 8, 16, 24, 32];
  const DIMS = { 0.125: [1, 1, 1], 1: [1, 1, 1], 2: [2, 1, 1], 4: [2, 2, 1], 8: [2, 2, 2], 16: [4, 2, 2], 24: [6, 2, 2], 32: [8, 2, 2] };

  /** The turns a box can take in a grid of this height, lying flat first, as { x, y, z }. */
  function orientations(scu, maxHeight) {
    const [l, w, h] = DIMS[scu];
    const turns = [[l, w, h], [w, l, h], [l, h, w], [h, l, w], [w, h, l], [h, w, l]];
    const out = [];
    for (const [x, y, z] of turns) {
      if (z <= maxHeight && !out.some((e) => e.x === x && e.y === y && e.z === z)) out.push({ x, y, z });
    }
    return out.sort((a, b) => a.z - b.z);
  }

  function orientationLabel(e) {
    const min = Math.min(e.x, e.y, e.z), max = Math.max(e.x, e.y, e.z);
    const pose = min === max ? "cube" : e.z === min ? (e.y >= e.x ? "lying" : "lying, turned") : e.z === max ? "on end" : "on its side";
    return `${e.y} x ${e.x} x ${e.z}, ${pose}`;
  }

  // ---------- The support rule, for the ghost (sc-cargo grid.rs Occupancy) ----------

  const REASONS = {
    size: "Larger than this grid's largest box",
    outside: "Outside the grid",
    overhang: "Overhang: the cells under this box are at different heights",
    tall: "Too tall for this grid",
    taken: "The space is taken or blocked",
  };

  /** Each cell of a grid: "", "b" blocked, "s" solid, or a count of 1/8 SCU boxes. */
  function occupancy(plan, grid) {
    const { w, h, d } = grid.cells;
    const cells = new Array(w * h * d).fill("");
    const at = (x, y, z) => (z * d + y) * w + x;
    for (const [x, z, y] of grid.blocked || []) if (x < w && y < d && z < h) cells[at(x, y, z)] = "b";
    for (const b of plan.boxes.filter((b) => b.grid === grid.id)) {
      if (b.size === 0.125) { const i = at(b.cell.x, b.cell.y, b.cell.z); cells[i] = (typeof cells[i] === "number" ? cells[i] : 0) + 1; continue; }
      for (let x = b.cell.x; x < b.cell.x + b.extent.x; x++) for (let y = b.cell.y; y < b.cell.y + b.extent.y; y++) for (let z = b.cell.z; z < b.cell.z + b.extent.z; z++) cells[at(x, y, z)] = "s";
    }
    const get = (x, y, z) => cells[at(x, y, z)];
    const height = (x, y) => { let z = 0; while (z < h && (get(x, y, z) === "b" || get(x, y, z) === "s" || get(x, y, z) === 8)) z++; return z; };
    return { get, height };
  }

  /** Where a box would land with its corner on column (x, y), or the reason it cannot. */
  function checkPlacement(plan, grid, x, y, extent, scu) {
    const r = { grid: grid.id, x, y, z: 0, extent, ok: false, code: null };
    if (scu > grid.max_box_scu) { r.code = "size"; return r; }
    const { w, h, d } = grid.cells;
    if (x < 0 || y < 0 || x + extent.x > w || y + extent.y > d) { r.code = "outside"; return r; }
    const occ = occupancy(plan, grid);
    const z = occ.height(x, y);
    r.z = z;
    if (scu === 0.125) {
      const c = z < h ? occ.get(x, y, z) : null;
      if (c === null) r.code = "tall"; else if (c === "" || (typeof c === "number" && c < 8)) r.ok = true; else r.code = "taken";
      return r;
    }
    for (let cx = x; cx < x + extent.x; cx++) for (let cy = y; cy < y + extent.y; cy++) if (occ.height(cx, cy) !== z) { r.code = "overhang"; return r; }
    if (z + extent.z > h) { r.code = "tall"; return r; }
    for (let cx = x; cx < x + extent.x; cx++) for (let cy = y; cy < y + extent.y; cy++) for (let cz = z; cz < z + extent.z; cz++) if (occ.get(cx, cy, cz) !== "") { r.code = "taken"; return r; }
    r.ok = true;
    return r;
  }

  /** The column's height at a cell, for picking the top of a stack. */
  function columnHeight(plan, grid, x, y) {
    return occupancy(plan, grid).height(x, y);
  }

  // ---------- Words and marks ----------

  const fmt = (n) => (Number.isInteger(n) ? String(n) : String(Math.round(n * 1000) / 1000));
  const itemTotal = (i) => i.total || 0;
  const delivered = (e) => e.items.reduce((s, i) => s + (i.delivered ? itemTotal(i) : i.done || 0), 0);
  const needed = (e) => e.items.reduce((s, i) => s + itemTotal(i), 0);
  const isDone = (e) => e.state === "done";
  const isConfigured = (e) => e.items.some((i) => i.recorded > 0);

  /** Recorded boxes against the amount the game asked for. */
  function amountCheck(item) {
    const have = item.recorded, need = itemTotal(item);
    if (!item.total) return { cls: "ok", text: `${fmt(have)} SCU recorded, amount not known yet` };
    if (have === need) return { cls: "ok", text: `${fmt(have)} of ${fmt(need)} SCU` };
    if (have < need) return { cls: "short", text: `${fmt(have)} of ${fmt(need)} SCU, ${fmt(need - have)} short` };
    return { cls: "over", text: `${fmt(have)} of ${fmt(need)} SCU, ${fmt(have - need)} over` };
  }

  /** The mark beside delivered/needed: nothing until boxes are recorded. */
  function recordMark(e) {
    if (!isConfigured(e)) return null;
    const checks = e.items.filter((i) => i.recorded > 0).map((i) => amountCheck(i).cls);
    const cls = checks.includes("over") ? "over" : checks.includes("short") ? "short" : "ok";
    return { cls, glyph: cls === "ok" ? "✓" : "!", text: { ok: "boxes recorded match", short: "boxes recorded: short", over: "boxes recorded: over" }[cls] };
  }

  /** Only the next step: the route re-plans after each delivery, so a full list would look slipped. */
  const stepsText = (e) => (!isDone(e) && e.steps && e.steps.length ? `next step ${e.steps[0]}` : "");

  /** Contracts as listed until ROUTE, then by each one's next stop; done ones last. Letters stay. */
  function orderEntries(entries, routed) {
    const list = entries.slice();
    if (!routed) return list;
    const next = (e) => (isDone(e) || !e.steps || !e.steps.length ? Infinity : e.steps[0]);
    return list.map((e, i) => ({ e, i })).sort((a, b) => next(a.e) - next(b.e) || a.i - b.i).map((x) => x.e);
  }

  /** The share hint (event mode): at the first drop-off, all boxes aboard, before unloading; once
   *  a drop was delivered without a share, "may be too late" instead. A hint only. */
  function shareState(e, eventMode) {
    if (!eventMode || isDone(e) || e.shareDismissed) return null;
    if (e.items.some((i) => i.delivered || (i.done || 0) > 0)) return "late";
    const aboard = e.items.length > 0 && e.items.every((i) => i.recorded > 0 && i.aboard);
    return e.atFirstDrop && aboard ? "now" : null;
  }

  /** The size rows on a card: up to the contract's largest box (8 SCU when unknown), plus any
   *  size already recorded. */
  function cardSizes(entry, recordedSizes) {
    const max = entry.largestBox || 8;
    const sizes = CARD_SIZES.filter((s) => s <= max);
    for (const s of recordedSizes) if (!sizes.includes(s)) sizes.push(s);
    return sizes.sort((a, b) => a - b);
  }

  /** "from title · confirm", "corrected · was X", "✓ confirmed", "from the game", "typed in". */
  function placeState(field) {
    switch (field.source) {
      case "title": return { cls: "sug", text: "from title", confirm: true };
      case "corrected": return { cls: "corr", text: `corrected · was ${field.was}` };
      case "confirmed": return { cls: "conf", text: "✓ confirmed" };
      case "game": return { cls: "conf", text: "from the game" };
      case "page": return { cls: "conf", text: "from the contract page" };
      case "typed": return { cls: "", text: "typed in" };
      default: return { cls: "sug", text: "not set" };
    }
  }

  /** Places whose description holds the text, the first few. */
  function searchPlaces(list, q, n = 6) {
    const s = q.trim().toLowerCase();
    if (!s) return [];
    const hits = list.filter((p) => p.desc.toLowerCase().includes(s));
    hits.sort((a, b) => (a.name.toLowerCase().startsWith(s) ? 0 : 1) - (b.name.toLowerCase().startsWith(s) ? 0 : 1));
    return hits.slice(0, n);
  }

  /** A short commodity tag for a box top: initials of a long name, else its first letters. */
  function materialShort(name) {
    const words = String(name).split(/[\s-]+/).filter(Boolean);
    return (words.length > 1 ? words.map((w) => w[0]).join("") : String(name).slice(0, 3)).toUpperCase().slice(0, 3);
  }

  const placeShort = (name) => String(name || "").replace(/[^A-Za-z]/g, "").slice(0, 3).toUpperCase();

  /** The route steps grouped by system, then planet (or the star's own place); gateways between. */
  function groupSteps(steps) {
    const out = [];
    let sys = null, group = null;
    for (const s of steps) {
      if (s.kind === "gateway") { out.push({ kind: "gate", step: s }); sys = group = null; continue; }
      if (s.system !== sys) { sys = s.system; group = null; out.push({ kind: "system", system: s.system, name: s.systemName }); }
      const g = s.group ? s.group.id : s.place;
      if (g !== group) { group = g; out.push({ kind: "group", name: s.group ? s.group.name : s.name, star: s.group && s.group.id === s.place && s.group.kind !== "planet" }); }
      out.push({ kind: "step", step: s });
    }
    return out;
  }

  /** A route step's title, as the mockup words it. */
  function stepTitle(s) {
    if (s.kind === "gateway") return `${s.name} (${s.systemName}) to ${s.toName}`;
    if (s.kind === "pickup") return s.here ? `Pickup here: ${s.name} ${fmt(s.scu)} SCU` : `Pickup at another location: ${s.name} ${fmt(s.scu)} SCU`;
    return `Deliver at ${s.name} ${fmt(s.scu)} SCU`;
  }

  // ---------- The route line on the map ----------

  /** The point at t of the quadratic curve from a, bent towards c, to b. */
  function quadAt(a, c, b, t) {
    const u = 1 - t;
    return [u * u * a[0] + 2 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2 * u * t * c[1] + t * t * b[1]];
  }

  /** Whether that curve runs through any box ({ x, y, width, height }) widened by pad. */
  function curveHits(a, c, b, boxes, pad) {
    for (let k = 0; k <= 64; k++) {
      const [x, y] = quadAt(a, c, b, k / 64);
      if (boxes.some((r) => x > r.x - pad && x < r.x + r.width + pad && y > r.y - pad && y < r.y + r.height + pad)) return true;
    }
    return false;
  }

  /**
   * The bend for a route segment from a to b that keeps the line off the boxes (the plates under
   * stop names): the preferred one when it is clear, else the clear one nearest to it on a 20-unit
   * lattice over the area ({ x, y, width, height }), else null.
   */
  function clearBend(a, b, preferred, boxes, area, pad = 4) {
    if (!curveHits(a, preferred, b, boxes, pad)) return preferred;
    const near = (c) => Math.hypot(c[0] - preferred[0], c[1] - preferred[1]);
    const lattice = [];
    for (let x = area.x; x <= area.x + area.width; x += 20) for (let y = area.y; y <= area.y + area.height; y += 20) lattice.push([x, y]);
    lattice.sort((p, q) => near(p) - near(q));
    return lattice.find((c) => !curveHits(a, c, b, boxes, pad)) || null;
  }

  /** Why CIC did not put a new share on the board (`contractRefused`), in the tab's words. */
  const SHARE_REFUSED = {
    boardFull: "Not shared: CIC board is full",
    shareLimit: "Not shared: share limit reached (8 per player)",
  };
  const shareRefused = (reason) => SHARE_REFUSED[reason] || "Not shared: CIC refused it";

  return {
    SIZES, DIMS, REASONS, shareRefused, orientations, orientationLabel, checkPlacement, columnHeight, occupancy,
    fmt, delivered, needed, isDone, isConfigured, amountCheck, recordMark, stepsText, orderEntries,
    shareState, cardSizes, placeState, searchPlaces, materialShort, placeShort, groupSteps, stepTitle,
    curveHits, clearBend,
  };
});
