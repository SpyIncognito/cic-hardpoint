// The Cargo tab (@cargo): the ship's grid in 3D, the contract panel, adding a contract, the crew
// and the sources. The service holds the ledger and the plan (the `cargo` push); this page only
// draws them and sends what the player does. Nothing here sends anything to the game.
const HP_CARGO = (() => {
  "use strict";
  const L = window.HP_CARGO_LOGIC;
  let api = null;
  let view = null, ships = null, places = null, bodies = [];
  let shown = false;
  const ui = {
    panel: "normal",        // collapsed | normal | expanded | add
    contract: null,         // selected entry id
    lot: null,              // "entry:item": one item of the selected contract
    tool: null, orient: 0,  // a queued box placed by hand: { entry, item, size }
    hover: null, selected: null, blockers: [],
    message: { kind: "info", html: "Select a contract to see where its boxes go." },
    add: null,              // { mode, step, form, search, note }
    pick: null,             // a card's place search open: "entry:item:field"
    crewOpen: false, settingsOpen: false, gridsOpen: false, orderNote: false,
    share: null,            // the Share to CIC dialog open: { entry, tick }
  };
  const $ = (id) => document.getElementById(id);
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const key = (entry, item) => `${entry}:${item}`;

  // ---------- Data helpers ----------

  const entries = () => (view ? view.entries : []);
  const entryById = (id) => entries().find((e) => e.id === id);
  const itemOf = (k) => { const [e, i] = splitKey(k); const en = entryById(e); return en && en.items.find((x) => x.id === i); };
  const splitKey = (k) => { const at = k.lastIndexOf(":"); return [k.slice(0, at), Number(k.slice(at + 1))]; };
  const plan = () => (view && view.plan) || null;
  const grids = () => (plan() ? plan().grids : []);
  const placed = () => (plan() ? plan().boxes : []);
  const queued = () => (plan() ? plan().queue : []);
  const shipMaxBox = () => (view && view.ship && view.ship.maxBox) || 0;
  const hereName = () => (view && view.here ? view.here.name : "an unknown place");
  const ownerName = (e) => (e.mine ? "you" : esc(e.ownerName) + (e.onCrew ? "" : " (left)"));
  const shortName = (e) => {
    const base = (e.plainTitle || e.title || "Contract").replace(/^.*\bwith\s+/i, "");
    return e.titleFrom && e.titleTo ? `${base}: ${e.titleFrom} → ${e.titleTo}` : base;
  };
  const label = (e) => `${e.letter} · ${esc(shortName(e))}`;
  const lotTitle = (e, i) => `${esc(i.commodity)} · ${esc(i.pickup.name || "pickup?")} → ${esc(i.destination.name || (i.destinationSystem ? `${i.destinationSystem} System` : "drop-off?"))}`;
  const itemKeyOf = (b) => key(b.item.entry, b.item.item);
  // A box shows its contract's letter as the view gives it (the ship's letters on a shared ship).
  const letterOf = (b) => { const e = entryById(b.item.entry); return e ? e.letter : b.letter; };
  const letterIndex = (letter) => [...String(letter)].reduce((n, c) => n * 26 + (c.charCodeAt(0) - 64), 0) - 1;

  let colors = {};
  function readColors() {
    const cs = getComputedStyle($("cargo-full"));
    const v = (n) => cs.getPropertyValue(n).trim();
    colors = { fg: v("--fg"), dim: v("--dim"), faint: v("--faint"), accent: v("--cg-accent"), ramp: v("--accent"), select: v("--select"), ok: v("--cg-accent"), bad: v("--bad"), bg: v("--bg"), panel: v("--panel"), cell: v("--cg-cell"), contracts: [0, 1, 2, 3, 4, 5, 6, 7].map((i) => v(`--cg-c${i}`)) };
  }
  const entryColor = (e) => colors.contracts[Math.max(0, letterIndex(e ? e.letter : "A")) % colors.contracts.length] || colors.fg;
  function rgba(hex, a) {
    const m = /^#?([0-9a-f]{6})$/i.exec(String(hex).trim());
    if (!m) return hex;
    const n = parseInt(m[1], 16);
    return `rgba(${n >> 16},${(n >> 8) & 255},${n & 255},${a})`;
  }

  // ---------- Layout of the grids on the ship plan ----------

  // Grids side by side, wrapping into rows. Labels are drawn on the screen, not the floor, so
  // they take no room here and the grids fill the view.
  const MIN_LABEL_PX = 12, GRID_GAP = 2;
  // The ship's name and totals sit in a band at the foot of the view.
  const FOOT_BAND = 40, MAX_DIST = 260;
  let layout = [];
  // A phone shows one grid at a time, picked under the bar.
  // The stage's own width, not the last resize's: a layout before the resize callback runs
  // must already see a phone.
  const stageWidth = () => (canvas && canvas.parentElement && canvas.parentElement.clientWidth) || vw.w;
  const oneAtATime = () => stageWidth() > 0 && stageWidth() < 560 && grids().length > 1;
  function shownGrids() {
    const all = grids();
    if (!oneAtATime()) return all;
    ui.gridAt = ((ui.gridAt || 0) % all.length + all.length) % all.length;
    return [all[ui.gridAt]];
  }
  function layoutGrids() {
    layout = [];
    let x = 0, y = 0, rowDepth = 0;
    for (const g of shownGrids()) {
      if (x > 0 && x + g.cells.w > 40) { x = 0; y += rowDepth + GRID_GAP + 1; rowDepth = 0; }
      layout.push({ g, x0: x, y0: y, w: g.cells.w, l: g.cells.d, h: g.cells.h });
      x += g.cells.w + GRID_GAP;
      rowDepth = Math.max(rowDepth, g.cells.d);
    }
  }
  function layoutAndFrame() { layoutGrids(); frameView(); }
  const layoutOf = (id) => layout.find((l) => l.g.id === id);
  const gridPrefs = () => (view && view.ship && view.ship.gridPrefs) || { order: "none", ranks: null, off: [], swap: null };
  const autoOff = (g) => gridPrefs().off.includes(g.id);
  /** A grid's size and tags, for the grid panel and the grid's tooltip. */
  function gridDetail(g) {
    const sideName = (gridPrefs().swapGrids || []).includes(g.id);
    const tags = [autoOff(g) ? "auto off" : "", g.unconfirmed ? "UNCONFIRMED" : sideName ? "side not confirmed" : ""].filter(Boolean);
    return `${g.cells.w} x ${g.cells.d} x ${g.cells.h} · max box ${g.max_box_scu} SCU${tags.map((t) => ` · ${t}`).join("")}`;
  }

  // ---------- Camera and projection (from the 3D grid planner mockup) ----------

  let canvas, ctx;
  const cam = { yaw: -0.5, pitch: 0.8, dist: 30, target: [3, 2, 0] };
  const vw = { w: 0, h: 0, dpr: 1, focal: 1, eye: [0, 0, 0], f: [0, 0, 0], r: [0, 0, 0], u: [0, 0, 0] };
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const norm = (a) => { const l = Math.hypot(...a); return [a[0] / l, a[1] / l, a[2] / l]; };

  function updateCamera() {
    const cp = Math.cos(cam.pitch), sp = Math.sin(cam.pitch);
    const off = [Math.sin(cam.yaw) * cp, -Math.cos(cam.yaw) * cp, sp];
    const f = [-off[0], -off[1], -off[2]];
    const r = norm([f[1], -f[0], 0]);
    const u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
    const t = cam.target;
    vw.eye = [t[0] + off[0] * cam.dist, t[1] + off[1] * cam.dist, t[2] + off[2] * cam.dist];
    Object.assign(vw, { f, r, u, focal: vw.h * 1.35 });
  }

  function project(p) {
    const d = sub(p, vw.eye);
    const zc = Math.max(dot(d, vw.f), 0.01);
    return { x: vw.w / 2 + vw.focal * dot(d, vw.r) / zc, y: vw.h / 2 - vw.focal * dot(d, vw.u) / zc, z: zc };
  }

  function rayAt(sx, sy) {
    const a = (sx - vw.w / 2) / vw.focal, b = -(sy - vw.h / 2) / vw.focal;
    const { f, r, u } = vw;
    return [f[0] + r[0] * a + u[0] * b, f[1] + r[1] * a + u[1] * b, f[2] + r[2] * a + u[2] * b];
  }

  function centroid(pts) {
    const c = [0, 0, 0];
    for (const p of pts) { c[0] += p[0]; c[1] += p[1]; c[2] += p[2]; }
    return [c[0] / pts.length, c[1] / pts.length, c[2] / pts.length];
  }

  // Points that must stay on screen: the grid volumes.
  function framePoints() {
    const pts = [];
    for (const g of layout) {
      for (const x of [g.x0, g.x0 + g.w]) for (const y of [g.y0, g.y0 + g.l]) for (const z of [0, g.h]) pts.push([x, y, z]);
    }
    return pts;
  }

  // Fit the ship to the canvas by nudging target and distance from the projected bounds.
  /** The canvas area the overlays leave free: below the bar's rows and a row kept for the
   *  "Showing" banner, above the status line. */
  function freeArea() {
    const brk = document.querySelector("#cargo-full .gridbar .break");
    const top = (brk ? brk.offsetTop : 40) + 12 + 40;
    // The status line wraps at phone width; the ship's labels stay above it.
    const status = $("cg-status");
    const bottom = (status ? Math.max(70, vw.h - status.offsetTop + 8) : 70) + FOOT_BAND;
    return { top, bottom, h: Math.max(120, vw.h - top - bottom) };
  }
  let framedFor = "";

  function frameView() {
    if (!vw.w || !layout.length) return;
    const area = freeArea();
    framedFor = `${vw.w}x${vw.h}:${area.top}:${area.bottom}`;
    const pts = framePoints();
    const c = centroid(pts);
    cam.target = [c[0], c[1], 0];
    for (let i = 0; i < 30; i++) {
      updateCamera();
      const sp = pts.map(project);
      const xs = sp.map((p) => p.x), ys = sp.map((p) => p.y);
      const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys);
      panBy(vw.w / 2 - (minX + maxX) / 2, area.top + area.h / 2 - (minY + maxY) / 2);
      // A little room around the grids for their name labels.
      const fill = Math.max((maxX - minX) / (vw.w * 0.84), (maxY - minY) / (area.h * 0.84));
      cam.dist = Math.min(MAX_DIST, Math.max(8, cam.dist * (1 + (fill - 1) * 0.6)));
    }
  }

  function resize() {
    if (!shown) return;
    const rect = canvas.parentElement.getBoundingClientRect();
    if (!rect.width) return;
    vw.dpr = window.devicePixelRatio || 1;
    vw.w = rect.width; vw.h = rect.height;
    canvas.width = Math.round(rect.width * vw.dpr);
    canvas.height = Math.round(rect.height * vw.dpr);
    // A detached Cargo window can be sized before its first view; refresh draws it then.
    if (!view) return;
    layoutAndFrame();
    renderGridPick();
    render();
  }

  // ---------- Geometry and styles ----------

  const AXIS = { x: 0, y: 1, z: 2 };

  /** A placed box's place on the ship plan; 1/8 SCU boxes sit eight to a cell as half cubes. */
  function boxBounds(b) {
    const g = layoutOf(b.grid);
    if (b.size === 0.125) {
      const mates = placed().filter((o) => o.size === 0.125 && o.grid === b.grid && o.cell.x === b.cell.x && o.cell.y === b.cell.y && o.cell.z === b.cell.z).sort((a, c) => a.id - c.id);
      const n = mates.indexOf(b);
      const ox = (n & 1) * 0.5, oy = ((n >> 1) & 1) * 0.5, oz = ((n >> 2) & 1) * 0.5;
      return { x0: g.x0 + b.cell.x + ox, y0: g.y0 + b.cell.y + oy, z0: b.cell.z + oz, dx: 0.5, dy: 0.5, dz: 0.5 };
    }
    return { x0: g.x0 + b.cell.x, y0: g.y0 + b.cell.y, z0: b.cell.z, dx: b.extent.x, dy: b.extent.y, dz: b.extent.z };
  }

  function boxFaces(bb) {
    const { x0, y0, z0 } = bb;
    const x1 = x0 + bb.dx, y1 = y0 + bb.dy, z1 = z0 + bb.dz;
    return [
      { side: "top", n: [0, 0, 1], plane: ["z", z1], pts: [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]] },
      { side: "-y", n: [0, -1, 0], plane: ["y", y0], pts: [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]] },
      { side: "+y", n: [0, 1, 0], plane: ["y", y1], pts: [[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]] },
      { side: "-x", n: [-1, 0, 0], plane: ["x", x0], pts: [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]] },
      { side: "+x", n: [1, 0, 0], plane: ["x", x1], pts: [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]] },
    ];
  }

  const facesCamera = (face) => dot(face.n, sub(vw.eye, centroid(face.pts))) > 0;
  const isHighlighted = (b) => (ui.lot ? itemKeyOf(b) === ui.lot : b.item.entry === ui.contract);

  function boxStyle(b, isTop) {
    const c = entryColor(entryById(b.item.entry));
    const highlighted = ui.contract && isHighlighted(b);
    const faded = ui.contract && !highlighted;
    let s = { fill: rgba(c, isTop ? 0.3 : 0.18), edge: rgba(c, 0.95), width: 1, dash: [], labelAlpha: 1 };
    if (highlighted) s = { fill: rgba(c, isTop ? 0.55 : 0.38), edge: colors.fg, width: 1.8, dash: [], labelAlpha: 1 };
    if (faded) s = { fill: rgba(colors.dim, 0.05), edge: rgba(colors.faint, 0.9), width: 1, dash: [3, 3], labelAlpha: 0.35 };
    if (ui.hover && ui.hover.box === b && !ui.tool) s.width = Math.max(s.width, 1.8);
    if (ui.selected === b.id) Object.assign(s, { edge: colors.select, width: 2.4, dash: [] });
    if (ui.blockers.includes(b.id)) Object.assign(s, { edge: colors.bad, width: 2.6, dash: [] });
    return s;
  }

  function ghostStyle(ok) {
    const c = ok ? colors.ok : colors.bad;
    return { fill: rgba(c, 0.22), edge: c, width: 1.8, dash: [5, 3], labelAlpha: 0 };
  }

  // ---------- Rendering ----------

  let pickList = [];

  function render() {
    if (!vw.w || !shown) return;
    updateCamera();
    ctx.setTransform(vw.dpr, 0, 0, vw.dpr, 0, 0);
    ctx.fillStyle = colors.bg;
    ctx.fillRect(0, 0, vw.w, vw.h);
    pickList = [];
    if (plan() && layout.length) {
      for (const g of layout) drawGridFloor(g);
      const drawn = drawSolids();
      drawLabels(drawn);
      collectColumnTops();
    }
    updateStatus();
  }

  function pathPoly(pts2) {
    ctx.beginPath();
    pts2.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
    ctx.closePath();
  }

  function line3(a, b, color, width, dash = []) {
    const p = project(a), q = project(b);
    ctx.strokeStyle = color; ctx.lineWidth = width; ctx.setLineDash(dash);
    ctx.beginPath(); ctx.moveTo(p.x, p.y); ctx.lineTo(q.x, q.y); ctx.stroke();
    ctx.setLineDash([]);
  }

  function drawGridFloor(L0) {
    const { x0, y0, w, l, h, g } = L0;
    const x1 = x0 + w, y1 = y0 + l;
    const floor = [[x0, y0, 0], [x1, y0, 0], [x1, y1, 0], [x0, y1, 0]];
    pathPoly(floor.map(project));
    ctx.fillStyle = rgba(colors.panel, 0.9);
    ctx.fill();
    const cell = rgba(colors.cell, 0.26);
    for (let i = 1; i < w; i++) line3([x0 + i, y0, 0], [x0 + i, y1, 0], cell, 0.8);
    for (let j = 1; j < l; j++) line3([x0, y0 + j, 0], [x1, y0 + j, 0], cell, 0.8);
    pathPoly(floor.map(project));
    ctx.strokeStyle = rgba(colors.cell, 0.7); ctx.lineWidth = 1.1;
    ctx.stroke();

    const lim = rgba(colors.cell, 0.2);
    for (const [cx, cy] of [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]) line3([cx, cy, 0], [cx, cy, h], lim, 0.8, [3, 4]);
    const top = [[x0, y0, h], [x1, y0, h], [x1, y1, h], [x0, y1, h]];
    top.forEach((p, i) => line3(p, top[(i + 1) % 4], lim, 0.8, [3, 4]));

    // Unusable cells, solid and faint.
    for (const [bx, bz, by] of g.blocked || []) {
      const faces = boxFaces({ x0: x0 + bx, y0: y0 + by, z0: bz, dx: 1, dy: 1, dz: 1 }).filter(facesCamera);
      for (const f of faces) { pathPoly(f.pts.map(project)); ctx.fillStyle = rgba(colors.faint, 0.5); ctx.fill(); }
    }

    // Gaps auto-place left between delivery places: hatched, so hand placing sees them.
    for (const gap of (plan().gaps || []).filter((p) => p.grid === g.id)) {
      const across = g.door === "left" || g.door === "right";
      const band = across ? [[x0 + gap.at, y0, 0], [x0 + gap.at + 1, y0, 0], [x0 + gap.at + 1, y1, 0], [x0 + gap.at, y1, 0]]
        : [[x0, y0 + gap.at, 0], [x1, y0 + gap.at, 0], [x1, y0 + gap.at + 1, 0], [x0, y0 + gap.at + 1, 0]];
      pathPoly(band.map(project));
      ctx.fillStyle = rgba(colors.ramp, 0.14); ctx.fill();
      ctx.strokeStyle = rgba(colors.ramp, 0.6); ctx.lineWidth = 1; ctx.stroke();
      const steps = across ? l : w;
      for (let i = 0; i <= steps * 2; i++) {
        const t = i / 2;
        if (across) line3([x0 + gap.at, y0 + t, 0.01], [x0 + gap.at + 1, Math.min(y1, y0 + t + 1), 0.01], rgba(colors.ramp, 0.5), 0.8);
        else line3([x0 + t, y0 + gap.at, 0.01], [Math.min(x1, x0 + t + 1), y0 + gap.at + 1, 0.01], rgba(colors.ramp, 0.5), 0.8);
      }
    }

    // A door edge only where the data knows it.
    const door = { rear: [[x0, y0 - 0.18], [x1, y0 - 0.18], [x0 + w / 2, y0 - 0.62]], front: [[x0, y1 + 0.18], [x1, y1 + 0.18], [x0 + w / 2, y1 + 0.62]],
      left: [[x0 - 0.18, y0], [x0 - 0.18, y1], [x0 - 0.7, y0 + l / 2]], right: [[x1 + 0.18, y0], [x1 + 0.18, y1], [x1 + 0.7, y0 + l / 2]] }[g.door];
    if (door) line3([...door[0], 0], [...door[1], 0], colors.ramp, 3.5);
  }

  // ---------- Labels, flat on the screen ----------

  const FONT = '"Barlow Semi Condensed", "Segoe UI", system-ui, sans-serif';
  const overlaps = (r, drawn) => drawn.some((d) => r.x0 < d.x1 && d.x0 < r.x1 && r.y0 < d.y1 && d.y0 < r.y1);

  /** A label on a dark pill at (x, y) (its top left), if it crosses none drawn; returns whether. */
  function tryLabel(text, x, y, font, color, drawn, force) {
    ctx.font = font;
    const w = ctx.measureText(text).width + 8, h = MIN_LABEL_PX + 7;
    const r = { x0: x, y0: y, x1: x + w, y1: y + h };
    if (r.x0 < 2 || r.x1 > vw.w - 2 || r.y0 < 2 || r.y1 > vw.h - 2) { if (!force) return false; }
    if (!force && overlaps(r, drawn)) return false;
    ctx.fillStyle = rgba(colors.bg, 0.78);
    ctx.fillRect(r.x0, r.y0, w, h);
    ctx.fillStyle = color; ctx.textAlign = "left"; ctx.textBaseline = "middle";
    ctx.fillText(text, x + 4, y + h / 2 + 0.5);
    drawn.push(r);
    return true;
  }

  /** Grid names first, then the "gap" and door marks where they fit, then the ship's name. */
  function drawLabels(drawn) {
    ctx.save();
    ctx.setTransform(vw.dpr, 0, 0, vw.dpr, 0, 0);
    const nameFont = `600 ${MIN_LABEL_PX + 1}px ${FONT}`;
    for (const L0 of layout) {
      const { x0, y0, w, l, h, g } = L0;
      const corners = [];
      for (const x of [x0, x0 + w]) for (const y of [y0, y0 + l]) for (const z of [0, h]) corners.push(project([x, y, z]));
      const xs = corners.map((p) => p.x), ys = corners.map((p) => p.y);
      const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys);
      const front = project([x0 + w / 2, y0, 0]);
      ctx.font = nameFont;
      const tw = ctx.measureText(g.label).width + 8, th = MIN_LABEL_PX + 7;
      const spots = [[front.x - tw / 2, maxY + 4], [minX, maxY + 4], [maxX - tw, maxY + 4], [front.x - tw / 2, minY - th - 4],
        [minX - tw - 4, (minY + maxY) / 2 - th / 2], [maxX + 4, (minY + maxY) / 2 - th / 2]];
      for (let k = 1; k < 8; k++) spots.push([front.x - tw / 2, maxY + 4 + k * (th + 2)]);
      const color = autoOff(g) ? colors.faint : colors.fg;
      if (!spots.some(([x, y]) => tryLabel(g.label, x, y, nameFont, color, drawn))) tryLabel(g.label, spots[0][0], spots[0][1], nameFont, color, drawn, true);
    }
    const markFont = `600 ${MIN_LABEL_PX}px ${FONT}`;
    for (const L0 of layout) {
      const { x0, y0, w, l, g } = L0;
      const across = g.door === "left" || g.door === "right";
      for (const gap of (plan().gaps || []).filter((p) => p.grid === g.id)) {
        const p = across ? project([x0 + gap.at + 0.5, y0 + l, 0]) : project([x0 + w, y0 + gap.at + 0.5, 0]);
        if (!tryLabel("gap", p.x + 3, p.y - 2, markFont, colors.ramp, drawn)) tryLabel("gap", p.x - 30, p.y - 20, markFont, colors.ramp, drawn);
      }
      const doorAt = { rear: [x0 + w / 2, y0 - 0.6], front: [x0 + w / 2, y0 + l + 0.6], left: [x0 - 0.7, y0 + l / 2], right: [x0 + w + 0.7, y0 + l / 2] }[g.door];
      if (doorAt) { const p = project([...doorAt, 0]); tryLabel("DOOR", p.x - 18, p.y - 9, markFont, colors.ramp, drawn); }
    }
    drawShipLabel();
    ctx.restore();
  }

  function drawShipLabel() {
    const used = placed().reduce((s, b) => s + b.size, 0);
    const s = view.ship;
    const y = vw.h - freeArea().bottom + 14;
    ctx.textAlign = "left"; ctx.textBaseline = "middle";
    ctx.font = `600 16px ${FONT}`;
    ctx.fillStyle = colors.fg; ctx.fillText(s.name, 12, y);
    ctx.font = `400 ${MIN_LABEL_PX}px ${FONT}`;
    ctx.fillStyle = colors.dim; ctx.fillText(`${s.scu} SCU total · ${L.fmt(used)} placed · ${L.fmt(s.scu - used)} free`, 12, y + 17);
  }

  function onTopOf(b) {
    const top = b.cell.z + b.extent.z;
    return placed().filter((o) => o !== b && o.grid === b.grid && o.cell.z === top && o.cell.x < b.cell.x + b.extent.x && o.cell.x + o.extent.x > b.cell.x && o.cell.y < b.cell.y + b.extent.y && o.cell.y + o.extent.y > b.cell.y);
  }

  // Painter's algorithm: every camera-facing face of every box (and the ghost), far to near.
  function drawSolids() {
    const faces = [];
    for (const b of placed().filter((x) => layoutOf(x.grid))) {
      for (const face of boxFaces(boxBounds(b))) {
        if (facesCamera(face)) faces.push({ face, box: b, style: boxStyle(b, face.side === "top"), isTop: face.side === "top" });
      }
    }
    const ghost = currentGhost();
    if (ghost && layoutOf(ghost.grid)) {
      const g = layoutOf(ghost.grid);
      const bb = { x0: g.x0 + ghost.x, y0: g.y0 + ghost.y, z0: ghost.z, dx: ghost.extent.x, dy: ghost.extent.y, dz: ghost.extent.z };
      for (const face of boxFaces(bb)) if (facesCamera(face)) faces.push({ face, style: ghostStyle(ghost.ok), isTop: false });
    }
    for (const f of faces) {
      f.pts2 = f.face.pts.map(project);
      f.depth = project(centroid(f.face.pts)).z;
    }
    faces.sort((a, b) => b.depth - a.depth);
    const labels = [];
    for (const f of faces) {
      pathPoly(f.pts2);
      ctx.fillStyle = f.style.fill; ctx.fill();
      ctx.strokeStyle = f.style.edge; ctx.lineWidth = f.style.width; ctx.setLineDash(f.style.dash);
      ctx.stroke();
      ctx.setLineDash([]);
      if (f.box && f.isTop && !onTopOf(f.box).length) labels.push(f);
      if (f.box && !f.isTop) pickList.push({ kind: "box", box: f.box, poly: f.pts2, plane: f.face.plane });
    }
    // One label form for every box (the fullest all can show), nearest first; a label that would
    // cross one already drawn is left out. The pointer and the selection line carry the rest.
    labels.sort((a, b) => a.depth - b.depth);
    labelForm = 2;
    for (const f of labels) labelForm = Math.min(labelForm, labelFits(f));
    // A fuller form that would make two labels cross gives way to a shorter one for all.
    while (labelForm > 0 && labelsCross(labels, labelForm)) labelForm--;
    const drawn = [];
    for (const f of labels) drawTopLabel(f, drawn);
    return drawn;
  }

  let labelForm = 2;
  function labelRoom(f) {
    const xs = f.pts2.map((p) => p.x), ys = f.pts2.map((p) => p.y);
    return { w: (Math.max(...xs) - Math.min(...xs)) * 0.55, h: (Math.max(...ys) - Math.min(...ys)) * 0.6 };
  }
  function labelLines(b) {
    const item = itemOf(itemKeyOf(b));
    const tick = ui.contract && isHighlighted(b) ? "✓" : "";
    return [`${tick}${letterOf(b)}${L.fmt(b.size)} ${byShort(b.placed_by)}`, `${L.materialShort(b.material)}→${L.placeShort(item && item.destination.name)}`, `${tick}${letterOf(b)} ${L.fmt(b.size)}`];
  }
  function labelRect(f, form) {
    const xs = f.pts2.map((p) => p.x), ys = f.pts2.map((p) => p.y);
    const cx = xs.reduce((a, b) => a + b) / 4, cy = ys.reduce((a, b) => a + b) / 4;
    const [l1, l2, sh] = labelLines(f.box), w = (t) => ctx.measureText(t).width;
    const tw = form === 2 ? Math.max(w(l1), w(l2)) : form === 1 ? w(l1) : w(sh), th = form === 2 ? 24 : 12;
    return { x0: cx - tw / 2 - 4, x1: cx + tw / 2 + 4, y0: cy - th / 2 - 2, y1: cy + th / 2 + 2 };
  }
  function labelsCross(labels, form) {
    ctx.font = '600 11px "Barlow Semi Condensed", "Segoe UI", system-ui, sans-serif';
    const rs = labels.map((f) => labelRect(f, form));
    return rs.some((r, i) => rs.some((d, j) => j < i && r.x0 < d.x1 && d.x0 < r.x1 && r.y0 < d.y1 && d.y0 < r.y1));
  }
  /** 2: both lines fit, 1: the first line, 0: the short form. */
  function labelFits(f) {
    ctx.font = '600 11px "Barlow Semi Condensed", "Segoe UI", system-ui, sans-serif';
    const room = labelRoom(f), [l1, l2] = labelLines(f.box), w = (t) => ctx.measureText(t).width;
    if (room.w >= Math.max(w(l1), w(l2)) && room.h >= 24) return 2;
    if (room.w >= w(l1) && room.h >= 11) return 1;
    return 0;
  }

  // "you" is Y; a handle shows its words' first letters ("Wingmate 1" is W1).
  const byShort = (by) => (by === "you" ? "Y" : String(by || "?").split(/\s+/).filter(Boolean).map((w) => w[0]).join("").slice(0, 3).toUpperCase());

  // Box top: contract letter, size and who placed it; commodity and destination below when it fits.
  function drawTopLabel(f, drawn) {
    const xs = f.pts2.map((p) => p.x), ys = f.pts2.map((p) => p.y);
    const cx = xs.reduce((a, b) => a + b) / 4, cy = ys.reduce((a, b) => a + b) / 4;
    const room = labelRoom(f);
    const [line1, line2, short] = labelLines(f.box);
    ctx.save();
    ctx.globalAlpha = f.style.labelAlpha;
    ctx.fillStyle = colors.fg;
    ctx.textBaseline = "middle"; ctx.textAlign = "center";
    ctx.font = '600 11px "Barlow Semi Condensed", "Segoe UI", system-ui, sans-serif';
    const w = (t) => ctx.measureText(t).width;
    const fits = (tw, th) => {
      const r = { x0: cx - tw / 2 - 4, x1: cx + tw / 2 + 4, y0: cy - th / 2 - 2, y1: cy + th / 2 + 2 };
      if (drawn.some((d) => r.x0 < d.x1 && d.x0 < r.x1 && r.y0 < d.y1 && d.y0 < r.y1)) return false;
      drawn.push(r);
      return true;
    };
    if (labelForm === 2 && fits(Math.max(w(line1), w(line2)), 24)) {
      ctx.fillText(line1, cx, cy - 6);
      ctx.fillText(line2, cx, cy + 6);
    } else if (labelForm >= 1 && fits(w(line1), 12)) ctx.fillText(line1, cx, cy);
    else if (room.w >= w(short) && room.h >= 9 && fits(w(short), 12)) ctx.fillText(short, cx, cy);
    ctx.restore();
  }


  function collectColumnTops() {
    for (const g of layout) {
      for (let i = 0; i < g.w; i++) {
        for (let j = 0; j < g.l; j++) {
          const z = L.columnHeight(plan(), g.g, i, j);
          const x = g.x0 + i, y = g.y0 + j;
          const poly = [[x, y, z], [x + 1, y, z], [x + 1, y + 1, z], [x, y + 1, z]].map(project);
          pickList.push({ kind: "cell", grid: g.g, cx: i, cy: j, poly, plane: ["z", z] });
        }
      }
    }
  }

  // ---------- Picking ----------

  function insidePoly(poly, x, y) {
    let inside = false;
    for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
      const a = poly[i], b = poly[j];
      if ((a.y > y) !== (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x) inside = !inside;
    }
    return inside;
  }

  function topBoxAt(grid, cx, cy) {
    const h = L.columnHeight(plan(), grid, cx, cy);
    return placed().find((b) => b.grid === grid.id && cx >= b.cell.x && cx < b.cell.x + b.extent.x && cy >= b.cell.y && cy < b.cell.y + b.extent.y && b.cell.z + b.extent.z === h) || null;
  }

  // Front-most polygon under the mouse: distance along the view ray to each candidate's plane.
  function pick(sx, sy) {
    const dir = rayAt(sx, sy);
    let best = null, bestT = Infinity;
    for (const item of pickList) {
      if (!insidePoly(item.poly, sx, sy)) continue;
      const [axis, value] = item.plane;
      const a = AXIS[axis];
      const t = (value - vw.eye[a]) / dir[a];
      if (t > 0 && t < bestT - 1e-6) { bestT = t; best = item; }
    }
    if (!best) return null;
    if (best.kind === "box") return { kind: "box", box: best.box };
    return { kind: "cell", grid: best.grid, cx: best.cx, cy: best.cy, box: topBoxAt(best.grid, best.cx, best.cy) };
  }

  // ---------- Placing queued boxes by hand ----------

  const toolGrid = () => (ui.hover && ui.hover.kind === "cell" ? ui.hover.grid : null);
  const toolTurns = (grid) => L.orientations(ui.tool.size, grid ? grid.cells.h : 99);
  const toolExtent = (grid) => { const t = toolTurns(grid); return t[ui.orient % t.length]; };

  function currentGhost() {
    if (!ui.tool || !ui.hover || ui.hover.kind !== "cell" || !plan()) return null;
    const { grid, cx, cy } = ui.hover;
    const e = toolExtent(grid);
    return L.checkPlacement(plan(), grid, cx - Math.floor((e.x - 1) / 2), cy - Math.floor((e.y - 1) / 2), e, ui.tool.size);
  }

  function placeGhost() {
    const ghost = currentGhost();
    if (!ghost) return;
    if (!ghost.ok) return setMessage("bad", `<b>Refused:</b> ${L.REASONS[ghost.code]}`);
    const t = ui.tool;
    const box = queued().find((b) => itemKeyOf(b) === key(t.entry, t.item) && b.size === t.size);
    if (!box) { ui.tool = null; return refresh(); }
    api.send({ type: "cargo.box.place", box: box.id, grid: ghost.grid, x: ghost.x, y: ghost.y, extent: ghost.extent }, (r) => {
      if (!r) return;
      if (r.refused) return setMessage("bad", `<b>Refused:</b> ${esc(r.refused)}`);
      const e = entryById(t.entry), i = itemOf(key(t.entry, t.item));
      if (queued().filter((b) => itemKeyOf(b) === key(t.entry, t.item) && b.size === t.size).length <= 1) ui.tool = null;
      setMessage("ok", `<b>Placed</b> ${L.fmt(t.size)} SCU ${e && i ? lotTitle(e, i) : ""} by hand. Plan only.`);
    });
  }

  function chooseTool(entry, item, size) {
    const same = ui.tool && ui.tool.entry === entry && ui.tool.item === item && ui.tool.size === size;
    ui.tool = same ? null : { entry, item, size };
    ui.orient = 0;
    ui.selected = null; ui.blockers = [];
    refresh();
  }

  // ---------- Boxes: + and −, removal, auto-place ----------

  function plusBox(entry, item, size) {
    // With no ship known yet the box still records; it waits until a ship is picked.
    if (view.ship && size > shipMaxBox()) {
      return setMessage("bad", `<b>Refused:</b> No room for a ${L.fmt(size)} SCU box (largest box on the ${esc(view.ship ? view.ship.name : "ship")} is ${L.fmt(shipMaxBox())} SCU).`);
    }
    api.send({ type: "cargo.box.add", entry, item, size }, (r) => {
      if (!r) return;
      if (r.refused) return setMessage("bad", `<b>Refused:</b> ${esc(r.refused)}.`);
      const e = entryById(entry), i = itemOf(key(entry, item));
      setMessage("info", `Recorded a ${L.fmt(size)} SCU box for ${e && i ? lotTitle(e, i) : "the item"}. It waits to be placed: press Auto-place or place it by hand.`);
    });
  }

  function answerRemove(r, what) {
    if (!r) return;
    if (r.refused) {
      ui.blockers = r.onTop || [];
      return setMessage("bad", `<b>Refused:</b> ${esc(r.refused)} (${ui.blockers.length} outlined in red).`);
    }
    ui.blockers = [];
    if (r.removed === ui.selected) ui.selected = null;
    if (r.removed) setMessage("ok", r.queued ? `<b>Removed</b> a queued ${what}.` : `<b>Removed</b> ${what} from the plan.`);
  }

  // The queue first; a placed box only when nothing sits on it.
  function minusBox(entry, item, size) {
    const e = entryById(entry), i = itemOf(key(entry, item));
    api.send({ type: "cargo.box.minus", entry, item, size }, (r) => answerRemove(r, `${L.fmt(size)} SCU box (${e && i ? lotTitle(e, i) : ""})`));
  }

  function removeSelected() {
    const b = placed().find((x) => x.id === ui.selected);
    if (!b) return;
    const e = entryById(b.item.entry), i = itemOf(itemKeyOf(b));
    api.send({ type: "cargo.box.remove", box: b.id }, (r) => answerRemove(r, `${L.fmt(b.size)} SCU box (${e && i ? lotTitle(e, i) : ""})`));
  }

  function runAutoPlace() {
    ui.tool = null;
    api.send({ type: "cargo.autoplace" }, (r) => {
      if (!r) return;
      const gaps = r.gapsDropped ? ` ${r.gapsDropped} of ${r.gaps} gaps dropped: not enough room.` : r.gaps ? ` A gap between each delivery place.` : "";
      const off = r.offScu ? ` ${L.fmt(r.offScu)} SCU of grid space is switched off for auto-place.` : "";
      if (r.unplaced) {
        const sizes = [...new Set(r.stuckSizes)].sort((a, b) => b - a).map(L.fmt).join(", ");
        return setMessage("bad", `<b>Placed ${r.placed}.</b> No room for a ${sizes} SCU box: ${r.unplaced} left in the queue.${gaps}${off}`);
      }
      setMessage("ok", `<b>Auto-placed ${r.placed} boxes</b> under the support rule.${gaps}${off} Plan only.`);
    });
  }

  function setMessage(kind, html) {
    ui.message = { kind, html };
    refresh();
  }

  // ---------- Share to CIC (design 2026-12-20-contract-board-design.md sections 1 and 6) ----------

  const { CONSENT, TICK, TICK_LINE } = window.HP_BOARD_TEXT;
  const board = () => (view && view.board) || null;
  const boardAsks = (only) => (window.HP_BOARD ? window.HP_BOARD.asksHtml(only) : "");

  function shareBadge(e) {
    const st = e.mine && e.board ? e.board.state : "off";
    if (st === "shared") return '<span class="hb-badge" title="On the contract board on CIC">on CIC</span>';
    if (st === "changed") return '<span class="hb-badge changed" title="Edited since it was shared: Update CIC sends the edit">changed</span>';
    if (st === "removed") return '<span class="hb-badge removed" title="Removed from the board by an admin">removed</span>';
    if (st === "refused") return `<span class="hb-badge removed" title="${esc(L.shareRefused(e.board.refused))}">not shared</span>`;
    return "";
  }

  function shareHtml(e) {
    const b = board();
    if (!e.mine || !e.board || !b) return "";
    const ready = b.availability === "ready";
    const id = esc(e.id);
    const why = ready ? "" : esc(b.reason || "Needs a CIC server");
    const full = ready && e.board.state !== "shared" && e.board.state !== "changed" && b.count >= b.max;
    const press = (word) => `<button class="btn2 small pri" data-act="share" data-id="${id}" ${ready && !full ? "" : "disabled"} title="${full ? `At most ${b.max} contracts can be shared at once` : why}">${word}</button>`;
    const stop = `<button class="btn2 small" data-act="unshare" data-id="${id}">Stop sharing</button>`;
    const reason = why ? `<span class="note">${why}</span>` : full ? `<span class="note">At most ${b.max} contracts can be shared at once: stop sharing one first.</span>` : "";
    let body;
    if (e.board.state === "shared") {
      const head = ready ? "<b>Shared to CIC.</b> Loaded and delivered marks go by themselves." : "<b>Shared, not on the board now.</b> It goes back on when this CIC can show contracts.";
      body = `<div class="hb-state shared"><span class="hb-who">${head}${b.location ? " Your location and heading go with it." : ""}</span>${stop}</div>${reason}`;
    } else if (e.board.state === "changed") {
      body = `<div class="hb-state changed"><span class="hb-who"><b>Changed since shared.</b> Loaded and delivered marks still go by themselves.</span>${press("Update CIC")}${stop}</div>${reason}`;
    } else if (e.board.state === "refused") {
      body = `<div class="hb-state refused"><span class="hb-who"><b>${esc(L.shareRefused(e.board.refused))}.</b> Share to CIC tries again.</span>${press("Share to CIC")}</div>${reason}`;
    } else if (e.board.state === "removed") {
      body = `<div class="hb-state"><span class="hb-who"><b>Removed from the board by an admin.</b> Not shared. Fix it if needed, then share again.</span>${press("Share to CIC")}</div>${reason}`;
    } else {
      body = `<div class="acts">${press("Share to CIC")}<span class="note">${why || "Off until pressed. Press again to stop sharing."}</span></div>`;
    }
    return `<div class="hb-share">${boardAsks(e.id)}${body}</div>`;
  }

  function openShare(id) {
    const b = board();
    ui.share = { entry: id, tick: b ? b.location !== false : true };
    renderShare();
  }

  function renderShare() {
    const el = $("cg-share");
    const e = ui.share && entryById(ui.share.entry);
    const b = board();
    el.hidden = !e || !b;
    if (el.hidden) { ui.share = null; return; }
    const update = e.board && e.board.state === "changed";
    el.innerHTML = `<div class="box" role="dialog" aria-label="Share to CIC">
      <h3>${update ? "Update CIC" : "Share to CIC"}: ${label(e)}</h3>
      ${b.consentSeen ? "" : `<p>${esc(CONSENT)}</p>`}
      ${update ? "<p>Sends the contract as it is now to the same row on the board.</p>" : ""}
      <label><input type="checkbox" id="cg-sharetick" ${ui.share.tick ? "checked" : ""}><span><b>${TICK}</b><small>${TICK_LINE}</small></span></label>
      <div class="acts"><button class="btn2" id="cg-sharecancel">Cancel</button><button class="btn2 pri" id="cg-sharego">${update ? "Update CIC" : "Share"}</button></div></div>`;
    $("cg-sharetick").addEventListener("change", (ev) => { ui.share.tick = ev.target.checked; });
    $("cg-sharecancel").addEventListener("click", () => { ui.share = null; renderShare(); });
    $("cg-sharego").addEventListener("click", () => {
      const { entry, tick } = ui.share;
      ui.share = null;
      renderShare();
      api.send({ type: "cargo.share", entry, location: tick }, (r) => {
        if (r && r.problems && r.problems.length) setMessage("bad", esc(r.problems[0]));
        else setMessage("ok", `<b>${label(e)}</b> is on the board on CIC.`);
      });
    });
  }

  function loadedHtml(e, i) {
    if (!e.mine || L.isDone(e)) return "";
    if (i.delivered) return '<div class="hb-loaded"><span class="on">Delivered ✓</span></div>';
    const attrs = `data-act="loaded" data-entry="${esc(e.id)}" data-item="${i.id}"`;
    return i.loaded
      ? `<div class="hb-loaded"><button class="btn2 small" ${attrs} title="Your tap: undo if it is not aboard yet">Loaded ✓ · undo</button></div>`
      : `<div class="hb-loaded"><button class="btn2 small pri" ${attrs} title="Tap when this step's cargo is aboard">Loaded</button><span class="st">your tap, one per step</span></div>`;
  }

  // ---------- Contract panel ----------

  function setPanel(mode) {
    ui.panel = mode;
    refresh();
  }

  function selectContract(id) {
    const e = entryById(id);
    if (!e) return;
    ui.contract = id; ui.lot = null;
    ui.selected = null; ui.blockers = [];
    ui.panel = "expanded";
    ui.message = { kind: "info", html: `${label(e)}: its boxes are highlighted and ticked; other boxes are faded.` };
    refresh();
  }

  function closeExpanded(to) {
    ui.contract = null; ui.lot = null; ui.add = null; ui.pick = null;
    ui.panel = to;
    refresh();
  }

  function markHtml(e) {
    const m = L.recordMark(e);
    return m ? `<span class="mark ${m.cls}" title="${m.text}">${m.glyph}</span>` : "";
  }

  function renderPanel() {
    const el = $("cg-panel");
    el.className = "cpanel " + (ui.panel === "add" ? "expanded" : ui.panel);
    const order = L.orderEntries(entries(), view.routed);
    const stripRows = order.map((e) => `<button class="srow" style="--c:${entryColor(e)}" data-act="select" data-id="${esc(e.id)}"
        title="${label(e)} (${ownerName(e)}): ${L.fmt(L.delivered(e))} of ${L.fmt(L.needed(e))} SCU delivered">
        <span class="ord">${esc(e.letter)}</span><span class="fill">${L.isDone(e) ? "✓ done" : `${L.fmt(L.delivered(e))}/${L.fmt(L.needed(e))}`}</span>${L.isDone(e) ? "" : markHtml(e) || '<span class="mark"></span>'}
        ${L.stepsText(e) ? `<span class="ssteps">${L.stepsText(e)}</span>` : ""}</button>`).join("");
    const strip = `<div class="strip">
        <div class="stripbtns"><button class="iconbtn" data-act="open" title="Back to contracts">←</button><button class="iconbtn" data-act="closestrip" title="Close: clear the highlight">✕</button></div>
        <span class="vert">Contracts</span>
        ${stripRows}
        <span class="foot-note" title="Letters stay with their contract when the list reorders to the route">letter = contract · delivered / needed; mark = boxes recorded; next step = route</span>
      </div>`;
    const body = ui.panel === "add" ? addHtml() : ui.panel === "expanded" && entryById(ui.contract) ? expandedHtml() : normalHtml(order);
    el.innerHTML = strip + `<div class="full">${body}</div>`;
    el.querySelectorAll("[data-act]").forEach((b) => b.addEventListener("click", onPanelAction));
    el.querySelectorAll("select[data-field]").forEach((s) => s.addEventListener("change", onPickPlace));
    el.querySelectorAll("input[data-cardsearch]").forEach(bindCardSearch);
    el.querySelectorAll("select[data-cardbody]").forEach((sel) => sel.addEventListener("change", () => {
      if (!sel.value) return;
      const d = sel.dataset;
      api.send({ type: "cargo.place.body", text: d.text, body: sel.value, entry: d.entry, item: Number(d.item), field: d.cardbody });
    }));
    if (ui.panel === "add") { bindAddInputs(); bindSnipZone(); }
    bindItemForm();
  }

  function onPanelAction(e) {
    e.stopPropagation();
    ui.orderNote = false;
    const el = e.currentTarget;
    const act = el.dataset.act;
    const send = (msg) => api.send(msg, () => refresh());
    if (act === "open") setPanel("normal");
    else if (act === "collapse") setPanel("collapsed");
    else if (act === "closestrip") closeExpanded("collapsed");
    else if (act === "back") closeExpanded("normal");
    else if (act === "close") closeExpanded("collapsed");
    else if (act === "select") selectContract(el.dataset.id);
    else if (act === "add") openAdd();
    else if (act === "markdone") markDone(el.dataset.id);
    else if (act === "share") openShare(el.dataset.id);
    else if (act === "unshare") send({ type: "cargo.unshare", entry: el.dataset.id });
    else if (act === "loaded") send({ type: "cargo.loaded", entry: el.dataset.entry, item: Number(el.dataset.item) });
    else if (act === "dismissshare") send({ type: "cargo.share.dismiss", entry: el.dataset.id });
    else if (act === "clear") clearContract(el.dataset.id);
    else if (act === "ask") api.send({ type: "contract.answerTracked", entry: el.dataset.id || null });
    else if (["addtab", "capture", "addsubmit", "additem", "samepick", "pickres"].includes(act)) onAddAction(act, el);
    else if (act === "route") openRoute();
    else if (act === "rowadditem") { selectContract(el.dataset.id); onItemAction("itemnew", el); }
    else if (["itemnew", "itemedit", "itemremove", "itemsave", "itemcancel", "itempick", "commpick"].includes(act)) onItemAction(act, el);
    else if (act === "lot") { ui.lot = ui.lot === el.dataset.lot ? null : el.dataset.lot; refresh(); }
    else if (act === "plus") plusBox(el.dataset.entry, Number(el.dataset.item), Number(el.dataset.scu));
    else if (act === "minus") minusBox(el.dataset.entry, Number(el.dataset.item), Number(el.dataset.scu));
    else if (act === "confirm") send({ type: "cargo.place.confirm", entry: el.dataset.entry, item: Number(el.dataset.item), field: el.dataset.field });
    else if (act === "same") send({ type: "cargo.place.same", entry: el.dataset.entry, item: Number(el.dataset.item) });
    else if (act === "cardpick") {
      ui.pick = null;
      api.send({ type: "cargo.place.pick", entry: el.dataset.entry, item: Number(el.dataset.item), field: el.dataset.field, place: el.dataset.id }, () => refresh());
    }
  }

  function markDone(id) {
    const e = entryById(id);
    api.send({ type: "cargo.done", entry: id }, (r) => {
      if (!r || (r.problems && r.problems.length)) return;
      if (ui.contract === id) { ui.contract = null; ui.lot = null; ui.panel = "normal"; }
      setMessage("ok", `<b>${label(e)}</b> marked done. Its boxes left the grid; it stays listed until you clear it.`);
    });
  }

  function clearContract(id) {
    const e = entryById(id);
    api.send({ type: "cargo.clear", entry: id }, (r) => {
      if (!r || (r.problems && r.problems.length)) return;
      if (ui.contract === id) { ui.contract = null; ui.lot = null; ui.panel = "normal"; }
      setMessage("info", `Cleared ${label(e)} from the ledger.`);
    });
  }

  function pickupsText(e) {
    return [...new Set(e.items.map((i) => i.pickup.name).filter(Boolean))].map(esc).join(", ");
  }

  /** On a direct connection to a game on another PC there is no game log and no capture here. */
  const direct = () => typeof gameConn !== "undefined" && Boolean(gameConn) && gameConn.local === false;
  /** A contract known only in part: telemetry gives the current objective alone. */
  function partialHtml(e, onRow) {
    const total = e.objectivesTotal || 0, known = e.items.length;
    if (L.isDone(e) || total <= known) return "";
    if (onRow && e.mine) {
      return `<div class="state unconf partial">${known} of ${total} deliveries known · <button class="linkbtn" data-act="rowadditem" data-id="${esc(e.id)}">+ Add item</button> for the rest${direct() ? "" : ", or capture or paste the contract page"}</div>`;
    }
    const how = direct()
      ? "add the rest with + Add item (the game log and capture are on the game PC; companion mode there reads every objective)"
      : "add the rest with + Add item, or capture or paste the contract page";
    return `<div class="state unconf partial">${known} of ${total} deliveries known · ${how}</div>`;
  }

  const doneByText = { player: "marked by you", telemetry: "from telemetry", log: "from the game log" };

  function contractStateHtml(e) {
    return partialHtml(e, true) + contractStateCore(e);
  }

  function contractStateCore(e) {
    if (L.isDone(e)) {
      return `<div class="state donerow"><span class="done">✓ Done</span> <span class="dim">${doneByText[e.doneBy] || ""}</span>
        ${e.mine ? `<button class="btn2 small" data-act="clear" data-id="${esc(e.id)}">Clear</button>` : ""}</div>`;
    }
    const extra = e.state === "untracked" ? '<div class="state">Untracked or abandoned: the game did not say. Mark done or Clear when you know.</div>'
      : e.state === "expired" ? `<div class="state unconf">Its time ran out · ${e.mine ? `<button class="btn2 small" data-act="clear" data-id="${esc(e.id)}">Clear</button>` : "offered for clearing"}</div>`
      : e.state === "looksComplete" ? '<div class="state">Looks complete: every objective shown is done.</div>' : "";
    if (!L.isConfigured(e)) {
      const here = view.here && view.here.place;
      const away = e.items.some((i) => i.pickup.place !== here) && pickupsText(e) ? ` · pickup at ${pickupsText(e)}` : "";
      return `<div class="state"><span class="unconf">! not configured${away}</span></div>${extra}`;
    }
    const recorded = e.items.filter((i) => i.recorded > 0).length;
    return `<div class="state">Boxes recorded for ${recorded} of ${e.items.length} items${recorded < e.items.length ? " · the rest pending pickup" : ""}</div>${extra}`;
  }

  function shareHintHtml(e) {
    const st = L.shareState(e, view.eventMode);
    if (!st) return "";
    if (!e.mine) return `<div class="sharequiet">${esc(e.letter)} · share coming (${ownerName(e)})</div>`;
    const x = `<button class="linkbtn x" data-act="dismissshare" data-id="${esc(e.id)}" title="Dismiss">×</button>`;
    const note = '<div class="hintnote">A hint only: Hardpoint does nothing in the game.</div>';
    if (st === "late") return `<div class="sharehint late"><b>May be too late to share</b> <span class="dim">· a drop was delivered first</span>${x}${note}</div>`;
    return `<div class="sharehint"><b>Share in game now, before you unload</b> <span class="dim">· first drop-off, all boxes aboard</span>${x}${note}</div>`;
  }

  function askHtml() {
    const a = view.ask;
    if (!a) return "";
    const choices = a.candidates.map((c) => `<button class="btn2 small" data-act="ask" data-id="${esc(c.id)}">${esc(c.letter)} · ${esc(c.title)}</button>`).join("");
    return `<div class="ordernote">Telemetry tracks “${esc(a.title)}”. Is it a contract already listed?<div class="askrow">${choices}<button class="btn2 small" data-act="ask" data-id="">A new contract</button></div></div>`;
  }

  function normalHtml(order) {
    const rows = order.map((e) => {
      const lots = e.items.map((i) => `${lotTitle(e, i)} (${L.fmt(i.total || 0)})`).join("<br>");
      const need = L.needed(e) || 1;
      return `<div class="crow${ui.contract === e.id ? " on" : ""}" style="--c:${entryColor(e)}" data-act="select" data-id="${esc(e.id)}">
        <div class="top"><span class="ord">${esc(e.letter)}</span><span class="name">${esc(shortName(e))} <span class="owner">· ${ownerName(e)}</span>${L.stepsText(e) ? ` <span class="steps">· ${L.stepsText(e)}</span>` : ""}${shareBadge(e)}</span><span class="prog" title="SCU delivered">${L.fmt(L.delivered(e))}/${L.fmt(L.needed(e))}</span>${markHtml(e)}</div>
        <div class="sub">${lots || '<span class="dim">no cargo lines yet</span>'}</div>
        <div class="pbar"><i style="width:${(L.delivered(e) / need) * 100}%"></i></div>
        ${contractStateHtml(e)}
        ${shareHintHtml(e)}
      </div>`;
    }).join("");
    const orderNote = view.routed ? "Order follows the route stops." : "Listed in contract order. After ROUTE the order follows the stops.";
    const anyDone = entries().some(L.isDone);
    const empty = entries().length ? "" : '<p class="reading">No contracts yet. Track one in the game, or add one with + Add contract.</p>';
    return `<div class="phead"><h2>Contracts (${entries().length})</h2>
        <button class="addbtn" data-act="add" title="Add a contract from the contract page or by hand">+ Add contract</button>
        <button class="iconbtn" data-act="collapse" title="Collapse panel">›</button>
        <button class="iconbtn" data-act="collapse" title="Close">✕</button></div>
      <div class="pbody">${boardAsks()}${askHtml()}${ui.orderNote ? '<div class="ordernote">↻ Order updated to the route</div>' : ""}${rows}${empty}
        <p class="reading">Top right: SCU delivered. Letters name contracts and stay with them; numbers are route steps. ${orderNote}${anyDone ? "<br>Done contracts are kept across restarts until you clear them." : ""}</p></div>
      <div class="pfoot"><button class="route-btn" data-act="route">ROUTE</button></div>`;
  }

  // The objective as the game words it: a bare system until the game names the place.
  const gameDest = (i) => (i.destination.source === "game" ? i.destination.text : i.destinationSystem ? `${i.destinationSystem} System` : i.destination.text || "a place not named yet");
  const systemOnly = (i) => i.destination.source !== "game" && Boolean(i.destinationSystem);

  function objectiveHtml(e, i) {
    const chk = i.recorded > 0 ? L.amountCheck(i) : null;
    const body = !systemOnly(i) && i.destination.desc && i.destination.name ? i.destination.desc.replace(i.destination.name, "").trim() : "";
    return `<li><span class="game">Deliver ${L.fmt(i.done || 0)}/${L.fmt(i.total || 0)} SCU of ${esc(i.commodity)} to ${esc(gameDest(i))}</span>${systemOnly(i) ? '<span class="nodest" title="destination not named by the game yet">*</span>' : ""}${body ? `<span class="body">${esc(body)}</span>` : ""}
      <span class="rec">${chk ? `<span class="chk ${chk.cls}">${chk.text}</span>` : "no boxes yet"}</span></li>`;
  }

  function expandedHtml() {
    const e = entryById(ui.contract);
    return `<div class="phead">
        <button class="iconbtn" data-act="back" title="Back to contracts">←</button>
        <h2>Configure contract</h2>
        <button class="iconbtn" data-act="close" title="Close">✕</button></div>
      <div class="pbody">
        <div class="xhead"><span class="title" style="box-shadow:inset 4px 0 0 ${entryColor(e)};padding-left:10px">✓ ${label(e)} <span class="owner">· ${ownerName(e)}</span></span>
          ${L.isConfigured(e) ? "" : '<span class="state unconf">! not configured</span>'}
          ${L.isDone(e) || !e.mine ? "" : `<button class="btn2 small" data-act="markdone" data-id="${esc(e.id)}" title="Use when the game shows the contract complete">Mark done</button>`}
          ${e.mine ? `<button class="btn2 small" data-act="clear" data-id="${esc(e.id)}">Clear</button>` : ""}</div>
        <div class="ctitle">${esc(e.plainTitle || e.title)}${e.titleFrom && e.titleTo ? ` | ${esc(e.titleFrom)} &gt; ${esc(e.titleTo)}` : ""}</div>
        ${shareHtml(e)}
        <div class="meta">Pickup per item below (you are at ${esc(hereName())})</div>
        <h3 id="cg-objhead">Objectives <span class="hint">as the game sends them</span></h3>
        <ul class="objectives">${e.items.map((i) => objectiveHtml(e, i)).join("")}</ul>
        ${e.items.some(systemOnly) ? '<p class="nodest-note"><span class="nodest">*</span> destination not named by the game yet: a bare system name is never a place.</p>' : ""}
        ${e.manual ? "" : '<p class="nodest-note">Telemetry shows only the top objective; the others update as each becomes the top one.</p>'}
        <h3>Cargo given by the game <span class="hint">record the boxes you were given; click a title to highlight</span></h3>
        ${partialHtml(e)}
        <div class="cards">${e.items.map((i, n) => (ui.itemForm && ui.itemForm.item === i.id && ui.itemForm.entry === e.id ? itemFormHtml(e) : lotCardHtml(e, i, n))).join("")}${ui.itemForm && ui.itemForm.entry === e.id && ui.itemForm.item == null ? itemFormHtml(e) : ""}</div>
        ${e.mine && !ui.itemForm ? `<button class="addbtn additem" data-act="itemnew" data-id="${esc(e.id)}">+ Add item</button>` : ""}
      </div>
      <div class="pfoot"><button class="route-btn" data-act="route">ROUTE</button></div>`;
  }

  /** The places offered in a card's picker: those the ledger uses, here, and the title's. */
  function pickerPlaces(field) {
    const seen = new Map();
    const add = (id, name) => { if (id && !seen.has(id)) seen.set(id, name); };
    for (const e of entries()) for (const i of e.items) { add(i.pickup.place, i.pickup.name); add(i.destination.place, i.destination.name); }
    if (view.here) add(view.here.place, view.here.name);
    add(field.place, field.name);
    return [...seen].sort((a, b) => a[1].localeCompare(b[1]));
  }

  function placeSelect(e, i, fieldName) {
    const field = i[fieldName];
    const k = `${key(e.id, i.id)}:${fieldName}`;
    if (ui.pick === k) {
      return `<div class="fsearch cardsearch"><input data-cardsearch="${esc(k)}" placeholder="Search places" autocomplete="off"><div class="results" id="cg-res-${esc(k)}"></div></div>`;
    }
    const opts = pickerPlaces(field).map(([id, name]) => `<option value="${esc(id)}"${field.place === id ? " selected" : ""}>${esc(name)}</option>`).join("");
    const none = field.place ? "" : `<option value="" selected>${esc(field.text || "not set")}</option>`;
    return `<select data-entry="${esc(e.id)}" data-item="${i.id}" data-field="${fieldName}" title="${esc(field.desc || field.name || (fieldName === "pickup" ? "Pickup" : "Destination"))}" ${e.mine ? "" : "disabled"}>${none}${opts}<option value="@search">Search all places…</option></select>`;
  }

  function onPickPlace(ev) {
    ui.orderNote = false;
    const s = ev.target;
    if (s.value === "@search") { ui.pick = `${key(s.dataset.entry, s.dataset.item)}:${s.dataset.field}`; refresh(); const inp = document.querySelector("[data-cardsearch]"); if (inp) inp.focus(); return; }
    if (!s.value) return;
    api.send({ type: "cargo.place.pick", entry: s.dataset.entry, item: Number(s.dataset.item), field: s.dataset.field, place: s.value });
  }

  function bindCardSearch(inp) {
    loadPlaces();
    const k = inp.dataset.cardsearch;
    const parts = k.split(":"), field = parts.pop(), item = parts.pop(), entry = parts.join(":");
    inp.addEventListener("input", () => {
      const res = document.getElementById(`cg-res-${k}`);
      const hits = places ? L.searchPlaces(places, inp.value) : [];
      res.innerHTML = hits.length ? hits.map((p) => `<button data-act="cardpick" data-entry="${esc(entry)}" data-item="${esc(item)}" data-field="${field}" data-id="${esc(p.id)}">${esc(p.desc)}</button>`).join("") : inp.value ? '<div class="nohit">No place matches</div>' : "";
      res.querySelectorAll("[data-act]").forEach((b) => b.addEventListener("click", onPanelAction));
    });
    inp.addEventListener("keydown", (ev) => { if (ev.key === "Escape") { ui.pick = null; refresh(); } });
  }

  function placeStateHtml(e, i, fieldName) {
    const f = i[fieldName];
    if (!f.place && f.text && !(fieldName === "destination" && i.destinationSystem && f.source !== "game")) {
      return e.mine
        ? `<span class="pstate sug unknown">place not known · ${bodySelect(`data-cardbody="${fieldName}" data-entry="${esc(e.id)}" data-item="${i.id}" data-text="${esc(f.text)}"`)}</span>`
        : '<span class="pstate sug">place not known</span>';
    }
    const st = L.placeState(i[fieldName]);
    const tip = i[fieldName].desc ? ` title="${esc(i[fieldName].desc)}"` : "";
    if (st.confirm && e.mine) return `<span class="pstate sug">from title · <button class="linkbtn" data-act="confirm" data-entry="${esc(e.id)}" data-item="${i.id}" data-field="${fieldName}">confirm</button></span>`;
    return `<span class="pstate ${st.cls}"${tip}>${esc(st.text)}</span>`;
  }

  function lotCardHtml(e, i, index) {
    const max = shipMaxBox();
    const mine = (b) => itemKeyOf(b) === key(e.id, i.id);
    const recordedSizes = [...placed(), ...queued()].filter(mine).map((b) => b.size);
    const rows = L.cardSizes(e, recordedSizes).map((scu) => {
      const n = [...placed(), ...queued()].filter((b) => mine(b) && b.size === scu).length;
      const waiting = queued().filter((b) => mine(b) && b.size === scu).length;
      const over = Boolean(view.ship) && scu > max;
      const attrs = `data-entry="${esc(e.id)}" data-item="${i.id}" data-scu="${scu}"`;
      return `<tr class="${over ? "over" : ""}" title="${over ? `Larger than this ship's largest box (${L.fmt(max)} SCU)` : ""}">
        <td>${L.fmt(scu)} SCU</td><td class="n">${n}</td><td class="q">${waiting ? `${waiting} to place` : ""}</td>
        <td class="b"><button class="pm" data-act="minus" ${attrs} title="Remove one">−</button>
        <button class="pm" data-act="plus" ${attrs} title="Add one">+</button></td></tr>`;
    }).join("");
    const chk = i.recorded > 0 ? L.amountCheck(i) : null;
    const k = key(e.id, i.id);
    return `<div class="mcard${ui.lot === k ? " on" : ""}">
      <div class="mhead"><button class="mt" data-act="lot" data-lot="${esc(k)}" title="Highlight only these boxes">${ui.lot === k ? "✓ " : ""}${lotTitle(e, i)}</button>
        ${i.byPlayer && e.mine ? `<button class="linkbtn" data-act="itemedit" data-entry="${esc(e.id)}" data-item="${i.id}" title="Correct the commodity or SCU">edit</button><button class="linkbtn" data-act="itemremove" data-entry="${esc(e.id)}" data-item="${i.id}" title="Remove this item and its boxes">remove</button>` : ""}
        ${index && e.mine ? `<button class="linkbtn same" data-act="same" data-entry="${esc(e.id)}" data-item="${i.id}" title="Copy pickup and destination from the card above">same as above</button>` : ""}</div>
      <div class="places">
        <span class="pl">Pickup</span><div class="pv">${placeSelect(e, i, "pickup")}${placeStateHtml(e, i, "pickup")}</div>
        <span class="pl">Dest.</span><div class="pv">${placeSelect(e, i, "destination")}${placeStateHtml(e, i, "destination")}</div>
      </div>
      ${i.destination.gameSays ? `<p class="nodest-note">The game now says ${esc(i.destination.gameSays)}.</p>` : ""}
      <table>${rows}</table>
      <div class="tot ${chk ? "chk " + chk.cls : ""}">${chk ? chk.text : `0 of ${L.fmt(i.total || 0)} SCU · nothing recorded yet`}</div>
      ${loadedHtml(e, i)}</div>`;
  }

  // ---------- Add item: on any contract card ----------

  let commodities = null;
  function loadCommodities() {
    if (commodities) return;
    commodities = [];
    api.send({ type: "cargo.commodities" }, (r) => { if (r && r.commodities) commodities = r.commodities; });
  }
  /** Commodity names holding the text, names starting with it first. A name not listed can still be typed. */
  function searchCommodities(q) {
    const s = q.trim().toLowerCase();
    if (!s || !commodities) return [];
    return commodities.filter((n) => n.toLowerCase().includes(s)).sort((a, b) => (a.toLowerCase().startsWith(s) ? 0 : 1) - (b.toLowerCase().startsWith(s) ? 0 : 1)).slice(0, 6);
  }
  const commResults = (q, attrs) => searchCommodities(q).map((n) => `<button data-act="commpick" ${attrs} data-name="${esc(n)}">${esc(n)}</button>`).join("");

  function itemFormHtml(e) {
    const f = ui.itemForm;
    const editing = f.item != null;
    const place = (field, labelText) => {
      const q = field === "pickup" ? f.pq : f.dq;
      const hits = f.search === field && places ? L.searchPlaces(places, q) : [];
      return `<div class="fsearch"><label class="grow">${labelText}<input data-itemsearch="${field}" value="${esc(q)}" placeholder="Search places" autocomplete="off"></label>
        <div class="results">${hits.map((p) => `<button data-act="itempick" data-field="${field}" data-id="${esc(p.id)}" data-desc="${esc(p.desc)}">${esc(p.desc)}</button>`).join("")}</div></div>`;
    };
    return `<div class="mcard itemform"><div class="mhead"><span class="mt">${editing ? "Correct the item" : "Add item"}</span></div>
      <div class="frow"><div class="fsearch grow"><label class="grow">Commodity<input data-itemfield="commodity" value="${esc(f.commodity)}" placeholder="Search commodities" autocomplete="off"></label>
        <div class="results" id="cg-commres">${f.search === "commodity" ? commResults(f.commodity, "") : ""}</div></div>
        <label class="scu">SCU<input data-itemfield="scu" value="${esc(f.scu)}" inputmode="numeric"></label></div>
      ${editing ? '<p class="note">Its pickup and drop-off are changed on the card.</p>' : `${place("pickup", "Collect from")}${place("dest", "Deliver to")}`}
      <div class="factions"><button class="route-btn" data-act="itemsave" data-id="${esc(e.id)}">${editing ? "Save" : "Add item"}</button><button class="btn2" data-act="itemcancel">Cancel</button></div></div>`;
  }

  function onItemAction(act, el) {
    const f = ui.itemForm;
    // A pick or a save redraws the panel, which a focused field would otherwise hold back.
    if (document.activeElement && $("cg-panel").contains(document.activeElement)) document.activeElement.blur();
    if (act === "itemnew") { loadPlaces(); loadCommodities(); ui.itemForm = { entry: el.dataset.id, item: null, commodity: "", scu: "", pickup: null, dest: null, pq: "", dq: "", search: null }; return refresh(); }
    if (act === "itemedit") {
      loadCommodities();
      const i = itemOf(key(el.dataset.entry, el.dataset.item));
      ui.itemForm = { entry: el.dataset.entry, item: Number(el.dataset.item), commodity: i.commodity, scu: String(i.total || ""), search: null };
      return refresh();
    }
    if (act === "itemremove") {
      const i = itemOf(key(el.dataset.entry, el.dataset.item));
      return api.send({ type: "cargo.item.remove", entry: el.dataset.entry, item: Number(el.dataset.item) }, (r) => { if (r && r.problems && !r.problems.length) setMessage("ok", `<b>Removed</b> ${esc(i ? i.commodity : "the item")} and its boxes.`); });
    }
    if (act === "itemcancel") { ui.itemForm = null; return refresh(); }
    if (act === "commpick") { f.commodity = el.dataset.name; f.search = null; return refresh(); }
    if (act === "itempick") { f[el.dataset.field] = el.dataset.id; f[el.dataset.field === "pickup" ? "pq" : "dq"] = el.dataset.desc; f.search = null; return refresh(); }
    if (act === "itemsave") {
      const scu = Number(f.scu);
      if (!f.commodity.trim() || !(scu > 0)) return setMessage("bad", "<b>Not added:</b> an item needs its commodity and SCU.");
      const msg = f.item != null
        ? { type: "cargo.item.edit", entry: f.entry, item: f.item, commodity: f.commodity.trim(), scu }
        : { type: "cargo.item.add", entry: f.entry, commodity: f.commodity.trim(), scu, pickup: f.pickup, destination: f.dest };
      api.send(msg, (r) => {
        if (!r || (r.problems && r.problems.length)) return;
        const what = f.commodity.trim();
        ui.itemForm = null;
        setMessage("ok", f.item != null ? `<b>Saved</b> ${esc(what)}.` : `<b>Added</b> ${esc(what)} ${L.fmt(scu)} SCU. Record its boxes with + when the game gives them.`);
      });
    }
  }

  function bindItemForm() {
    const f = ui.itemForm;
    if (!f) return;
    const el = $("cg-panel");
    el.querySelectorAll("input[data-itemfield]").forEach((inp) => inp.addEventListener("input", () => {
      f[inp.dataset.itemfield] = inp.value;
      if (inp.dataset.itemfield === "commodity") {
        f.search = "commodity";
        const res = $("cg-commres");
        res.innerHTML = commResults(inp.value, "");
        res.querySelectorAll("[data-act]").forEach((b) => b.addEventListener("click", onPanelAction));
      }
    }));
    el.querySelectorAll("input[data-itemsearch]").forEach((inp) => inp.addEventListener("input", () => {
      const field = inp.dataset.itemsearch;
      f[field === "pickup" ? "pq" : "dq"] = inp.value;
      f[field] = null;
      f.search = field;
      const res = inp.closest(".fsearch").querySelector(".results");
      const hits = places ? L.searchPlaces(places, inp.value) : [];
      res.innerHTML = hits.map((p) => `<button data-act="itempick" data-field="${field}" data-id="${esc(p.id)}" data-desc="${esc(p.desc)}">${esc(p.desc)}</button>`).join("") || (inp.value ? '<div class="nohit">No place matches</div>' : "");
      res.querySelectorAll("[data-act]").forEach((b) => b.addEventListener("click", onPanelAction));
    }));
  }

  // ---------- Add contract: from the contract page, or by hand ----------

  function loadPlaces() {
    if (places) return;
    places = [];
    api.send({ type: "cargo.places" }, (r) => { if (r && r.places) places = r.places; });
    api.send({ type: "cargo.bodies" }, (r) => { if (r && r.bodies) { bodies = r.bodies; refresh(); } });
  }

  /** "Pick its planet or moon" for a place the list lacks; remembered on the game PC. */
  const bodySelect = (attrs) => `<select class="bodypick" ${attrs}><option value="">pick its planet or moon…</option>${bodies.map((b) => `<option value="${esc(b.id)}">${esc(b.desc)}</option>`).join("")}</select>`;

  const blankItem = () => ({ commodity: "", scu: "", pickup: null, dest: null, pq: "", dq: "" });
  /** The tracked contract (from telemetry), for the page read's title and objective count. */
  const tracked = () => entries().find((e) => e.mine && !e.manual && (e.state === "open" || e.state === "looksComplete"));

  function openAdd(mode) {
    loadPlaces();
    loadCommodities();
    ui.panel = "add";
    ui.add = { mode: mode || "snip", step: "start", form: null, search: null, note: null };
    if (ui.add.mode === "hand") ui.add.form = { title: "", giver: "", largest: "", items: [blankItem()] };
    refresh();
  }

  /** A read of the contract page arrived: its fields go to the confirm step. */
  function onRead(r) {
    const a = ui.add;
    if (!a) return;
    if (!r || !r.read) {
      a.step = "start";
      a.note = r && r.text ? r.text : "That could not be read. Paste the contract page's text instead, or add it by hand.";
      return refresh();
    }
    const read = r.read;
    const t = tracked();
    const items = read.page.items.map((it) => ({
      commodity: it.commodity, scu: it.total == null ? "" : String(it.total),
      pickup: null, dest: null, pq: it.pickup || "", dq: it.destination || "",
      check: (it.checks || []).map((c) => `read as "${c.read}"`).join(", ") || null,
    }));
    a.form = {
      title: t ? t.title : "", giver: t && t.giver ? t.giver : "",
      largest: read.page.largest_box ? `up to ${L.fmt(read.page.largest_box)} SCU` : "",
      largestScu: read.page.largest_box || null, total: read.total, foundText: read.foundText, items,
    };
    a.step = items.length ? "confirm" : "start";
    if (!items.length) a.note = read.foundText;
    // Each place read is matched against the place list; a match fills the field.
    const texts = items.flatMap((it) => [it.pq, it.dq]);
    api.send({ type: "cargo.match", texts }, (m) => {
      if (!m || !m.places || ui.add !== a) return;
      items.forEach((it, n) => {
        const p = m.places[2 * n], d = m.places[2 * n + 1];
        if (p && p.place) { it.pickup = p.place; it.pq = p.desc; }
        if (d && d.place) { it.dest = d.place; it.dq = d.desc; }
      });
      refresh();
    });
    refresh();
  }

  function readText(text) {
    if (!text || !text.trim()) return;
    ui.add.step = "reading"; refresh();
    api.send({ type: "contract.parseText", text }, onRead);
  }

  function capture() {
    ui.add.step = "reading"; ui.add.note = null; refresh();
    api.send({ type: "contract.capture" }, onRead);
  }

  /** A pasted or dropped picture: read on the game PC, never kept. Large pictures are made smaller
   *  first, so they fit one page message. */
  function readPicture(file) {
    ui.add.step = "reading"; ui.add.note = null; refresh();
    const send = (data) => api.send({ type: "contract.readPicture", picture: data }, (r) => { if (r && r.problems && r.problems.length) { ui.add.step = "start"; ui.add.note = r.problems.join(" · "); refresh(); } else onRead(r); });
    const reader = new FileReader();
    reader.onload = () => {
      const url = String(reader.result);
      const data = url.slice(url.indexOf(",") + 1);
      if (data.length < 900 * 1024) return send(data);
      const img = new Image();
      img.onload = () => {
        const scale = Math.sqrt((900 * 1024 * 0.75) / data.length);
        const c = document.createElement("canvas");
        c.width = Math.round(img.width * scale); c.height = Math.round(img.height * scale);
        c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
        const small = c.toDataURL("image/jpeg", 0.92);
        send(small.slice(small.indexOf(",") + 1));
      };
      img.src = url;
    };
    reader.readAsDataURL(file);
  }

  function bindSnipZone() {
    const zone = $("cg-snipzone");
    if (!zone) return;
    zone.addEventListener("paste", (e) => {
      e.preventDefault();
      const items = [...(e.clipboardData ? e.clipboardData.items : [])];
      const pic = items.find((i) => i.type.startsWith("image/"));
      if (pic) return readPicture(pic.getAsFile());
      readText(e.clipboardData.getData("text/plain"));
    });
    zone.addEventListener("dragover", (e) => e.preventDefault());
    zone.addEventListener("drop", (e) => {
      e.preventDefault();
      const f = e.dataTransfer.files[0];
      if (f && f.type.startsWith("image/")) return readPicture(f);
      if (f) f.text().then(readText);
      else readText(e.dataTransfer.getData("text/plain"));
    });
  }

  function addToLedger() {
    const f = ui.add.form;
    const items = f.items.filter((it) => it.commodity.trim() && Number(it.scu) > 0 && it.pickup && it.dest);
    if (!items.length || items.length !== f.items.length) return setMessage("bad", "<b>Not added:</b> each item needs a commodity, SCU, pickup and drop-off.");
    const largest = f.largestScu || Number((String(f.largest).match(/\d+/) || [])[0]) || null;
    const msg = { type: "cargo.add", title: f.title, giver: f.giver, largest, total: f.total || null, source: ui.add.mode === "snip" ? "page" : "hand",
      items: items.map((it) => ({ commodity: it.commodity.trim(), scu: Number(it.scu), pickup: it.pickup, destination: it.dest })) };
    api.send(msg, (r) => {
      if (!r || (r.problems && r.problems.length)) return;
      ui.add = null;
      ui.contract = r.entry; ui.lot = null; ui.panel = "expanded";
      setMessage("ok", `<b>${r.merged ? "Added to the contract already listed" : "Added to the ledger"}:</b> ${esc(f.title || "Untitled contract")}. Record the boxes the game gives you on each card.`);
    });
  }

  function addHtml() {
    const a = ui.add;
    const capOn = view.sources.capture;
    const tabs = `<div class="addtabs">
        <button class="${a.mode === "snip" ? "on" : ""}" data-act="addtab" data-mode="snip">From the contract page</button>
        <button class="${a.mode === "hand" ? "on" : ""}" data-act="addtab" data-mode="hand">By hand</button></div>`;
    let body;
    if (a.mode === "snip" && a.step === "start") {
      body = `<div class="capture"><button class="route-btn capbtn" data-act="capture" ${capOn ? "" : "disabled"}>Capture contract page</button>
        <p class="note">One press takes one picture. Never by itself. It is a picture of the game window on the game PC, read and then dropped. The game can be behind other windows, not minimised.${capOn ? "" : " Screenshot capture is off in Sources."}</p></div>
        <div class="fallback">Or, as a fallback:</div>
        <div class="snipzone" id="cg-snipzone" tabindex="0"><b>Paste text or drop an image</b> · read on the game PC and dropped · English game text
        <div class="sniphint">Snip the contract page with Win + Shift + S, or copy its text (Snipping Tool → Text actions → Copy all text). Click here, then paste.</div></div>
        ${a.note ? `<p class="note warnnote">${esc(a.note)}</p>` : ""}`;
    } else if (a.mode === "snip" && a.step === "reading") {
      body = '<div class="capture"><div class="reading-now">Reading…</div></div>';
    } else {
      body = formHtml(a.form, a.mode === "snip");
    }
    return `<div class="phead">
        <button class="iconbtn" data-act="back" title="Back to contracts">←</button>
        <h2>Add contract</h2>
        <button class="iconbtn" data-act="close" title="Close">✕</button></div>
      <div class="pbody">${tabs}${body}</div>`;
  }

  function formHtml(f, fromSnip) {
    const found = fromSnip ? `<div class="found">✓ ${esc(f.foundText)} <span class="dim">(the objective count comes from the game; if fewer, scroll the contract page and capture again)</span>
      <div class="note">The picture is read on the game PC and dropped. Every value below can be edited.</div></div>` : "";
    const head = fromSnip
      ? `${found}<div class="fgrid">
          <label class="wide">Title<input data-bind="title" value="${esc(f.title)}" placeholder="Contract title as the game shows it"></label>
          <label>Giver<input data-bind="giver" value="${esc(f.giver)}" placeholder="not shown on the page"></label>
          <label>Largest box<input data-bind="largest" value="${esc(f.largest)}"></label></div>`
      : `<div class="fgrid one"><label>Title<input data-bind="title" value="${esc(f.title)}" placeholder="Contract title as the game shows it"></label></div>`;
    const items = f.items.map((it, i) => `<div class="fitem">
        <div class="frow"><div class="fsearch grow"><label class="grow">Commodity<input data-item="${i}" data-key="commodity" value="${esc(it.commodity)}" placeholder="Search commodities" autocomplete="off"></label>
          <div class="results" id="cg-comm-${i}"></div></div>
          <label class="scu">SCU<input data-item="${i}" data-key="scu" value="${esc(it.scu)}"></label>
          ${it.check ? `<span class="checktag" title="${esc(it.check)}">check · ${esc(it.check)}</span>` : ""}</div>
        ${searchHtml(it, i, "pickup", "Collect from")}
        ${searchHtml(it, i, "dest", "Deliver to")}
        ${i ? `<button class="linkbtn" data-act="samepick" data-i="${i}">same as above</button>` : ""}
      </div>`).join("");
    return `${head}<div class="fitems">${items}</div>
      ${fromSnip ? "" : '<button class="linkbtn plusitem" data-act="additem">+ item</button>'}
      <div class="factions"><button class="route-btn" data-act="addsubmit">Add to ledger</button>
        <button class="btn2" data-act="back">Cancel</button></div>`;
  }

  function searchHtml(it, i, field, labelText) {
    const q = field === "pickup" ? it.pq : it.dq;
    const set = field === "pickup" ? it.pickup : it.dest;
    const open = ui.add.search && ui.add.search.i === i && ui.add.search.field === field;
    const unknown = !set && q && !open;
    return `<div class="fsearch"><label class="grow">${labelText}${unknown ? ' <span class="warnnote">· place not known: search again, or pick its planet or moon</span>' : ""}
        <input data-search="${field}" data-i="${i}" value="${esc(q)}" placeholder="Search places" autocomplete="off"></label>
        ${unknown ? bodySelect(`data-formbody="${field}" data-i="${i}"`) : ""}
        <div class="results" id="cg-res-${i}-${field}">${open ? resultsHtml(q, i, field) : ""}</div></div>`;
  }

  function resultsHtml(q, i, field) {
    const hits = places ? L.searchPlaces(places, q) : [];
    if (!hits.length) return q ? '<div class="nohit">No place matches</div>' : "";
    return hits.map((p) => `<button data-act="pickres" data-i="${i}" data-field="${field}" data-id="${esc(p.id)}" data-desc="${esc(p.desc)}">${esc(p.desc)}</button>`).join("");
  }

  // Typing filters in place so the input keeps focus; picking a result re-renders the form.
  function bindAddInputs() {
    if (!ui.add || !ui.add.form) return;
    const f = ui.add.form;
    const el = $("cg-panel");
    el.querySelectorAll("input[data-bind]").forEach((inp) => inp.addEventListener("input", () => { f[inp.dataset.bind] = inp.value; if (inp.dataset.bind === "largest") f.largestScu = null; }));
    el.querySelectorAll("input[data-item]").forEach((inp) => inp.addEventListener("input", () => {
      const it = f.items[Number(inp.dataset.item)];
      it[inp.dataset.key] = inp.value;
      if (inp.dataset.key === "scu") it.check = null;
      if (inp.dataset.key === "commodity") {
        const res = document.getElementById(`cg-comm-${inp.dataset.item}`);
        res.innerHTML = commResults(inp.value, `data-formitem="${inp.dataset.item}"`);
        res.querySelectorAll("[data-act]").forEach((b) => b.addEventListener("click", (ev) => {
          ev.stopPropagation();
          it.commodity = b.dataset.name;
          if (document.activeElement) document.activeElement.blur();
          refresh();
        }));
      }
    }));
    el.querySelectorAll("select[data-formbody]").forEach((sel) => sel.addEventListener("change", () => {
      const it = f.items[Number(sel.dataset.i)], field = sel.dataset.formbody, k = field === "pickup" ? "pq" : "dq";
      if (!sel.value) return;
      api.send({ type: "cargo.place.body", text: it[k], body: sel.value }, (r) => {
        if (!r || !r.place) return;
        it[field] = r.place; it[k] = r.desc;
        refresh();
      });
    }));
    el.querySelectorAll("input[data-search]").forEach((inp) => inp.addEventListener("input", () => {
      const i = Number(inp.dataset.i), field = inp.dataset.search, it = f.items[i];
      it[field === "pickup" ? "pq" : "dq"] = inp.value;
      it[field] = null;
      ui.add.search = { i, field };
      const res = document.getElementById(`cg-res-${i}-${field}`);
      res.innerHTML = resultsHtml(inp.value, i, field);
      res.querySelectorAll("[data-act]").forEach((b) => b.addEventListener("click", onPanelAction));
    }));
    // Leaving a search with nothing picked closes it, so an unknown place offers its body pick.
    el.querySelectorAll("input[data-search]").forEach((inp) => inp.addEventListener("blur", () => setTimeout(() => {
      const s = ui.add && ui.add.search;
      if (s && s.i === Number(inp.dataset.i) && s.field === inp.dataset.search) { ui.add.search = null; refresh(); }
    }, 250)));
  }

  function onAddAction(act, el) {
    const a = ui.add;
    if (act === "addtab") openAdd(el.dataset.mode);
    else if (act === "capture") capture();
    else if (act === "addsubmit") addToLedger();
    else if (act === "additem") { a.form.items.push(blankItem()); refresh(); }
    else if (act === "samepick") {
      const i = Number(el.dataset.i), it = a.form.items[i], above = a.form.items[i - 1];
      Object.assign(it, { pickup: above.pickup, dest: above.dest, pq: above.pq, dq: above.dq });
      refresh();
    } else if (act === "pickres") {
      const it = a.form.items[Number(el.dataset.i)], field = el.dataset.field;
      it[field] = el.dataset.id;
      it[field === "pickup" ? "pq" : "dq"] = el.dataset.desc;
      a.search = null;
      refresh();
    }
  }

  // ---------- Grid bar, queue, banner, status ----------

  function renderGridBar() {
    const sel = $("cg-ship");
    const ship = view.ship;
    const tele = ship && ship.telemetry;
    const list = ships || (ship ? [{ className: ship.className, name: ship.name }] : []);
    // "Follow the game" drops a hand pick; sitting in a different ship drops it too.
    sel.innerHTML = `<option value=""${ship ? "" : " selected"}>Follow the game${ship ? "" : ": no ship yet"}</option>` +
      list.map((s) => `<option value="${esc(s.className)}"${ship && s.className === ship.className ? " selected" : ""}>${esc(s.name)}${s.className === tele ? " (in the seat)" : ship && s.className === ship.lastSeated && !tele ? " (last seated)" : ""}</option>`).join("");
    const slots = (ship && ship.slots) || [];
    $("cg-mods").innerHTML = slots.map((slot) => `<label class="modsel">${slots.length > 1 && slot.label ? `<span class="bay">${esc(slot.label)}</span>` : ""}<select data-slot="${esc(slot.id)}" title="${esc(slot.label ? `${slot.label} module` : "Module")}: the game does not say which is fitted">
      ${slot.options.map((o) => `<option value="${esc(o.id)}"${o.id === slot.selected ? " selected" : ""}${o.planned ? " disabled" : ""}>${esc(o.label)}${o.planned ? " (not in game yet)" : `, ${o.total} SCU${o.unsettled ? ` (+${o.stated} SCU, shape not settled)` : o.unconfirmed ? " (UNCONFIRMED)" : ""}`}</option>`).join("")}</select></label>`).join("") +
      (ship && ship.unconfirmed ? '<span class="unconf" title="From the chart or a guess, not checked in game">UNCONFIRMED</span>' : "");
    const auto = $("cg-auto");
    const checkModule = slots.length && !ship.moduleFromGame ? " · check the module" : "";
    auto.textContent = !ship ? "pick a ship" : ship.from === "picked" ? `picked by hand${checkModule}` : ship.from === "lastSeated" ? `last seated · change it if different${checkModule}` : ship.exact ? `auto by ship${checkModule}` : `auto by ship · check the variant${checkModule}`;
    auto.className = "auto" + (ship && ship.auto ? "" : " manual");
    const notes = [];
    if (ship && !grids().length) notes.push("No cargo grid with these modules.");
    for (const u of (ship && ship.unsettled) || []) notes.push(`${u}.`);
    const shipnote = $("cg-shipnote");
    shipnote.hidden = !notes.length;
    shipnote.textContent = notes.join(" ");
    const where = $("cg-where");
    const around = view.here && view.here.group && view.here.group.name !== view.here.name ? view.here.group.name : view.here && view.here.path ? view.here.path.split(" > ")[0].replace(/ System$/, "") : "";
    // A stop that counts as here (a spaceport inside the reported landing zone) is named with it.
    const via = view.here && view.route.steps.find((s) => s.current && s.place !== view.here.place && s.name !== view.here.name);
    where.innerHTML = view.here ? `You: <b>${esc(view.here.name)}</b>${via ? ` (${esc(via.name)})` : ""} · ${esc(around)}<br><span class="live">live from telemetry</span>` : '<span class="dim">Where you are shows when the game reports it</span>';

    const bar = $("cg-queue");
    const waiting = queued();
    if (!waiting.length) {
      bar.className = "queuebar empty";
      bar.innerHTML = '<span class="k">No boxes to place</span><span class="hint">record boxes with + on a contract\'s cargo card</span>';
      return;
    }
    const note = plan() && plan().note ? `<span class="qnote">${esc(plan().note)}</span>` : "";
    const groups = new Map();
    for (const b of waiting) {
      const k = `${itemKeyOf(b)}:${b.size}`;
      if (!groups.has(k)) groups.set(k, { b, n: 0 });
      groups.get(k).n++;
    }
    const chips = [...groups.values()].map(({ b, n }) => {
      const e = entryById(b.item.entry), i = itemOf(itemKeyOf(b));
      const on = ui.tool && ui.tool.entry === b.item.entry && ui.tool.item === b.item.item && ui.tool.size === b.size;
      return `<button class="qchip${on ? " on" : ""}" data-entry="${esc(b.item.entry)}" data-item="${b.item.item}" data-scu="${b.size}" title="Place one by hand: ${e && i ? lotTitle(e, i) : ""}"
        style="--c:${entryColor(e)}">${n}× ${L.fmt(b.size)} ${esc(L.materialShort(b.material))} → ${esc(L.placeShort(i && i.destination.name))}</button>`;
    }).join("");
    bar.className = "queuebar";
    bar.innerHTML = `<span class="k"><b>${waiting.length} boxes to place</b></span><button class="autoplace" id="cg-autoplace">Auto-place</button>${chips}${note}
      ${ui.tool ? `<span class="orient">${L.orientationLabel(toolExtent(toolGrid() || grids()[0]))} · R rotate</span>` : ""}`;
    bar.querySelectorAll(".qchip").forEach((b) => b.addEventListener("click", () => chooseTool(b.dataset.entry, Number(b.dataset.item), Number(b.dataset.scu))));
    $("cg-autoplace").addEventListener("click", runAutoPlace);
  }

  // ---------- Grids: unload order, auto-place switches, the side names ----------

  function gridsHtml() {
    const s = view.ship, gp = gridPrefs(), list = grids();
    if (!s) return '<div class="ptitle">Grids</div><p class="note">Pick a ship first.</p>';
    if (!list.length) return `<div class="ptitle">Grids · ${esc(s.name)}</div><p class="note">No grid to set up with these modules.</p>`;
    const ranks = gp.ranks || {};
    const rows = list.map((g) => {
      const r = ranks[g.id];
      const opts = (gp.order === "none" ? '<option value="" selected>not set</option>' : "") + list.map((_, i) => `<option value="${i + 1}"${r === i + 1 ? " selected" : ""}>${i + 1}</option>`).join("");
      const side = (gp.swapGrids || []).includes(g.id) ? ' <span class="dim">· side not confirmed in game</span>' : "";
      return `<div class="gridrow"><span class="gname">${esc(g.label)}${g.unconfirmed ? ` <span class="unconf" title="${esc(g.unconfirmed)}">UNCONFIRMED</span>` : ""}<span class="dim"> · ${g.scu} SCU · ${g.cells.w} x ${g.cells.d} x ${g.cells.h} · max box ${g.max_box_scu}</span>${side}</span>
        <label class="rank" title="Unload order: 1 comes off first">Unload<select data-rank="${esc(g.id)}">${opts}</select></label>
        <label class="use"><input type="checkbox" data-use="${esc(g.id)}"${autoOff(g) ? "" : " checked"}> Use in auto-place</label></div>`;
    }).join("");
    const order = { none: "Unload order: not set. Every grid fills from its far end, as if each had its own door. Number them (1 comes off first) and auto-place follows this rule:",
      data: "Unload order from the ship's data (1 comes off first). Auto-place follows this rule:",
      yours: "Your unload order (1 comes off first). Auto-place follows this rule:" }[gp.order];
    const reset = gp.order === "yours" ? `<button class="btn2 small" data-gridact="reset">${s.gridPrefs.dataRanks ? "Back to the ship's order" : "Clear the order"}</button>` : "";
    const swap = gp.swap === null || gp.swap === undefined ? "" : `<button class="btn2 small" data-gridact="swap" title="Only the names change: the two sides are the same shape">Swap port and starboard</button>`;
    return `<div class="ptitle">Grids · ${esc(s.name)}</div>${rows}
      <p class="note">${order}</p><p class="note rule">${esc(gp.rule || "")}</p><p class="note">Same number: they come off together.</p>
      <p class="note">Off for auto-place: hand placing there still works. Door sides are not in the data, so no door is drawn.</p>
      ${reset || swap ? `<div class="crewrow">${reset}${swap}</div>` : ""}`;
  }

  /** At phone width: which grid is shown, with the one before and after a tap away. */
  function renderGridPick() {
    const el = $("cg-gridpick");
    const all = grids();
    el.hidden = !oneAtATime();
    if (el.hidden) return;
    const g = shownGrids()[0];
    const n = placed().filter((b) => b.grid === g.id).length;
    el.innerHTML = `<button class="iconbtn" data-gp="-1" title="Grid before">‹</button>
      <span class="gpname"><b>${esc(g.label)}</b> <span class="dim">${ui.gridAt + 1} of ${all.length} · ${gridDetail(g)} · ${n} ${n === 1 ? "box" : "boxes"}</span></span>
      <button class="iconbtn" data-gp="1" title="Grid after">›</button>`;
    el.querySelectorAll("button[data-gp]").forEach((b) => b.addEventListener("click", () => {
      ui.gridAt += Number(b.dataset.gp);
      ui.hover = null;
      layoutAndFrame();
      refresh();
    }));
  }

  function renderGrids() {
    const gp = gridPrefs();
    $("cg-gridsbtn").textContent = grids().length > 1 ? `Unload order: ${gp.order === "none" ? "not set" : "set"} ▾` : "Grids ▾";
    const pop = $("cg-gridpop");
    pop.className = "popover" + (ui.gridsOpen ? " on" : "");
    pop.innerHTML = gridsHtml();
    pop.querySelectorAll("select[data-rank]").forEach((sel) => sel.addEventListener("change", () => {
      const ranks = {};
      for (const g of grids()) ranks[g.id] = (gp.ranks && gp.ranks[g.id]) || 1;
      ranks[sel.dataset.rank] = Number(sel.value) || 1;
      api.send({ type: "cargo.grid.unload", ranks }, () => setMessage("info", "Unload order saved for this ship and module."));
    }));
    pop.querySelectorAll("input[data-use]").forEach((inp) => inp.addEventListener("change", () =>
      api.send({ type: "cargo.grid.auto", grid: inp.dataset.use, on: inp.checked }, () => setMessage("info", inp.checked ? "Auto-place uses that grid again." : "Auto-place leaves that grid alone. Boxes already there stay."))));
    pop.querySelectorAll("button[data-gridact]").forEach((b) => b.addEventListener("click", () => {
      if (b.dataset.gridact === "reset") api.send({ type: "cargo.grid.unload", ranks: null });
      else api.send({ type: "cargo.grid.swap" }, () => setMessage("info", "Port and starboard swapped for this ship and module."));
    }));
  }

  function crewHtml() {
    const c = view.crew;
    if (!c || c.problem) return `<div class="ptitle">Crew</div><p class="note">${c ? esc(c.problem) : "Join or host a fleet session to share a ship"}.</p>${c && c.hint ? `<p class="note">${esc(c.hint)}</p>` : ""}`;
    const ship = c.ships.find((s) => s.id === c.using);
    if (!ship) {
      const name = view.ship ? view.ship.name : "Shared ship";
      const list = c.ships.map((s) => `<div class="crewrow"><span class="cname">${esc(s.name)} <span class="dim">· ${s.mine ? "yours" : esc(s.ownerHandle)}</span></span><button class="btn2 small" data-crew="use" data-ship="${esc(s.id)}">Use</button></div>`).join("");
      return `<div class="ptitle">Crew</div>${list}<div class="crewrow"><button class="btn2 small" data-crew="open" data-name="${esc(name)}">Share this ship with a crew</button></div>
        <p class="note">Only the people you pick get this ship's grid, contracts and route. Others in the party or event get nothing from it.</p>`;
    }
    const owned = (m) => entries().filter((e) => e.owner === m && !e.mine).map((e) => e.letter);
    const crewRows = ship.crew.map((m) => `<div class="crewrow"><span class="hb-who">${esc(byShort(m.handle))}</span><span class="cname">${esc(m.handle || m.member)}${owned(m.member).length ? ` <span class="dim">· contracts ${owned(m.member).join(", ")}</span>` : ""}${m.ready ? "" : ' <span class="dim">· not connected</span>'}</span>
        ${ship.mine ? `<button class="btn2 small" data-crew="remove" data-member="${esc(m.member)}">Remove</button>` : ""}</div>`).join("");
    const addRows = ship.mine ? c.candidates.filter((k) => !ship.crew.some((m) => m.member === k.member)).map((k) => `<div class="crewrow"><span class="hb-who">${esc(byShort(k.handle))}</span><span class="cname">${esc(k.handle || k.member)}${k.note ? ` <span class="dim">· ${esc(k.note)}</span>` : ""}</span>
        <button class="btn2 small" data-crew="add" data-member="${esc(k.member)}" ${k.ready ? "" : "disabled"}>Add</button></div>`).join("") : "";
    const leftRows = ship.entries.filter((o) => !o.onCrew).map((o) => {
      const letters = owned(o.owner);
      const n = placed().filter((b) => letters.includes(letterOf(b))).length;
      return `<div class="orphans">${esc(o.handle || o.owner)} left · their contract${letters.length > 1 ? "s" : ""} ${letters.join(", ")}${n ? ` and ${n} boxes` : ""} stay aboard
        ${ship.mine ? `<button class="btn2 small" data-crew="dropOwner" data-owner="${esc(o.owner)}" title="Ship owner only">Remove</button>` : ""}</div>`;
    }).join("");
    return `<div class="ptitle">Crew · ${esc(ship.name)}</div><div class="shipowner">Ship owner: ${ship.mine ? "you" : esc(ship.ownerHandle)}</div>
      <div class="crewrow"><span class="hb-who">Y</span><span class="cname">You</span>${ship.mine ? '<span class="dim">ship owner</span>' : '<button class="btn2 small" data-crew="leave">Leave</button>'}</div>
      ${crewRows}${addRows}${leftRows}
      <p class="note">Only the people you pick get this ship's grid, contracts and route. Others in the party or event get nothing from it. Someone who leaves keeps their own copy.</p>
      <p class="note">Event mode (next to this button) turns on by itself when the ship belongs to a fleet event.</p>
      ${ship.mine ? '<div class="crewrow"><button class="btn2 small" data-crew="close">Stop sharing this ship</button></div>' : ""}`;
  }

  /** Which Game.log the reader follows, from which folder and why that folder, or why none. */
  function logStatusHtml() {
    if (direct()) return '<p class="note warnnote">This Hardpoint connects to the game on another PC: the game log and capture are not available here. Companion mode on the game PC reads them.</p>';
    const l = view.log || {};
    if (!l.on || !l.folder) return "";
    const where = `${esc(l.folder)} (${esc(l.folderSource || "")})`;
    return (l.channels || []).length
      ? `<p class="note">Reading ${(l.channels || []).map((c) => `${esc(l.folder)}\\${esc(c)}\\Game.log`).join(", ")}. Folder ${esc(l.folderSource || "")}.</p>`
      : `<p class="note warnnote">No game log found in ${where}: set the install folder under Settings &gt; Game connection.</p>`;
  }

  function renderCrewAndSettings() {
    const c = view.crew;
    const ship = c && c.ships.find((s) => s.id === c.using);
    $("cg-crewbtn").textContent = `Crew: you + ${ship ? ship.crew.length : 0} ▾`;
    const crew = $("cg-crewpop");
    crew.className = "popover" + (ui.crewOpen ? " on" : "");
    crew.innerHTML = crewHtml();
    crew.querySelectorAll("button[data-crew]").forEach((b) => b.addEventListener("click", () => {
      const d = b.dataset, act = d.crew;
      const msg = { type: `cargo.crew.${act}`, ship: c.using || d.ship, member: d.member, owner: d.owner, name: d.name };
      if (act === "use") msg.ship = d.ship;
      api.send(msg, (r) => { if (r && r.problems && !r.problems.length) ui.message = { kind: "info", html: { add: "Added to the crew.", remove: "Taken off the crew: their contracts and boxes stay aboard until removed.", open: "This ship is shared: pick its crew.", leave: "You left the ship. Your own ledger is yours.", close: "Sharing stopped.", dropOwner: "Their contracts and boxes came off this ship.", use: "Showing the shared ship." }[act] || "" }; refresh(); });
    }));
    $("cg-event").checked = Boolean(view.eventMode);
    const set = $("cg-setpop");
    set.className = "popover" + (ui.settingsOpen ? " on" : "");
    if (set.contains(document.activeElement) && document.activeElement.matches("input[type=text]")) return;
    set.innerHTML = `<div class="ptitle">Sources</div>
      <label class="toggle"><input type="checkbox" data-src="readGameLog" ${view.sources.log ? "checked" : ""}><span>Read contract lines from the game log <span class="dim">(fields only: contracts, objectives, completion; never positions, names or combat)</span></span></label>
      <label class="toggle"><input type="checkbox" data-src="screenshotCapture" ${view.sources.capture ? "checked" : ""}><span>Screenshot capture${view.available && view.available.capture === false ? ' <span class="dim">(needs Windows on the game PC)</span>' : ""}</span></label>
      <label class="wintitle">Game window title<input type="text" id="cg-wintitle" value="${esc(view.sources.windowTitle || "")}" placeholder="${esc(view.sources.defaultWindowTitle || "Star Citizen")}"></label>
      <p class="note">The capture looks for the game's window by this title. Empty puts back ${esc(view.sources.defaultWindowTitle || "Star Citizen")}.</p>
      ${logStatusHtml()}
      <p class="note">Everything works with both off: telemetry plus typing.</p>`;
    set.querySelectorAll("input[data-src]").forEach((inp) => inp.addEventListener("change", () => api.send({ type: "contract.inputs.set", [inp.dataset.src]: inp.checked })));
    const title = $("cg-wintitle");
    title.addEventListener("change", () => api.send({ type: "contract.inputs.set", gameWindowTitle: title.value.trim() }, (r) => { title.blur(); if (r && r.problems && !r.problems.length) setMessage("ok", "Game window title saved."); }));
    title.addEventListener("keydown", (e) => { if (e.key === "Enter") title.blur(); });
  }

  function renderBanner() {
    const el = $("cg-banner");
    const e = ui.contract && entryById(ui.contract);
    if (!e) { el.className = "banner"; return; }
    const i = ui.lot && itemOf(ui.lot);
    const lit = placed().filter(isHighlighted);
    el.className = "banner on";
    const what = i ? `${label(e)}: ${lotTitle(e, i)}` : label(e);
    const counts = ` · ${lit.length} boxes placed · ${L.fmt(lit.reduce((s, b) => s + b.size, 0))} SCU · other boxes faded`;
    el.innerHTML = `<span class="bt">✓ Showing <b>${what}</b></span><span class="bc">${counts}</span>`;
    el.title = el.textContent;
  }

  function updateStatus() {
    const el = $("cg-status");
    const ghost = currentGhost();
    let msg = ui.message;
    if (view.saveProblem) msg = { kind: "bad", html: `<b>Not saved:</b> ${esc(view.saveProblem)}` };
    if (!view.ship) msg = { kind: "info", html: "No ship from the game yet: pick one from the Cargo Grid list." };
    // A box too small for its commodity and destination shows them here while the pointer is on it.
    const hb = !ui.tool && !drag && ui.hover && ui.hover.box;
    if (hb) {
      const e = entryById(hb.item.entry), i = itemOf(itemKeyOf(hb));
      msg = { kind: "info", html: `${esc(letterOf(hb))} · ${L.fmt(hb.size)} SCU ${e && i ? lotTitle(e, i) : esc(hb.material)} · placed by ${esc(hb.placed_by)}` };
    }
    if (ghost) {
      const g = grids().find((x) => x.id === ghost.grid);
      msg = ghost.ok
        ? { kind: "ok", html: `<b>Allowed:</b> ${L.fmt(ui.tool.size)} SCU fits on the ${esc(g.label)}, level ${ghost.z}. Click to place.` }
        : { kind: "bad", html: `<b>Refused:</b> ${L.REASONS[ghost.code]}` };
    }
    el.className = "statusline " + msg.kind;
    el.querySelector(".icon").textContent = msg.kind === "ok" ? "✓" : msg.kind === "bad" ? "✕" : "i";
    el.querySelector(".msg").innerHTML = msg.html;
  }

  // ---------- First run: exactly what is read ----------

  function renderFirstRun() {
    const el = $("cg-firstrun");
    el.hidden = !view.firstRun;
    if (!view.firstRun) return;
    el.innerHTML = `<div class="frbox"><h2>What the Cargo tab reads</h2>
      <p><b>From the game's telemetry</b>, always: your ship's class, where you are, your quantum destination and the tracked contract (its title, giver, current objective, objectives done and total, and end time).</p>
      <label class="toggle"><input type="checkbox" data-src="readGameLog" ${view.sources.log ? "checked" : ""}><span><b>Read contract lines from the game log</b>, on the game PC. Only these lines and fields:</span></label>
      <ul>
        <li>“Contract Accepted”: the title and the mission id</li>
        <li>“New Objective”: the text, the mission id and the objective id</li>
        <li>An objective's update (&lt;ObjectiveUpserted&gt;): the mission id, the objective id and its state</li>
        <li>A mission's end (&lt;MissionEnded&gt;): the mission id and its state</li>
        <li>An end of mission (&lt;EndMission&gt;): the mission id and how it ended</li>
      </ul>
      <p class="dim">Never coordinates, kills or player names. Marker lines are never matched, and the log folder is never shared.</p>
      <label class="toggle"><input type="checkbox" data-src="screenshotCapture" ${view.sources.capture ? "checked" : ""}><span><b>Screenshot capture</b>: only when you press Capture contract page, one picture of the game window. Only the contract panel under PRIMARY OBJECTIVES and DETAILS is read; the rest of the picture is dropped at once, and the picture is never saved or sent.</span></label>
      <p><b>Where the game is installed</b>: the running game's program path, read only, to find its Game.log. A folder you set under Settings &gt; Game connection is used instead.</p>
      <p>Everything works with both off: telemetry plus typing. Both switches stay under the gear (Sources).</p>
      <div class="factions"><button class="route-btn" id="cg-frok">Continue</button></div></div>`;
    el.querySelectorAll("input[data-src]").forEach((inp) => inp.addEventListener("change", () => api.send({ type: "contract.inputs.set", [inp.dataset.src]: inp.checked })));
    $("cg-frok").addEventListener("click", () => api.send({ type: "cargo.setting", firstRunSeen: true }));
  }

  let lastPlanKey = "";
  function refresh() {
    if (!view || !shown) return;
    readColors();
    const planKey = JSON.stringify([grids().map((g) => [g.id, g.cells]), oneAtATime() && shownGrids()[0].id]);
    if (planKey !== lastPlanKey) { lastPlanKey = planKey; layoutAndFrame(); }
    if (ui.contract && !entryById(ui.contract)) { ui.contract = null; ui.lot = null; if (ui.panel === "expanded") ui.panel = "normal"; }
    if (ui.tool && !queued().some((b) => itemKeyOf(b) === key(ui.tool.entry, ui.tool.item) && b.size === ui.tool.size)) ui.tool = null;
    ui.blockers = ui.blockers.filter((id) => placed().some((b) => b.id === id));
    const focus = document.activeElement && $("cg-panel").contains(document.activeElement) ? document.activeElement : null;
    if (!focus || !focus.matches("input")) renderPanel();
    renderGridBar();
    renderCrewAndSettings();
    renderGrids();
    renderGridPick();
    renderBanner();
    renderFirstRun();
    if (ui.share) renderShare();
    if (layout.length && framedFor !== `${vw.w}x${vw.h}:${freeArea().top}:${freeArea().bottom}`) layoutAndFrame();
    render();
  }

  function openRoute() {
    api.send({ type: "cargo.route" });
    ui.orderNote = true;
    api.openMap();
  }

  // ---------- Input ----------

  let drag = null;
  function bindInput() {
    canvas.addEventListener("contextmenu", (e) => e.preventDefault());
    canvas.addEventListener("mousedown", (e) => {
      drag = { x: e.clientX, y: e.clientY, moved: false, pan: e.button === 2 || e.shiftKey, button: e.button };
    });
    window.addEventListener("mousemove", (e) => {
      if (!shown) return;
      if (drag) {
        const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
        if (!drag.moved && Math.hypot(dx, dy) < 4) return;
        drag.moved = true; drag.x = e.clientX; drag.y = e.clientY;
        if (drag.pan) panBy(dx, dy); else orbitBy(dx, dy);
        return render();
      }
      if (e.target !== canvas) return;
      const rect = canvas.getBoundingClientRect();
      ui.hover = pick(e.clientX - rect.left, e.clientY - rect.top);
      canvas.title = ui.hover && ui.hover.kind === "cell" && !ui.hover.box ? `${ui.hover.grid.label}: ${gridDetail(ui.hover.grid)}` : "";
      render();
    });
    window.addEventListener("mouseup", () => {
      if (drag && !drag.moved && drag.button === 0) clickAt();
      drag = null;
    });
    canvas.addEventListener("mouseleave", () => { if (!drag) { ui.hover = null; render(); } });
    canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      cam.dist = Math.min(MAX_DIST, Math.max(8, cam.dist * Math.exp(e.deltaY * 0.001)));
      render();
    }, { passive: false });
    window.addEventListener("keydown", (e) => {
      if (!shown || ["SELECT", "INPUT", "TEXTAREA"].includes(e.target.tagName) || e.target.isContentEditable) return;
      if ((e.key === "r" || e.key === "R") && ui.tool) {
        ui.orient = (ui.orient + 1) % toolTurns(toolGrid() || grids()[0]).length;
        refresh();
      } else if ((e.key === "Delete" || e.key === "Backspace") && ui.selected) {
        removeSelected();
      } else if (e.key === "Escape") {
        if (ui.tool) ui.tool = null;
        else if (ui.selected) ui.selected = null;
        else if (ui.lot) ui.lot = null;
        else if (ui.panel === "expanded") return closeExpanded("normal");
        refresh();
      }
    });
    $("cg-ship").addEventListener("change", (e) => {
      ui.tool = null; ui.selected = null; ui.blockers = []; ui.hover = null;
      api.send({ type: "cargo.ship", className: e.target.value || null }, () => {
        ui.message = { kind: "info", html: `Showing the ${esc(view.ship ? view.ship.name : "ship")} grid${view.ship && view.ship.auto ? "" : " (picked by hand)"}.` };
        lastPlanKey = "";
        refresh();
      });
    });
    $("cg-mods").addEventListener("change", (e) => {
      const slot = e.target.dataset.slot;
      if (!slot) return;
      ui.tool = null; ui.selected = null; ui.blockers = []; ui.hover = null;
      api.send({ type: "cargo.module", slot, option: e.target.value }, (r) => {
        if (r && r.problems && r.problems.length) return setMessage("bad", `<b>Refused:</b> ${esc(r.problems[0])}`);
        lastPlanKey = "";
        setMessage("info", r && r.back ? `Module changed: ${r.back} ${r.back === 1 ? "box was" : "boxes were"} on grids it does not have and ${r.back === 1 ? "is" : "are"} back in the queue.` : "Module changed. Boxes on the grids that stay are where they were.");
      });
    });
    $("cg-gridsbtn").onclick = () => { ui.gridsOpen = !ui.gridsOpen; ui.crewOpen = false; ui.settingsOpen = false; renderCrewAndSettings(); renderGrids(); };
    $("cg-crewbtn").onclick = () => { ui.crewOpen = !ui.crewOpen; ui.settingsOpen = false; ui.gridsOpen = false; renderCrewAndSettings(); renderGrids(); };
    $("cg-gear").onclick = () => { ui.settingsOpen = !ui.settingsOpen; ui.crewOpen = false; ui.gridsOpen = false; renderCrewAndSettings(); renderGrids(); };
    $("cg-event").onchange = (e) => api.send({ type: "cargo.event", on: e.target.checked });
    new ResizeObserver(resize).observe($("cg-stage"));
  }

  function orbitBy(dx, dy) {
    cam.yaw -= dx * 0.008;
    cam.pitch = Math.min(1.45, Math.max(0.2, cam.pitch + dy * 0.006));
  }

  function panBy(dx, dy) {
    const k = cam.dist / vw.focal;
    const g = norm([vw.f[0], vw.f[1], 0]);
    const t = cam.target;
    cam.target = [t[0] - vw.r[0] * dx * k + g[0] * dy * k, t[1] - vw.r[1] * dx * k + g[1] * dy * k, t[2]];
  }

  function clickAt() {
    if (ui.tool) return placeGhost();
    const box = ui.hover && ui.hover.box;
    ui.selected = box ? box.id : null;
    ui.blockers = [];
    if (box) {
      const e = entryById(box.item.entry), i = itemOf(itemKeyOf(box));
      ui.message = { kind: "info", html: `Selected ${L.fmt(box.size)} SCU ${e && i ? lotTitle(e, i) : ""} (${e ? label(e) : ""}), ${L.orientationLabel(box.extent)}. Delete removes it.` };
    } else if (ui.hover && ui.hover.kind === "cell") {
      const g = ui.hover.grid;
      ui.message = { kind: "info", html: `<b>${esc(g.label)}</b>: ${esc(gridDetail(g))}.` };
    } else ui.message = { kind: "info", html: "Select a contract to see where its boxes go." };
    refresh();
  }

  // ---------- Start ----------

  function build(root) {
    root.innerHTML = `<div class="cg-view">
      <div class="stage" id="cg-stage">
        <canvas id="cg-canvas"></canvas>
        <div class="gridbar">
          <div class="gridtitle"><span class="k">Cargo Grid</span><select id="cg-ship"></select><span class="mods" id="cg-mods"></span><span class="auto" id="cg-auto"></span></div>
          <div class="crewbox"><button class="crewbtn" id="cg-gridsbtn" title="Unload order, auto-place switches and grid names, for this ship and module"></button><div class="popover" id="cg-gridpop"></div></div>
          <div class="crewbox"><button class="crewbtn" id="cg-crewbtn" title="Who is on this shared ship"></button><div class="popover" id="cg-crewpop"></div></div>
          <label class="evt" title="On by itself when the ship belongs to a fleet event"><input type="checkbox" id="cg-event"> Event mode</label>
          <div class="crewbox"><button class="iconbtn gear" id="cg-gear" title="Sources">⚙</button><div class="popover" id="cg-setpop"></div></div>
          <div class="shipnote" id="cg-shipnote" hidden></div>
          <div class="queuebar" id="cg-queue"></div>
          <div class="where" id="cg-where"></div>
          <div class="gridpick" id="cg-gridpick" hidden></div>
          <div class="break"></div>
          <div class="banner" id="cg-banner"></div>
        </div>
        <div class="statusline" id="cg-status"><span class="icon">i</span><span class="msg"></span></div>
        <div class="stagefoot"><span class="help">Drag to orbit · Wheel to zoom · Right-drag to pan · R rotate · Delete remove · Esc cancel</span>
          <span class="foot">Plan only: nothing is sent to the game</span></div>
      </div>
      <aside class="cpanel" id="cg-panel"></aside>
      <div class="firstrun" id="cg-firstrun" hidden></div>
      <div class="hb-dialog" id="cg-share" hidden></div>
    </div>`;
    canvas = $("cg-canvas");
    ctx = canvas.getContext("2d");
    bindInput();
  }

  return {
    init(a) {
      api = a;
      build($("cargo-full"));
    },
    onPush(m) {
      const was = new Map(entries().map((e) => [e.id, e.board && e.board.state]));
      view = m;
      const gone = entries().find((e) => e.board && e.board.state === "removed" && was.has(e.id) && was.get(e.id) !== "removed");
      if (gone) ui.message = { kind: "info", html: `<b>${label(gone)}</b> was removed from the board by an admin.` };
      const refused = entries().find((e) => e.board && e.board.state === "refused" && was.has(e.id) && was.get(e.id) !== "refused");
      if (refused) ui.message = { kind: "bad", html: `<b>${label(refused)}</b>: ${esc(L.shareRefused(refused.board.refused))}.` };
      if (shown) refresh();
      if (window.HP_MAP) window.HP_MAP.onPush(m);
    },
    show(on) {
      shown = on;
      if (!on) return;
      loadPlaces();
      if (!ships) api.send({ type: "cargo.ships" }, (r) => { if (r && r.ships) { ships = r.ships.sort((a, b) => a.name.localeCompare(b.name)); refresh(); } });
      if (!view) api.send({ type: "cargo.get" }, (r) => { if (r && r.type === "cargo") { view = r; refresh(); } });
      requestAnimationFrame(() => { resize(); refresh(); });
    },
    view: () => view,
    refresh: () => refresh(),
    ui,
  };
})();
window.HP_CARGO = HP_CARGO;
