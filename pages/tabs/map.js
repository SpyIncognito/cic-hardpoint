// The Map tab (@map): the HUD star map per system, with a planet view on click, and the route
// steps grouped by system and planet. The route is the service's (sc-cargo, from the `cargo`
// push); the drawing is the star map mockup's. Shown only: nothing is sent to the game.
const HP_MAP = (() => {
  "use strict";
  const L = window.HP_CARGO_LOGIC;
  let api = null, view = null, data = null, byId = {};
  let shown = false;
  const ui = { system: null, planet: null, routePanel: true };
  const $ = (id) => document.getElementById(id);
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const NS = "http://www.w3.org/2000/svg";
  let svg;
  const el = (t, a, p) => { const e = document.createElementNS(NS, t); for (const k in a) e.setAttribute(k, a[k]); (p || svg).appendChild(e); return e; };
  const CX = 500, CY = 380;
  // The map is drawn in a 1000 x 760 box scaled to the window: no word is drawn under 10 px on screen.
  const MIN_TEXT = 10;
  let least = 0, drawn = 0;
  const scaleNow = () => { const r = svg.getBoundingClientRect(); return r.width ? Math.min(r.width / 1000, r.height / 760) : 1; };
  const sized = (size) => Math.max(size, least);
  const SYSTEMS = ["stanton", "pyro", "nyx"];
  const cap = (s) => s[0].toUpperCase() + s.slice(1);

  // Icon colours are the star map's own, kept in the stylesheet.
  let C = {};
  function readColors() {
    const cs = getComputedStyle($("map-full"));
    for (const k of ["planet", "moon", "unclear", "station", "station-edge", "outlaw", "lagrange", "lagrange-edge", "gateway", "landing", "star", "ring", "label", "label-dim", "route", "on-ink", "arm", "arm-bg", "outlaw-label", "panel", "line"]) C[k] = cs.getPropertyValue(`--mp-${k}`).trim();
  }

  const ICON = {
    planet: (g, x, y, big) => orb(g, x, y, big ? 16 : 9, C.planet),
    planet_or_moon: (g, x, y) => el("circle", { cx: x, cy: y, r: 6, fill: C.moon, stroke: C.unclear, "stroke-width": 1.5, "stroke-dasharray": "2 2" }, g),
    moon: (g, x, y) => orb(g, x, y, 5, C.moon),
    station: (g, x, y) => el("rect", { x: x - 5, y: y - 5, width: 10, height: 10, fill: C.station, stroke: C["station-edge"], "stroke-width": 1 }, g),
    outlaw_station: (g, x, y) => el("polygon", { points: hex(x, y, 7), fill: "none", stroke: C.outlaw, "stroke-width": 2 }, g),
    lagrange_station: (g, x, y) => el("polygon", { points: `${x},${y - 6} ${x + 6},${y} ${x},${y + 6} ${x - 6},${y}`, fill: C.lagrange, stroke: C["lagrange-edge"], "stroke-width": 1 }, g),
    lagrange_point: (g, x, y) => el("circle", { cx: x, cy: y, r: 2.5, fill: C.lagrange }, g),
    gateway: (g, x, y) => { el("circle", { cx: x, cy: y, r: 8, fill: "none", stroke: C.gateway, "stroke-width": 2.5 }, g); el("circle", { cx: x, cy: y, r: 3, fill: C.gateway }, g); },
    transit_point: (g, x, y) => { el("circle", { cx: x, cy: y, r: 6, fill: "none", stroke: C.lagrange, "stroke-width": 2 }, g); el("circle", { cx: x, cy: y, r: 2, fill: C.lagrange }, g); },
    landing_zone: (g, x, y) => el("polygon", { points: `${x},${y - 6} ${x + 5},${y + 4} ${x - 5},${y + 4}`, fill: C.landing }, g),
  };

  function orb(g, x, y, r, c, opts = {}) {
    const o = el("g", { filter: "url(#mp-glow)" }, g);
    el("circle", { cx: x, cy: y, r, fill: "none", stroke: c, "stroke-width": opts.w || 1.3 }, o);
    for (const f of [-0.55, 0, 0.55]) {
      const ry = r * 0.32 * Math.sqrt(1 - f * f) + 0.6;
      el("ellipse", { cx: x, cy: y + f * r, rx: r * Math.sqrt(1 - f * f), ry, fill: "none", stroke: c, "stroke-width": 0.6, opacity: 0.8 }, o);
    }
    for (const f of [0.35, 0.75]) el("ellipse", { cx: x, cy: y, rx: r * f, ry: r, fill: "none", stroke: c, "stroke-width": 0.6, opacity: 0.8 }, o);
    return o;
  }

  function hex(x, y, r) {
    return [...Array(6)].map((_, i) => { const a = Math.PI / 3 * i; return (x + r * Math.cos(a)).toFixed(1) + "," + (y + r * Math.sin(a)).toFixed(1); }).join(" ");
  }

  function polar(r, deg) {
    const a = deg * Math.PI / 180;
    return [CX + r * Math.cos(a), CY + r * Math.sin(a) * 0.82];
  }

  // ---------- The route as stops on the map ----------

  const steps = () => (view && view.route ? view.route.steps : []);
  const kindOf = (s) => (s.kind === "gateway" ? "gate" : s.kind === "pickup" && !s.here ? "elsewhere" : s.kind);

  function stops() {
    const out = [];
    for (const s of steps()) {
      const ids = s.kind === "gateway" ? [[s.place, s.system], [s.to, s.toSystem]] : [[s.place, s.system]];
      for (const [id, system] of ids) out.push({ id, n: s.n, kind: kindOf(s), name: s.kind === "gateway" && id === s.to ? s.toName : s.name, group: s.group && s.group.id, system, current: s.current, next: s.n === steps()[0].n });
    }
    return out;
  }

  // ---------- The system view (the star map mockup's drawing) ----------

  function draw(sys) {
    svg.innerHTML = '<defs><filter id="mp-glow" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="1.6" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs>';
    if (ui.planet) return drawPlanet(sys, ui.planet);
    const P = data.places.filter((p) => p.system === sys);
    const planets = P.filter((p) => p.ring);
    const RMAX = 345, RS = (r) => RMAX * (0.2 + 0.8 * r);
    const pos = {};
    const label = (x, y, t, o = {}) => { const e = el("text", { x: x + (o.dx || 0), y: y + (o.dy || 0), fill: o.fill || C.label, "font-size": sized(o.size || 11), "font-weight": o.w || 400, "text-anchor": o.anchor || "start" }); e.textContent = t; return e; };
    for (const p of planets) el("ellipse", { cx: CX, cy: CY, rx: RS(p.pos.radius), ry: RS(p.pos.radius) * 0.82, fill: "none", stroke: C.ring, "stroke-width": 0.7, opacity: 0.7, "stroke-dasharray": "2 4" });
    if (sys === "nyx") el("ellipse", { cx: CX, cy: CY, rx: RS(1), ry: RS(1) * 0.82, fill: "none", stroke: C.ring, "stroke-width": 0.7, opacity: 0.7, "stroke-dasharray": "2 4" });
    const star = P.find((p) => p.type === "star");
    { const sg = el("g", {}); orb(sg, CX, CY, 17, C.star, { w: 1.6 }); }
    label(CX, CY + 38, star.name, { anchor: "middle", w: 700, size: 13, fill: C.star });
    for (let a = 0; a < 360; a += 30) { const [x1, y1] = polar(RS(1) + 14, a), [x2, y2] = polar(RS(1) + 20, a); el("line", { x1, y1, x2, y2, stroke: C.ring, "stroke-width": 1 }); }
    const ang = {};
    for (const p of P) if (p.pos && p.pos.bearing_deg !== undefined) { pos[p.id] = polar(RS(p.pos.radius), p.pos.bearing_deg); ang[p.id] = p.pos.bearing_deg; }
    for (const p of P) {
      if (!(p.pos && p.pos.near)) continue;
      const q = byId[p.pos.near]; const r = q.pos.radius, b = q.pos.bearing_deg;
      let [dr, db] = { inner: [-0.11, -5], outer: [0.11, 5], beside: [0.08, 16] }[p.pos.side];
      if (p.pos.offset_deg !== undefined) db = p.pos.offset_deg;
      pos[p.id] = polar(RS(r + dr), b + db); ang[p.id] = b + db;
    }
    const planetOf = (id) => { let p = byId[id]; while (p && !p.ring && p.parent) p = byId[p.parent]; return p && p.ring ? p : null; };
    const list = stops().filter((s) => s.system === sys);
    // A stop the system view does not draw (a surface place, a planet's station) sits at its planet.
    const anchor = (s) => { const pl = planetOf(s.id) || planetOf(s.group); return pl ? pos[pl.id] : pos[s.id] || pos[s.group] || [CX, CY]; };
    // Drawn under everything; its course is set once every name is placed.
    const route = list.length ? el("path", { class: "mp-route", fill: "none", stroke: C.route, "stroke-width": 3, "stroke-dasharray": "8 6", opacity: 0.85 }) : null;
    for (const p of P) {
      if (p.type === "star" || !pos[p.id]) continue;
      const [x, y] = pos[p.id]; const g = el("g", {});
      (ICON[p.type] || ICON.station)(g, x, y, p.type === "planet");
      if (p.type === "planet") { g.style.cursor = "pointer"; g.addEventListener("click", () => { ui.planet = p.id; render(); }); }
      const tt = document.createElementNS(NS, "title"); tt.textContent = (p.code ? p.code + " " : "") + p.name; g.appendChild(tt);
      if (p.type === "planet") { const t = label(x, y + 28, p.name, { anchor: "middle", w: 700, size: 13 }); t.dataset.planet = "1"; t.dataset.x = x; t.dataset.y = y; }
      else if (p.type.startsWith("lagrange") && /L[12]\b/.test(p.code || p.name)) { const c = (p.code || p.name).match(/L[12]/)[0]; const tl = label(x, y - 9, p.code ? c + " " + p.name : c, { anchor: "middle", size: 10, fill: C["label-dim"] }); tl.dataset.near = "1"; tl.dataset.x = x; tl.dataset.y = y; }
      else { const t = p.code ? p.code + " " + p.name : p.name; const left = Math.cos((ang[p.id] || 0) * Math.PI / 180) < -0.2; const gap = p.type === "gateway" ? 14 : 9; label(x, y, t, { dx: left ? -gap : gap, dy: 4, anchor: left ? "end" : "start", size: 10, fill: C["label-dim"] }); }
    }
    // Stops not drawn on the system view get a name tag under their planet.
    const tagged = {}, plates = [];
    for (const s of list) {
      if (pos[s.id] || tagged[s.id]) continue;
      const [ax, ay] = anchor(s);
      const k = Object.values(tagged).filter((t) => t === ax + "," + ay).length;
      tagged[s.id] = ax + "," + ay;
      const t = label(ax, ay, s.name, { dx: 0, dy: 46 + k * Math.max(14, sized(11) + 3), anchor: "middle", size: 11, w: 600, fill: s.kind === "elsewhere" ? C.arm : C.route });
      // A plate behind the tag, so the route line never runs through its text.
      const bb = t.getBBox();
      const plate = el("rect", { x: bb.x - 3, y: bb.y - 1, width: bb.width + 6, height: bb.height + 2, rx: 2, fill: C.panel, opacity: 0.9 });
      svg.insertBefore(plate, t);
      plates.push(plate);
    }
    // Route badges, in a row by their planet.
    const groups = new Map();
    list.forEach((s) => { const k = anchor(s).join(","); groups.set(k, [...(groups.get(k) || []), s]); });
    for (const group of groups.values()) {
      const [ax, ay] = anchor(group[0]); const xs = rowOffsets(group); const w = xs[xs.length - 1];
      const icons = [...svg.querySelectorAll("polygon,rect,text:not([data-planet]):not([data-near])"), ...[...svg.querySelectorAll("circle")].filter((c) => +c.getAttribute("r") >= 9 && +c.getAttribute("r") < 25)].map((e) => e.getBBox());
      const free = (cx, cy, r) => !icons.some((b) => cx + r > b.x - 3 && cx - r < b.x + b.width + 3 && cy + r > b.y - 3 && cy - r < b.y + b.height + 3);
      const cands = [[-11, -31], [-42 - w, 0], [42, 0], [-11, -54], [-38 - w, -28], [38, -28], [-11, 31]];
      const [ox, oy] = cands.find(([ox, oy]) => group.every((s, j) => free(ax + ox + xs[j], ay + oy, badgeRadius(s)))) || cands[0];
      group.forEach((s, j) => badge(ax + ox + xs[j], ay + oy, s));
    }
    placeLabels();
    if (route) drawRoute(route, list.map(anchor), plates);
  }

  // The route through the stops, each leg bent outwards and, where that would pass under a name
  // plate or through a name, bent round it: every name if it can, else the plates and planet
  // names, else the plates. A leg no bend takes off the plates is drawn over them, so it is never
  // hidden.
  function drawRoute(path, pts, plates) {
    const boxes = plates.map((p) => p.getBBox());
    const names = [...svg.querySelectorAll("text")].map((t) => t.getBBox());
    const planetNames = [...svg.querySelectorAll("text[data-planet]")].map((t) => t.getBBox());
    const area = { x: 0, y: 0, width: 1000, height: 760 };
    let d = `M${pts[0][0]},${pts[0][1]}`, covered = false;
    for (let k = 1; k < pts.length; k++) {
      const [x0, y0] = pts[k - 1], [x1, y1] = pts[k];
      if (x0 === x1 && y0 === y1) continue;
      let mx = (x0 + x1) / 2, my = (y0 + y1) / 2, vx = mx - CX, vy = my - CY, vl = Math.hypot(vx, vy);
      if (vl < 80) { vx = -(y1 - y0); vy = x1 - x0; if (vy < 0) { vx = -vx; vy = -vy; } vl = Math.hypot(vx, vy) || 1; mx += vx / vl * 120; my += vy / vl * 120; }
      else { mx += vx / vl * 70; my += vy / vl * 70; }
      const bend = [[...boxes, ...names], [...boxes, ...planetNames], boxes].reduce((found, avoid) => found || L.clearBend(pts[k - 1], pts[k], [mx, my], avoid, area), null);
      if (!bend) covered = true;
      const [cx, cy] = bend || [mx, my];
      d += ` Q${cx},${cy} ${x1},${y1}`;
    }
    path.setAttribute("d", d);
    if (covered) svg.insertBefore(path, plates[plates.length - 1].nextSibling);
  }

  // Outer radius of a badge, its next-stop ring included.
  const badgeRadius = (s) => (s.next ? 16 : 12);
  // Centre offsets for a row of badges, so neighbours keep a clear gap even with a ring.
  const rowOffsets = (group) => group.reduce((xs, s, j) => [...xs, j ? xs[j - 1] + badgeRadius(group[j - 1]) + badgeRadius(s) + 8 : 0], []);

  function badge(x, y, s) {
    const g = el("g", {});
    const elsewhere = s.kind === "elsewhere", gate = s.kind === "gate";
    if (s.next) el("circle", { cx: x, cy: y, r: 15, fill: "none", stroke: C.route, "stroke-width": 2 }, g);
    el("circle", { cx: x, cy: y, r: 11, fill: elsewhere ? C["arm-bg"] : gate ? C.gateway : C.route, stroke: elsewhere ? C.arm : C["on-ink"], "stroke-width": elsewhere ? 2 : 1.5, "stroke-dasharray": elsewhere ? "3 2" : "" }, g);
    const n = el("text", { x, y: y + 4, "text-anchor": "middle", "font-size": sized(13), "font-weight": 700, fill: elsewhere ? C.arm : C["on-ink"] }, g); n.textContent = s.n;
    const tt = document.createElementNS(NS, "title"); tt.textContent = `${s.n} · ${s.name}${s.next ? " · next" : ""}${s.current ? " · you are here" : ""}`; g.appendChild(tt);
  }

  // Place each planet label where it collides with nothing else.
  function placeLabels() {
    const bboxes = () => [...svg.querySelectorAll("text:not([data-planet]):not([data-near]),circle,rect,polygon")].map((e) => e.getBBox());
    const M = 8; const hit = (a, b) => a.x - M < b.x + b.width && b.x < a.x + a.width + M && a.y - M < b.y + b.height && b.y < a.y + a.height + M;
    const movable = [...svg.querySelectorAll("text[data-planet]"), ...svg.querySelectorAll("text[data-near]")];
    for (const t of movable) {
      const x = +t.dataset.x, y = +t.dataset.y; const big = !!t.dataset.planet;
      const others = bboxes().filter((b) => !(Math.abs(b.x + b.width / 2 - x) < 1 && Math.abs(b.y + b.height / 2 - y) < 1));
      const done = movable.filter((o) => o !== t && o.dataset.done).map((o) => o.getBBox());
      const cands = big ? [[0, 34, "middle"], [0, -24, "middle"], [24, 5, "start"], [-24, 5, "end"], [0, 48, "middle"], [26, 30, "start"], [-26, 30, "end"]] : [[0, -9, "middle"], [0, 16, "middle"], [9, 4, "start"], [-9, 4, "end"], [0, -20, "middle"]];
      for (const [dx, dy, a] of cands) {
        t.setAttribute("x", x + dx); t.setAttribute("y", y + dy); t.setAttribute("text-anchor", a);
        const bb = t.getBBox(); if (![...others, ...done].some((o) => hit(bb, o))) break;
      }
      t.dataset.done = "1";
    }
  }

  // ---------- The planet view (the star map mockup's, on a click) ----------

  function drawPlanet(sys, pid) {
    const pl = byId[pid];
    const label = (x, y, t, o = {}) => { const e = el("text", { x, y, fill: o.fill || C.label, "font-size": sized(o.size || 12), "font-weight": o.w || 400, "text-anchor": o.anchor || "middle" }); e.textContent = t; return e; };
    const back = el("g", { style: "cursor:pointer" });
    el("rect", { x: 20, y: 16, width: 140, height: 28, rx: 4, fill: C.panel, stroke: C.line }, back);
    label(90, 35, "◂ " + byId[sys + "." + sys].name + " system", { size: 12 });
    back.addEventListener("click", () => { ui.planet = null; render(); });
    for (const [rx, ry] of [[150, 120], [255, 190], [340, 250]]) el("ellipse", { cx: CX, cy: CY, rx, ry, fill: "none", stroke: C.ring, "stroke-width": 0.7, opacity: 0.7, "stroke-dasharray": "2 4" });
    orb(svg, CX, CY, 62, C.planet, { w: 1.6 }); label(CX, CY + 90, pl.name, { w: 700, size: 18 });
    const kids = data.places.filter((q) => q.parent === pid);
    const lz = kids.filter((q) => q.type === "landing_zone"), st = kids.filter((q) => q.type === "station"), mo = kids.filter((q) => q.type === "moon" || q.type === "planet_or_moon");
    const outlaw = data.places.filter((q) => q.type === "outlaw_station" && mo.some((m) => m.id === q.parent));
    const list = stops().filter((s) => s.group === pid || s.id === pid);
    const at = {};
    const stopAt = (id) => list.filter((s) => s.id === id);
    const mark = (x, y, id) => { const g = stopAt(id), xs = rowOffsets(g); g.forEach((s, k) => { badge(x + xs[k], y, s); at[s.id] = true; }); };
    lz.forEach((l, i) => { const x = CX + 58 + i * 10, y = CY + 40 + i * 24; el("line", { x1: CX + 40, y1: CY + 30, x2: x, y2: y, stroke: C.landing, "stroke-width": 0.8 }); ICON.landing_zone(svg, x, y); label(x + 10, y + 4, l.name + " (landing zone)", { anchor: "start", fill: C.landing, size: 12 }); mark(x + 12, y + 24, l.id); });
    st.forEach((s2, i) => { const a = (-60 + i * 50) * Math.PI / 180; const x = CX + 150 * Math.cos(a), y = CY + 120 * Math.sin(a); ICON.station(svg, x, y); label(x + 10, y + 4, s2.name, { anchor: "start" }); mark(x - 20, y - 14, s2.id); });
    mo.forEach((m, i) => {
      const a = (160 + i * (220 / Math.max(1, mo.length - 1 || 1))) * Math.PI / 180; const x = CX + 255 * Math.cos(a), y = CY + 190 * Math.sin(a);
      orb(svg, x, y, 14, C.moon); label(x, y + 30, m.name, { size: 12 });
      outlaw.filter((o) => o.parent === m.id).forEach((o) => { ICON.outlaw_station(svg, x + 26, y - 16); label(x + 36, y - 12, o.name, { anchor: "start", fill: C["outlaw-label"] }); });
    });
    const lag = data.places.filter((q) => q.parent === pid && q.type.startsWith("lagrange"));
    lag.forEach((l, i) => { const a = (200 + i * 35) * Math.PI / 180; const x = CX + 340 * Math.cos(a) * -1, y = CY + 250 * Math.sin(a); (ICON[l.type])(svg, x, y); label(x + 9, y + 4, l.code ? l.code + " " + l.name : l.name, { anchor: "start" }); });
    // Stops on the planet's surface or moons: listed by the planet with their numbers.
    const rest = list.filter((s) => !at[s.id]);
    rest.forEach((s, k) => { const x = CX - 300, y = CY + 150 + k * 28; badge(x, y, s); label(x + 18, y + 4, s.name, { anchor: "start", fill: s.kind === "elsewhere" ? C.arm : C.route, size: 12, w: 600 }); });
  }

  // ---------- The route panel ----------

  function freeHtml(s) {
    const cap = view.ship ? view.ship.scu : 0;
    if (s.free < 0) return `<div class="free over" title="needs ${cap - s.free} of ${cap} SCU">⚠ ${-s.free} over</div>`;
    return `<div class="free" title="free SCU after this stop">${s.free} free</div>`;
  }

  function stepSub(s) {
    const letters = [...new Set(s.items.map((i) => i.letter))];
    return letters.map((letter) => {
      const e = view.entries.find((x) => x.letter === letter);
      const items = s.items.filter((i) => i.letter === letter).map((i) => `${esc(i.commodity)} ${L.fmt(i.scu)}`);
      const none = s.kind === "pickup" && !s.here && e && s.items.filter((i) => i.letter === letter).every((i) => { const it = e.items.find((x) => x.id === i.item); return !it || !it.recorded; }) ? " · nothing recorded yet" : "";
      const short = e ? (e.plainTitle || e.title).replace(/^.*\bwith\s+/i, "") : "";
      return `<b>${esc(letter)}</b> ${esc(short)}: ${items.join(", ")}${none}`;
    }).join("<br>");
  }

  function renderRoutePanel() {
    const panel = $("mp-rpanel");
    panel.className = "rpanel" + (ui.routePanel ? "" : " closed");
    $("mp-reopen").className = "iconbtn reopen" + (ui.routePanel ? "" : " on");
    $("mp-you").classList.toggle("shifted", !ui.routePanel);
    const heading = view.here && view.here.heading ? view.here.heading : view.heading;
    let html = "";
    for (const row of L.groupSteps(steps())) {
      if (row.kind === "gate") { html += `<div class="gatebar${row.step.n === steps()[0].n ? " next" : ""}">${row.step.n} · ${esc(L.stepTitle(row.step))}${row.step.n === steps()[0].n ? ' <span class="nexttag">next</span>' : ""}</div>`; continue; }
      if (row.kind === "system") { html += `<div class="sysname" data-sys="${esc(row.system)}">${esc(row.name)} system</div>`; continue; }
      if (row.kind === "group") { html += `<div class="planetname">${esc(row.name)}</div>`; continue; }
      const s = row.step;
      // The first step is the next one; "you are here" only notes where the player stands.
      const next = s.n === steps()[0].n;
      const tags = (next ? ' <span class="nexttag">next</span>' : "") + (s.current ? ' <span class="heretag">you are here</span>' : "") + (heading && heading.place && heading.place === s.place ? ' <span class="headtag">heading to</span>' : "");
      html += `<div class="step ${kindOf(s)}${s.free < 0 ? " overstep" : ""}${next ? " next" : ""}"><span class="num">${s.n}</span>
        <div><div class="t">${esc(L.stepTitle(s))}${s.letters.length ? ` · <span class="letters">${s.letters.map(esc).join(", ")}</span>` : ""}${tags}</div><div class="s">${stepSub(s)}</div></div>${freeHtml(s)}</div>`;
    }
    const aboard = view.entries.flatMap((e) => (L.isDone(e) ? [] : e.items.filter((i) => i.aboard && !i.delivered).map((i) => ({ e, i }))));
    const aboardHtml = aboard.length ? `<div class="aboard">Aboard now: ${L.fmt(aboard.reduce((s, x) => s + (x.i.total || 0), 0))} SCU · ${[...new Set(aboard.map((x) => x.e.letter))].join(", ")} (loaded, not a stop)</div>` : "";
    const warn = view.route.warnings.map((w) => `<p class="rnote warnnote">${esc(w.text)}</p>`).join("");
    const empty = steps().length ? "" : '<p class="rnote">No stops yet: add a contract with its pickup and drop-off on the Cargo tab.</p>';
    panel.innerHTML = `<div class="phead">
        <button class="iconbtn" id="mp-back" title="Back to Cargo">←</button>
        <h2>Route · suggested</h2>
        <button class="iconbtn" id="mp-close" title="Close route steps">✕</button></div>
      <div class="pbody"><div class="rship">${view.ship ? `${esc(view.ship.name)} · ${view.ship.scu} SCU · ` : ""}right: free SCU after the stop
        <span class="howto" title="Every pickup comes before its drop, and the free SCU is checked at each pickup. A planet's stops, its moons and their surface places included, are done together; rings are swept one way from where you are, nearest first; each system is finished before its gateway. Pickups where you are not are added as &quot;pickup at another location&quot;, configured or not. No distances in km or time yet.">how the order is chosen (?)</span></div>
        ${heading ? `<div class="rship">Heading to <b>${esc(heading.name)}</b> <span class="dim">(quantum destination)</span></div>` : ""}
        ${aboardHtml}${html}${empty}${warn}</div>`;
    $("mp-back").onclick = () => api.openCargo();
    $("mp-close").onclick = () => { ui.routePanel = false; render(); };
    panel.querySelectorAll(".sysname").forEach((n) => n.addEventListener("click", () => { ui.system = n.dataset.sys; ui.planet = null; render(); }));
  }

  function renderLegend() {
    const leg = [["planet", "Planet"], ["station", "Station"], ["landing_zone", "Landing zone"], ["lagrange_station", "Lagrange station"], ["gateway", "Gateway"], ["transit_point", "Transit point"]];
    const box = $("mp-legend");
    box.innerHTML = "";
    for (const [k, n] of leg) {
      const s = document.createElementNS(NS, "svg"); s.setAttribute("viewBox", "-8 -8 16 16");
      const g = document.createElementNS(NS, "g"); s.appendChild(g);
      const keep = svg; svg = s; ICON[k](g, 0, 0); svg = keep;
      const sp = document.createElement("span"); sp.appendChild(s); sp.append(n); box.appendChild(sp);
    }
    const elsewhere = document.createElement("span");
    elsewhere.innerHTML = '<span class="armtext">◌</span> dashed badge: pickup at another location · click a planet to open it';
    box.appendChild(elsewhere);
  }

  function render() {
    if (!shown || !view || !data) return;
    readColors();
    const involved = new Set(stops().map((s) => s.system));
    if (!ui.system) ui.system = (view.here && view.here.system) || [...involved][0] || "stanton";
    const tabs = $("mp-systabs");
    tabs.innerHTML = SYSTEMS.map((s) => `<button data-s="${s}" class="${ui.system === s ? "on" : ""}">${cap(s)}${involved.has(s) ? '<span class="dot" title="On this route">●</span>' : ""}</button>`).join("");
    tabs.querySelectorAll("button").forEach((b) => b.addEventListener("click", () => { ui.system = b.dataset.s; ui.planet = null; render(); }));
    const heading = view.here && view.here.heading ? view.here.heading : view.heading;
    $("mp-you").innerHTML = view.here
      ? `You: <span>${esc(view.here.name)} · ${esc(view.here.path)}</span>${heading ? `<br>Heading to ${esc(heading.name)}` : ""}<br><span class="live">live from telemetry</span>`
      : '<span class="dim">Where you are shows when the game reports it</span>';
    renderRoutePanel();
    renderLegend();
    drawn = scaleNow();
    least = MIN_TEXT / drawn;
    draw(ui.system);
  }

  return {
    init(a) {
      api = a;
      $("map-full").innerHTML = `<div class="mp-view">
        <div class="mapcard">
          <div class="systabs" id="mp-systabs"></div>
          <div class="mp-you" id="mp-you"></div>
          <button class="iconbtn reopen" id="mp-reopen" title="Show route steps">☰</button>
          <svg id="mp-map" viewBox="0 0 1000 760" preserveAspectRatio="xMidYMid meet"></svg>
          <div class="legend" id="mp-legend"></div>
          <div class="mapfoot">Directions and rings as on the reference maps · not to scale · route order only, no distances yet · nothing is sent to the game</div>
        </div>
        <aside class="rpanel" id="mp-rpanel"></aside>
      </div>`;
      svg = $("mp-map");
      $("mp-reopen").onclick = () => { ui.routePanel = true; render(); };
      // A smaller window draws the map smaller: drawn again, its words keep the floor.
      new ResizeObserver(() => { if (shown && Math.abs(scaleNow() - drawn) > 0.01) render(); }).observe(svg);
    },
    onPush(m) { view = m; render(); },
    show(on, fromRoute) {
      shown = on;
      if (!on) return;
      if (fromRoute) { ui.routePanel = true; ui.planet = null; ui.system = (view && view.here && view.here.system) || ui.system; }
      if (!view) api.send({ type: "cargo.get" }, (r) => { if (r && r.type === "cargo") { view = r; render(); } });
      if (!data) api.send({ type: "cargo.map" }, (r) => { if (r && r.places) { data = r; byId = Object.fromEntries(r.places.map((p) => [p.id, p])); render(); } });
      render();
    },
  };
})();
window.HP_MAP = HP_MAP;
