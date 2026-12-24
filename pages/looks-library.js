// The widget library's looks (widget-preview/LIBRARY.md) on the dashboard: what each look reads
// from the service's values, and how it draws. dash.html registers them (drawing through its own
// keys, icons and text floor); node --test loads the logic. Display only: no look sends anything
// except the power pips' power buttons, which send the same clicks as the power columns.
(function (root, factory) {
  const api = factory(root.HP_GAUGES || (typeof require === "function" ? require("./gauges.js") : undefined));
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.HP_LOOKS = api;
})(typeof self !== "undefined" ? self : this, function (G) {
  "use strict";

  const DASH = "—";
  const isNum = (x) => typeof x === "number" && Number.isFinite(x);
  const clamp = (x, lo, hi) => Math.min(hi, Math.max(lo, x));
  const n1 = (x) => Math.round(x * 10) / 10;

  // ------------------------------------------------------------ the looks and their library names

  /** Each look: its library widget and look name, kind, starting size, and its value or toggle when bound to one. */
  const LOOKS = {
    column: { widget: "Body temperature", name: "Column", kind: "readout", size: [2, 4], value: "actor.body_temperature" },
    dial: { widget: "Outside temperature", name: "Scale dial", kind: "readout", size: [3, 3], value: "actor.external_temperature", app: true },
    trace: { widget: "Pulse", name: "Strip", kind: "readout", size: [4, 3], value: "actor.heart_rate" },
    sweep: { widget: "Pulse", name: "Sweep", kind: "readout", size: [4, 3], value: "actor.heart_rate" },
    combat: { widget: "Shields", name: "Quadrants with combat corners", kind: "shields", size: [6, 6] },
    ring: { widget: "Shields", name: "Ring", kind: "shields", size: [6, 6] },
    facebars: { widget: "Shields", name: "Face bars", kind: "shields", size: [6, 6] },
    tape: { widget: "Compass", name: "Tape", kind: "readout", size: [8, 2], value: "ship.heading" },
    tiles: { widget: "Status grid", name: "Tile grid", kind: "config", size: [8, 6] },
    "gear-tile": { widget: "Landing gear", name: "State tile", kind: "toggle", size: [3, 2], toggle: "gear" },
    doors: { widget: "Doors", name: "Selector", kind: "toggle", size: [4, 3], toggle: "door_locks" },
    "state-tile": [
      { widget: "Atmosphere", name: "State tile", kind: "readout", size: [3, 2], value: "actor.breathable" },
      { widget: "Gravity", name: "State tile", kind: "readout", size: [3, 2], value: "actor.gravity" },
    ],
    "pip-stack": { widget: "Power", name: "Pips with output", kind: "power", size: [9, 5] },
    "boost-meter": { widget: "Boost", name: "Meter", kind: "readout", size: [6, 3], value: "ship.boost_reserves" },
    session: { widget: "Session", name: "Panel", kind: "status", size: [6, 6] },
    silhouette: { widget: "Body", name: "Silhouette", kind: "readout", size: [6, 8], value: "actor.health" },
    "zone-chips": { widget: "Zones", name: "Chips", kind: "readout", size: [6, 2], value: "location.armistice" },
  };
  const entries = () => Object.entries(LOOKS).flatMap(([look, e]) => (Array.isArray(e) ? e : [e]).map((x) => ({ look, ...x })));

  /** The Add widget picker's rows for the library looks, by their library names. */
  function palette() {
    return entries().map((e) => ({
      kind: e.kind,
      bind: e.value ? { kind: "value", id: e.value } : e.toggle ? { kind: "toggle", id: e.toggle } : { kind: e.kind },
      text: e.widget,
      look: e.look,
      extra: e.name,
      size: { w: e.size[0], h: e.size[1] },
    }));
  }
  /** Whether the picker row for this look and id comes from palette() and not the page's own lists. */
  const picks = (look, id) => entries().some((e) => e.look === look && (e.value || e.toggle) === id);
  /** The look's library name for the edit pane's look list. */
  const lookName = (look, w) => {
    const e = entries().find((x) => x.look === look && (!w || !(x.value || x.toggle) || (w.bind && w.bind.id === (x.value || x.toggle))));
    return e ? e.name : undefined;
  };

  // ------------------------------------------------------------ reading the service's values

  /** A value's number, from its text ("36.5 °C" is 36.5); a dash, SPACE or an unknown tone is none. */
  function numberOf(r) {
    if (!r || r.tone === "unknown" || r.text === DASH) return undefined;
    const x = parseFloat(String(r.text).replace(/,/g, ""));
    return Number.isFinite(x) ? x : undefined;
  }
  const valueOf = (vals, id) => vals && vals.values && vals.values[id];
  const onOf = (r) => (r && r.tone !== "unknown" && r.text !== DASH && typeof r.on === "boolean" ? r.on : undefined);
  const textOf = (r) => (r && r.tone !== "unknown" && r.text !== DASH && String(r.text).trim() ? String(r.text) : undefined);

  /**
   * A gauge reading against its library scale: the fill pinned to the scale, the tone from the
   * scale's end past it, and ">42" or "<32" for a value off the scale. None while the game sends none.
   */
  function gauge(id, x) {
    if (!isNum(x)) return { f: 0, tone: "unknown", text: "--", known: false };
    const d = G.dial(id, x);
    return { f: d.f, tone: d.tone, text: d.text, unit: d.unit, over: d.over, under: d.under, known: true };
  }

  /** Body temperature: the column's fill and tone. */
  const column = (vals) => gauge("actor.body_temperature", numberOf(valueOf(vals, "actor.body_temperature")));

  // ------------------------------------------------------------ pulse: the beat shape

  // ECG beat shape as [seconds from the beat's start, height -1..1]: P wave, QRS, T wave. The shape
  // never stretches with the rate; only the gap between beats does, as on a monitor.
  const BEAT = [[0, 0], [0.03, 0.07], [0.06, 0.1], [0.09, 0.07], [0.12, 0], [0.16, 0], [0.18, -0.1], [0.21, 1], [0.24, -0.28], [0.27, 0], [0.36, 0], [0.4, 0.09], [0.46, 0.18], [0.52, 0.1], [0.58, 0]];
  const QRS_END = 0.27;
  const BEAT_LEN = 0.58;
  /** The drawn rate is held to the scale, so a spike cannot draw beats closer than the shape. */
  const BPM_MIN = 30;
  const BPM_MAX = 200;

  /** The pulse look's reading: the drawn gap between beats (none while no rate), the tone and the text. */
  function pulse(vals) {
    const bpm = numberOf(valueOf(vals, "actor.heart_rate"));
    const g = gauge("actor.heart_rate", bpm);
    const gap = isNum(bpm) && bpm > 0 ? 60 / clamp(bpm, BPM_MIN, BPM_MAX) : undefined;
    return { ...g, bpm, gap };
  }

  const clocks = new Map();
  /** Beat start times per trace, kept between draws so the phase carries on when the rate changes. */
  function beatsUntil(key, t, gap, keep) {
    let k = clocks.get(key);
    if (!k || t < k.t - 0.001 || t - k.t > 2) {
      k = { t, beats: [] };
      for (let s = Math.floor((t - keep - BEAT_LEN) / gap) * gap; s <= t; s += gap) k.beats.push(s);
    } else {
      let last = k.beats.length ? k.beats[k.beats.length - 1] : t - gap;
      while (last + gap <= t) { last += gap; k.beats.push(last); }
      k.beats = k.beats.filter((s) => s > t - keep - BEAT_LEN);
    }
    k.t = t;
    clocks.set(key, k);
    return k.beats;
  }
  /** The beat's points, the T wave pulled in at a high rate (the QT interval shortens; QRS does not). */
  function beatPoints(s, gap) {
    const f = clamp((gap * 0.95 - QRS_END) / (BEAT_LEN - QRS_END), 0, 1);
    return BEAT.map(([dt, y]) => [s + (dt > QRS_END ? QRS_END + (dt - QRS_END) * f : dt), y]);
  }
  function heightAt(beats, gap, t) {
    for (const s of beats) {
      if (t < s || t > s + BEAT_LEN) continue;
      const p = beatPoints(s, gap);
      for (let i = 1; i < p.length; i++) if (t <= p[i][0]) return p[i - 1][1] + (p[i][1] - p[i - 1][1]) * ((t - p[i - 1][0]) / (p[i][0] - p[i - 1][0] || 1));
    }
    return 0;
  }
  function wave(beats, gap, a, b, xOf, y0, amp) {
    const pts = [[a, heightAt(beats, gap, a)]];
    for (const s of beats) for (const [tt, y] of beatPoints(s, gap)) if (tt > a && tt < b) pts.push([tt, y]);
    pts.push([b, heightAt(beats, gap, b)]);
    return pts.map(([tt, y], i) => `${i ? "L" : "M"}${n1(xOf(tt))} ${n1(y0 - amp * y)}`).join("");
  }

  // ------------------------------------------------------------ compass tape

  const TAPE_MAX_HALF = 89.5;
  /**
   * The heading tape as the side of a turning drum: a heading d degrees off centre sits at R sin(d).
   * R follows the scale at the centre (degrees per cell); a wider tape shows more of the circle,
   * never 179 degrees or more.
   */
  function tapeGeometry(halfPx, cellPx, degPerCell = 10) {
    let R = (cellPx * 180) / (Math.PI * degPerCell);
    const cap = Math.sin((TAPE_MAX_HALF * Math.PI) / 180);
    if (halfPx > R * cap) R = halfPx / cap;
    const D = (Math.asin(Math.min(1, halfPx / R)) * 180) / Math.PI;
    return { R, D };
  }
  /** The tape's marks for heading h: x off the centre, opacity, and a label every 30 degrees. */
  function tapeMarks(h, halfPx, cellPx) {
    if (!isNum(h)) return [];
    const { R, D } = tapeGeometry(halfPx, cellPx);
    const rad = (deg) => (deg * Math.PI) / 180;
    const out = [];
    for (let a = Math.ceil((h - D) / 5) * 5; a <= h + D; a += 5) {
      const d = a - h;
      const op = clamp((Math.cos(rad(d)) - Math.cos(rad(D))) / (1 - Math.cos(rad(D)) || 1), 0, 1);
      if (op <= 0.02) continue;
      const hdg = ((a % 360) + 360) % 360;
      const word = hdg % 30 ? "" : { 0: "N", 90: "E", 180: "S", 270: "W" }[hdg] || String(hdg / 10).padStart(2, "0");
      out.push({ x: R * Math.sin(rad(d)), op, major: hdg % 10 === 0, word, squeeze: Math.max(0.2, Math.cos(rad(d))) });
    }
    return out;
  }

  // ------------------------------------------------------------ state tiles

  /** Thin air, provisional (LIBRARY.md): breathable, but the pressure or outside temperature is in its caution or alarm band. */
  function atmosphere(vals) {
    const on = onOf(valueOf(vals, "actor.breathable"));
    if (on === undefined) return { m: "nd", word: "--" };
    const press = numberOf(valueOf(vals, "actor.pressure"));
    const sub = isNum(press) ? `${press.toFixed(2)} ATM` : "";
    if (!on) return { m: "bad", word: "NO AIR", sub: "HELMET ON" };
    const thin = [["actor.pressure", press], ["actor.external_temperature", numberOf(valueOf(vals, "actor.external_temperature"))]]
      .some(([id, x]) => ["warn", "bad"].includes(G.tone(id, x)));
    return thin ? { m: "warn", word: "THIN AIR", sub } : { m: "on", word: "AIR OK", sub };
  }
  function gravity(vals) {
    const g = gauge("actor.gravity", numberOf(valueOf(vals, "actor.gravity")));
    if (!g.known) return { m: "nd", word: "--" };
    return { m: g.tone === "warn" || g.tone === "bad" ? g.tone : "off", word: `${g.text} G`, sub: "LOCAL" };
  }

  /** The gear tile: the icon per state, MOVING armed, landed with the gear down green. */
  function gearTile(vals) {
    const t = vals && vals.toggles && vals.toggles.gear;
    if (!t || (t.on === undefined && t.movingTo === undefined)) return { m: "nd", icon: "gear", word: "--" };
    if (t.movingTo !== undefined) return { m: "arm", icon: "gear-moving", word: "MOVING", sub: t.movingTo ? "DEPLOYING" : "RETRACTING" };
    const landed = t.on === true && onOf(valueOf(vals, "ship.landed")) === true;
    return t.on ? { m: "on", icon: "gear-down", word: landed ? "LANDED" : "DOWN", landed } : { m: "off", icon: "gear-up", word: "UP" };
  }

  /** Doors: OPEN or SHUT and LOCKED or UNLOCKED, the current one of each pair, or none. */
  function doors(vals) {
    const open = textOf(valueOf(vals, "ship.doors"));
    const lock = vals && vals.toggles && vals.toggles.door_locks;
    const locked = lock && lock.movingTo === undefined ? lock.on : undefined;
    return {
      open: open === "OPEN" || open === "SHUT" ? open : undefined,
      lock: locked === undefined ? undefined : locked ? "LOCKED" : "UNLOCKED",
    };
  }

  // The status grid: the assists, HUD and weapon settings the core reads, then the annunciators.
  const TILES = [
    ["COUPLED", "coupled", "toggle", "decoupled", true], ["ESP", "esp", "toggle", "esp"], ["G-SAFE", "g-safe", "toggle", "gsafe"],
    ["CRUISE", "cruise", "value", "flight.cruise"], ["LIMITER", "speed-limiter", "value", "flight.speed_limiter"], ["PROX AST", "proximity", "toggle", "proximity"],
    ["GRAV C", "gravity-comp", "value", "flight.gravity_compensation"], ["LT AMP", "light-amp", "toggle", "light_amp"],
    ["ADV HUD", "hud-advanced", "value", "hud.advanced_scm"], ["LABELS", "hud-labels", "value", "hud.advanced_labels"],
    ["GIMBAL", "gimbal-lock", "value", "weapons.gimbals_locked"], ["STAGGER", "staggered-fire", "value", "weapons.staggered_fire"],
    ["PWR", "power", "caution", "caution.pwr"], ["WPN", "precision-lines", "caution", "caution.wpn"], ["THR", "boost", "caution", "caution.thr"],
    ["SHLD", "shields", "caution", "caution.shld"], ["COOL", "cooler", "caution", "caution.cool"], ["QDRV", "quantum", "caution", "caution.qdrv"],
    ["RADR", "radar", "caution", "caution.radr"], ["PROX", "proximity", "caution", "caution.prox"], ["HIT", "caution", "caution", "caution.hit"], ["MISL", "missile", "caution", "caution.misl"],
  ];
  const LAMP_M = { on: "on", off: "off", nominal: "off", minor: "warn", "minor-flash": "warn", major: "bad", "major-flash": "bad" };
  /** Each tile's word, icon and meaning: on, off, warn, bad, or nd while the game sends none. */
  function tiles(vals) {
    return TILES.map(([word, icon, src, id, invert]) => {
      let m = "nd";
      if (src === "toggle") {
        const t = vals && vals.toggles && vals.toggles[id];
        if (t && typeof t.on === "boolean") m = t.on !== Boolean(invert) ? "on" : "off";
      } else if (src === "value") {
        const on = onOf(valueOf(vals, id));
        if (on !== undefined) m = on ? "on" : "off";
      } else {
        const r = valueOf(vals, id);
        m = (r && LAMP_M[r.lamp]) || "nd";
      }
      return { word, icon, m, caution: src === "caution" };
    });
  }

  // ------------------------------------------------------------ shields

  const FACE_NAMES = ["F", "B", "L", "R"];
  // A face letter in its badge, in drawing units, and the least it may draw at: a smaller capital
  // stands under 10 px, so the letters and badges go and each arc's place still names its face.
  const FACE_MARK = 13;
  const FACE_MARK_MIN = 14;
  const faceMarkShown = (drawnPx) => drawnPx >= FACE_MARK_MIN;
  const faceTone = (f) => (!isNum(f) ? "unknown" : f >= 0.5 ? "ok" : f >= 0.25 ? "warn" : "bad");
  /** Shields total and faces as fractions pinned to 0..1, each with its tone and text. */
  function shields(vals) {
    const lvl = valueOf(vals, "ship.shields");
    const total = lvl && lvl.tone !== "unknown" && isNum(lvl.fraction) ? clamp(lvl.fraction, 0, 1) : undefined;
    const faces = ((vals && vals.shieldFaces) || []).map((r) => {
      const f = r && isNum(r.fraction) ? clamp(r.fraction, 0, 1) : undefined;
      return { f, tone: faceTone(f), text: f === undefined ? "--" : `${Math.round(f * 100)}%` };
    });
    return { total, tone: faceTone(total), text: total === undefined ? "--" : `${Math.round(total * 100)}%`, faces, named: faces.length === 4 };
  }
  /** A countermeasure count, or none while the weapons section is not sent; caution at 2 or fewer. */
  function counter(vals, type) {
    const w = vals && vals.weapons;
    if (!w) return { text: "--", tone: "unknown" };
    const c = (w.countermeasures || []).find((x) => String(x.type).toUpperCase() === type);
    if (!c || !isNum(c.amount)) return { text: "--", tone: "unknown" };
    const x = Math.max(0, Math.round(c.amount));
    return { text: String(x), tone: x <= 2 ? "warn" : "ok" };
  }

  // ------------------------------------------------------------ power, boost, session, body, zones

  const POWER = [["PLNT", "power.powerplants"], ["THR", "power.engines", "power.thrusters"], ["WPN", "power.weapons", "power.weapons"], ["COOL", "power.coolers"], ["LIFE", "power.life_support"],
    ["GRAV", "power.gravity_generators"], ["RADR", "power.sensors"], ["SHLD", "power.shield_generators", "power.shields"], ["EMIT", "power.shield_emitters"]];
  /** Pips per column, all empty: the game sends each system on or off, never its pips or output. */
  const PIPS = 4;
  function power(vals) {
    return POWER.map(([name, valueId, toggleId]) => {
      const t = toggleId && vals && vals.toggles && vals.toggles[toggleId];
      const on = t && typeof t.on === "boolean" ? t.on : onOf(valueOf(vals, valueId));
      return { name, valueId, toggleId, on, pips: 0, of: PIPS };
    });
  }

  /** Boost: reserves pinned to 0..100 %, the state word, and the output mark only while engaged. */
  function boost(vals) {
    const r = valueOf(vals, "ship.boost_reserves");
    const res = r && r.tone !== "unknown" && isNum(r.fraction) ? clamp(r.fraction, 0, 1) : undefined;
    if (res === undefined) return { known: false, f: 0, tone: "unknown", word: "--", text: "--" };
    const critical = onOf(valueOf(vals, "ship.boost_critical")) === true;
    const engaged = onOf(valueOf(vals, "ship.boost_engaged")) === true;
    const o = valueOf(vals, "ship.boost_output");
    const out = engaged && o && isNum(o.fraction) ? clamp(o.fraction, 0, 1) : undefined;
    const pct = res * 100;
    const tone = critical || pct < 15 ? "bad" : pct < 30 ? "warn" : "ok";
    return { known: true, f: res, tone, word: critical ? "CRITICAL" : engaged ? "ENGAGED" : "READY", text: `${Math.round(pct)}%`, out };
  }

  const LINK_TEXT = { live: "LIVE", waiting: "WAITING", idle: "OFF", offline: "OFFLINE" };
  /** The session panel's rows. The aUEC balance is left out: the core has no value for it. */
  function session(vals) {
    const v = (id) => textOf(valueOf(vals, id)) || "--";
    return [
      ["TELEMETRY", vals ? LINK_TEXT[vals.link] || String(vals.link || "--").toUpperCase() : "--", vals && vals.link === "live" ? "" : "dim"],
      ["SHIP", !vals ? "--" : vals.inShip ? v("ship.name") : "NONE"],
      ["STATE", v("actor.locomotion")],
      ["ROLE", v("actor.crew_role")],
      ["SEAT", v("actor.seat")],
    ];
  }

  /** The body figure's rows: health, heart rate and body temperature, each against its scale. */
  function body(vals) {
    const h = valueOf(vals, "actor.health");
    const hp = h && h.tone !== "unknown" && isNum(h.fraction) ? clamp(h.fraction, 0, 1) * 100 : undefined;
    const hpg = isNum(hp) ? { tone: G.tone("actor.health", hp), text: `${Math.round(hp)} %`, known: true } : { tone: "unknown", text: "--", known: false };
    const hr = gauge("actor.heart_rate", numberOf(valueOf(vals, "actor.heart_rate")));
    const bt = gauge("actor.body_temperature", numberOf(valueOf(vals, "actor.body_temperature")));
    return [
      { lbl: "HP", icon: "health", ...hpg },
      { lbl: "HR", icon: "heart-rate", ...hr, text: hr.known ? `${hr.text} BPM` : "--" },
      { lbl: "BODY T", icon: "body-temp", ...bt, text: bt.known ? `${bt.text} °C` : "--" },
    ];
  }

  /** Zone chips: armistice and the jurisdiction, as the game sends them. Monitored space is not in the schema. */
  function zones(vals) {
    const arm = onOf(valueOf(vals, "location.armistice"));
    const law = textOf(valueOf(vals, "location.jurisdiction"));
    const out = [];
    if (arm !== undefined) out.push({ word: arm ? "ARMISTICE" : "NO ARMISTICE", m: arm ? "on" : "off" });
    if (law) out.push({ word: law.toUpperCase().slice(0, 28), m: "off" });
    return out;
  }

  // ------------------------------------------------------------ drawing

  /** A text's width in px, roughly: a monospaced (Drake) letter is wider, and labels carry the tracking. */
  const textWidth = (s, size, mono, label) => String(s).length * size * ((mono ? 0.6 : 0.5) + (label ? (mono ? 0.16 : 0.07) : 0));

  function frame(x, cls, m, title, inner, tip) {
    return `<div class="w panel gauge lib ${cls}" data-m="${m || ""}"${tip ? ` title="${x.esc(tip)}"` : ""}>${title ? `<span class="ttl lbl">${x.esc(title)}</span>` : ""}${inner}${m === "nd" ? x.ND : ""}</div>`;
  }
  const svgOf = (W, H, body) => `<svg viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" aria-hidden="true">${body}</svg>`;
  function txt(x, y, s, cls, size, anchor = "start", extra = "") {
    return `<text class="${cls}" x="${n1(x)}" y="${n1(y)}" font-size="${n1(size)}" text-anchor="${anchor}"${extra}>${String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c])}</text>`;
  }
  /** A bar filled to f: segmented in a theme with segmented bars, else one block; the tone on its group. */
  function bar(c, x, y, w, h, f, tone, vertical) {
    const ff = clamp(f || 0, 0, 1);
    const cls = `lb t-${tone}`;
    if (c.bars !== "segmented") {
      const fw = vertical ? w : w * ff, fh = vertical ? h * ff : h;
      return `<g class="${cls}"><rect class="seg-off" x="${n1(x)}" y="${n1(y)}" width="${n1(w)}" height="${n1(h)}"/>${ff > 0 ? `<rect class="seg-on" x="${n1(x)}" y="${n1(vertical ? y + h - fh : y)}" width="${n1(fw)}" height="${n1(fh)}"/>` : ""}</g>`;
    }
    const segs = Math.max(5, Math.round((vertical ? h : w) / 12));
    const step = (vertical ? h : w) / segs;
    const lit = Math.round(ff * segs);
    let out = "";
    for (let i = 0; i < segs; i++) {
      const k = i < lit ? "seg-on" : "seg-off";
      out += vertical
        ? `<rect class="${k}" x="${n1(x)}" y="${n1(y + h - (i + 1) * step + 1)}" width="${n1(w)}" height="${n1(step - 2)}"/>`
        : `<rect class="${k}" x="${n1(x + i * step + 1)}" y="${n1(y)}" width="${n1(step - 2)}" height="${n1(h)}"/>`;
    }
    return `<g class="${cls}">${out}</g>`;
  }
  const nd = (tone) => (tone === "unknown" ? "nd" : tone === "warn" || tone === "bad" ? tone : "");
  const tv = (tone) => (tone === "ok" ? "info" : tone);
  /** Room the panel keeps at its top for the title, and at its bottom for the NO DATA strip. */
  const topOf = (c) => c.pad + c.fs.label + 6;
  const bottomOf = (c, m) => c.H - c.pad - (m === "nd" ? c.fs.label + 6 : 0);

  const DRAW = {};

  DRAW.column = (w, c) => {
    const g = column(c.vals);
    const s = G.SCALES["actor.body_temperature"];
    const m = nd(g.tone);
    const top = topOf(c);
    const vy = top + c.fs.value;
    const bt = vy + 8, bb = bottomOf(c, m) - 2;
    const bw = clamp(c.W * 0.2, 12, 28);
    const bx = c.W / 2 - bw / 2;
    const yOf = (v) => bt + (bb - bt) * (1 - (v - s.min) / (s.max - s.min));
    let body = txt(c.W / 2, vy, g.known ? `${g.text}°` : "--", `g-val t-${g.tone}`, c.fs.value, "middle") + bar(c, bx, bt, bw, bb - bt, g.f, g.tone, true);
    // The bands and ends wait for the catalog's scale.
    if (s) {
      for (const [cls, list] of [["warn", s.warn], ["bad", s.bad]]) for (const [lo, hi] of list) body += `<path class="band band-${cls}" d="M${n1(bx + bw + 5)} ${n1(yOf(Math.min(hi, s.max)))}V${n1(yOf(Math.max(lo, s.min)))}" stroke-width="4"/>`;
      body += txt(bx - 5, bt + c.fs.label * 0.8, String(s.max), "lbl", c.fs.label, "end") + txt(bx - 5, bb, String(s.min), "lbl", c.fs.label, "end");
    }
    return frame(c, "lib-column", m, w.label || "Body temp", svgOf(c.W, c.H, body), `Body temperature ${g.known ? `${g.text} °C` : DASH}${g.over || g.under ? ", past the scale" : ""}`);
  };

  function pulseLook(w, c, sweep) {
    const p = pulse(c.vals);
    const m = nd(p.tone);
    const top = topOf(c) + 4;
    const x0 = c.pad, x1 = c.W - c.pad;
    const bottom = bottomOf(c, m);
    const y0 = top + (bottom - top) * 0.72;
    const amp = (bottom - top) * 0.62;
    // One cell per second, as 25 mm/s paper moves one large square in 0.2 s.
    const speed = c.cell;
    const secs = (x1 - x0) / speed;
    const head = `<span class="ttl-r gv t-${tv(p.tone)}">${p.known ? c.esc(p.text) : "--"} <span class="lbl">BPM</span></span>`;
    let body = "";
    const beats = p.gap ? beatsUntil(`${w.id}|${sweep ? "s" : "t"}`, c.t, p.gap, secs) : [];
    if (sweep) {
      const start = c.t - (c.t % secs);
      body += `<path class="grid-line" d="M${x0} ${n1(y0)}H${n1(x1)}"/>`;
      if (p.gap) {
        const xNow = (tt) => x0 + (tt - start) * speed;
        const xLast = (tt) => x0 + (tt - start + secs) * speed;
        const erase = 0.25;
        if (c.t - start + erase < secs) body += `<path class="trace old t-${p.tone}" d="${wave(beats, p.gap, c.t - secs + erase, start, xLast, y0, amp)}"/>`;
        body += `<path class="trace t-${p.tone}" d="${wave(beats, p.gap, start, c.t, xNow, y0, amp)}"/><circle class="head t-${p.tone}" cx="${n1(xNow(c.t))}" cy="${n1(y0 - amp * heightAt(beats, p.gap, c.t))}" r="3.5"/>`;
      }
    } else {
      const xOf = (tt) => x1 - (c.t - tt) * speed;
      for (let k = Math.ceil((c.t - secs) / 0.2); k * 0.2 <= c.t; k++) body += `<path class="${k % 5 ? "grid-minor" : "grid-major"}" d="M${n1(xOf(k * 0.2))} ${n1(top)}V${n1(bottom)}"/>`;
      body += `<path class="grid-line" d="M${x0} ${n1(y0)}H${n1(x1)}"/>`;
      if (p.gap) body += `<path class="trace t-${p.tone}" d="${wave(beats, p.gap, c.t - secs, c.t, xOf, y0, amp)}"/><circle class="head t-${p.tone}" cx="${n1(x1)}" cy="${n1(y0 - amp * heightAt(beats, p.gap, c.t))}" r="3.5"/>`;
    }
    c.animate();
    return frame(c, `lib-pulse${sweep ? " sweep" : ""}`, m, w.label || "Pulse", svgOf(c.W, c.H, body) + head, `Heart rate ${p.known ? `${p.text} bpm` : DASH}; the waveform is drawn, only the rate is game data`);
  }
  DRAW.trace = (w, c) => pulseLook(w, c, false);
  DRAW.sweep = (w, c) => pulseLook(w, c, true);

  DRAW.tape = (w, c) => {
    const h = numberOf(valueOf(c.vals, "ship.heading"));
    const m = isNum(h) ? "" : "nd";
    const cx = c.W / 2;
    const tall = c.H >= 120;
    const boxH = (tall ? c.fs.big : c.fs.value) + 8;
    const tickTop = c.pad + boxH + 4;
    const labelSize = tall ? c.fs.value : c.fs.label;
    const labelY = bottomOf(c, m) - 2;
    const tickBottom = Math.max(tickTop + 8, labelY - labelSize - 2);
    const marks = tapeMarks(h, cx - c.pad, c.cell);
    let body = "";
    let lastRight = -Infinity;
    for (const k of marks) {
      const x = cx + k.x;
      body += `<path class="tick" opacity="${n1(k.op)}" d="M${n1(x)} ${n1(tickTop)}V${n1(k.major ? tickBottom : tickTop + (tickBottom - tickTop) * 0.5)}"/>`;
      if (!k.word) continue;
      const half = (textWidth(k.word, labelSize, c.mono) * k.squeeze) / 2;
      if (x - half < lastRight + 6 || x - half < c.pad || x + half > c.W - c.pad) continue;
      lastRight = x + half;
      body += `<text class="${k.word.length === 1 ? "rose-n" : "lbl"}" opacity="${n1(k.op)}" font-size="${n1(labelSize)}" text-anchor="middle" transform="translate(${n1(x)} ${n1(labelY)}) scale(${n1(k.squeeze)} 1)">${k.word}</text>`;
    }
    const bw = textWidth("000°", tall ? c.fs.big : c.fs.value, c.mono) + 16;
    body += `<path class="lubber-line" d="M${n1(cx)} ${n1(tickTop - 2)}V${n1(tickBottom + 2)}"/><path class="lubber" d="M${n1(cx - 6)} ${n1(tickTop - 2)}h12l-6 7z"/>` +
      `<rect class="hdg-box" x="${n1(cx - bw / 2)}" y="${n1(c.pad - 2)}" width="${n1(bw)}" height="${n1(boxH)}"/>` +
      txt(cx, c.pad - 2 + boxH * 0.5 + (tall ? c.fs.big : c.fs.value) * 0.36, `${G.headingText(h)}°`, "g-val", tall ? c.fs.big : c.fs.value, "middle");
    return frame(c, "lib-tape", m, "", svgOf(c.W, c.H, body), `Heading ${isNum(h) ? `${G.headingText(h)}°` : DASH}`);
  };

  /** A key the size of the widget: the page's own key (edge bar, glyph, NO DATA strip), with optional sub-word. */
  function tile(c, w, s, label, icon, extraCls = "") {
    const words = [["lbl", label, 15], ["val", s.word, 28], ...(s.sub ? [["lbl opt", s.sub, 13]] : [])];
    return `<div class="w lib lib-tile${extraCls}">${c.keyHtml({ m: s.m, ic: icon, box: [c.W, c.H], words })}</div>`;
  }
  DRAW["state-tile"] = (w, c) => (w.bind.id === "actor.gravity"
    ? tile(c, w, gravity(c.vals), w.label || "Gravity", "gravity")
    : tile(c, w, atmosphere(c.vals), w.label || "Atmosphere", "atmosphere"));
  DRAW["gear-tile"] = (w, c) => {
    const s = gearTile(c.vals);
    return tile(c, w, s, w.label || "Gear", s.icon, s.landed ? " landed" : "");
  };

  DRAW.doors = (w, c) => {
    const d = doors(c.vals);
    const gap = 6;
    const top = topOf(c);
    const none = d.open === undefined && d.lock === undefined;
    const rh = Math.floor((c.H - top - c.pad - gap - (none ? c.fs.label + 6 : 0)) / 2);
    const cw = Math.floor((c.W - 2 * c.pad - gap) / 2);
    const seg = (word, cur, row, col) => {
      const m = cur === undefined ? "nd" : cur === word ? "sel" : "off";
      return `<div class="dseg" style="left:${c.pad + col * (cw + gap)}px;top:${top + row * (rh + gap)}px;width:${cw}px;height:${rh}px">${c.keyHtml({ m, box: [cw, rh], words: [["val", word, 30]] })}</div>`;
    };
    const tip = `Doors ${d.open || DASH}, ${d.lock || DASH}`;
    return frame(c, "lib-doors same", none ? "nd" : "", w.label || "Doors", seg("OPEN", d.open, 0, 0) + seg("SHUT", d.open, 0, 1) + seg("LOCKED", d.lock, 1, 0) + seg("UNLOCKED", d.lock, 1, 1), tip);
  };

  DRAW.tiles = (w, c) => {
    const list = tiles(c.vals);
    const gap = 4;
    const top = topOf(c);
    const aw = c.W - 2 * c.pad, ah = c.H - top - c.pad - (list.every((t) => t.m === "nd") ? c.fs.label + 6 : 0);
    let best = null;
    for (let cols = 2; cols <= list.length; cols++) {
      const rows = Math.ceil(list.length / cols);
      const tw = (aw - gap * (cols - 1)) / cols, th = (ah - gap * (rows - 1)) / rows;
      const score = Math.min(tw / 4.2, th);
      if (!best || score > best.score) best = { cols, rows, tw: Math.floor(tw), th: Math.floor(th), score };
    }
    const cells = list.map((t, i) => {
      const x = c.pad + (i % best.cols) * (best.tw + gap), y = top + Math.floor(i / best.cols) * (best.th + gap);
      return `<div class="dseg" style="left:${x}px;top:${y}px;width:${best.tw}px;height:${best.th}px" title="${c.esc(`${t.word}: ${{ on: "on", off: t.caution ? "off or nominal" : "off", warn: "caution", bad: "warning", nd: "no data" }[t.m]}`)}">${c.keyHtml({ m: t.m, ic: t.icon, box: [best.tw, best.th], words: [["val", t.word, 40]] })}</div>`;
    }).join("");
    return frame(c, "lib-tiles same", list.every((t) => t.m === "nd") ? "nd" : "", w.label || "Status", cells);
  };

  /** The shields plan view as the app draws it, in its own 280 x 250 box, the corner slots filled. */
  const HULL = "M0 -52 L9 -24 L13 -6 L42 22 L42 32 L14 28 L10 40 L-10 40 L-14 28 L-42 32 L-42 22 L-13 -6 L-9 -24 Z";
  const FACE_SLOT = [0, 2, 3, 1];
  const polar = (r, deg) => [r * Math.cos((deg * Math.PI) / 180), r * Math.sin((deg * Math.PI) / 180)];
  const arcQ = (r, a0, a1) => {
    const [x0, y0] = polar(r, a0);
    const [x1, y1] = polar(r, a1);
    return `M${x0.toFixed(2)} ${y0.toFixed(2)} A${r} ${r} 0 ${a1 - a0 > 180 ? 1 : 0} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
  };
  DRAW.combat = (w, c) => {
    const s = shields(c.vals);
    const m = s.total === undefined ? "nd" : "";
    const foot = m === "nd" ? c.fs.label + 6 : 0;
    const nf = s.faces.length || 4;
    const span = 360 / nf;
    // The plan view takes the middle; the corners hold the slots, in px at the type scale.
    const side = Math.min(c.W - 2 * c.pad, c.H - 2 * (c.pad + c.fs.label + c.fs.value + 8));
    const k = side / 230;
    const cx = c.W / 2, cy = c.H / 2;
    const marks = faceMarkShown(FACE_MARK * k);
    let body = `<g transform="translate(${n1(cx)} ${n1(cy)}) scale(${(k).toFixed(3)})"><path class="hull" d="${HULL}"/>`;
    for (let i = 0; i < nf; i++) {
      const f = s.faces[i];
      const slot = s.named ? FACE_SLOT[i] : i;
      const mid = -90 + slot * span;
      const a0 = mid - span / 2 + 8, a1 = mid + span / 2 - 8;
      body += `<path class="track ${f ? "" : "none"}" d="${arcQ(78, a0, a1)}"/>`;
      if (f && f.f > 0) body += `<path class="face-arc t-${f.tone}" d="${arcQ(78, a0, a0 + (a1 - a0) * f.f)}"/>`;
      const [bx, by] = polar(62, mid);
      if (marks) body += `<circle class="face-badge" cx="${bx.toFixed(1)}" cy="${by.toFixed(1)}" r="9"/>`;
    }
    body += "</g>";
    // Face values and letters outside the scaled group, so they keep the type scale.
    for (let i = 0; i < nf; i++) {
      const f = s.faces[i];
      const slot = s.named ? FACE_SLOT[i] : i;
      const mid = -90 + slot * span;
      const cs = Math.cos((mid * Math.PI) / 180);
      const anchor = cs > 0.3 ? "start" : cs < -0.3 ? "end" : "middle";
      const [tx, ty] = polar((anchor === "middle" ? 92 : 88) * k, mid);
      body += txt(cx + tx, cy + ty + c.fs.small * (anchor === "middle" ? (ty < 0 ? -0.1 : 0.8) : 0.36), f ? f.text : "--", `g-val t-${f ? f.tone : "unknown"}`, c.fs.small, anchor);
      const [bx, by] = polar(62 * k, mid);
      if (marks) body += txt(cx + bx, cy + by + FACE_MARK * k * 0.36, s.named ? FACE_NAMES[i] : String(i + 1), "face-l", FACE_MARK * k, "middle");
    }
    const corner = (slot, label, value, tone, icon) => {
      const right = slot === "tr" || slot === "br";
      const bottom = slot === "bl" || slot === "br";
      const x = right ? c.W - c.pad : c.pad;
      const yl = bottom ? c.H - c.pad - foot - c.fs.value - 4 : c.pad + c.fs.label;
      const ic = icon && c.ICONS[icon] && c.cell >= 64 ? c.icon(icon, 24, `left:${right ? c.W - c.pad - 24 : c.pad}px;top:${bottom ? c.H - c.pad - foot - c.fs.value - c.fs.label - 34 : c.pad + c.fs.label + c.fs.value + 10}px`) : "";
      return { svg: txt(x, yl, label, "lbl", c.fs.label, right ? "end" : "start") + txt(x, yl + c.fs.value + 2, value, `g-val t-${tone}`, c.fs.value, right ? "end" : "start"), ic: ic ? `<span class="t-${tv(tone)}">${ic}</span>` : "" };
    };
    const decoy = counter(c.vals, "DECOY"), noise = counter(c.vals, "NOISE");
    const parts = [corner("tl", w.label || "Shields", s.text, s.tone, "shields"), corner("tr", "MSL LEFT", "NO DATA", "unknown", "missile"),
      corner("bl", "DECOY", decoy.text, decoy.tone, "decoy"), corner("br", "NOISE", noise.text, noise.tone, "noise")];
    body += parts.map((p) => p.svg).join("");
    const tip = `Shields ${s.text}; faces ${s.faces.map((f) => f.text).join(", ") || DASH}; decoys ${decoy.text}, noise ${noise.text}; missiles left are not in the game's telemetry`;
    return frame(c, "lib-combat", m, "", svgOf(c.W, c.H, body) + parts.map((p) => p.ic).join(""), tip);
  };

  /**
   * The shield ring's geometry in its box: the 270 degree arc as large as the box allows (its open
   * bottom needs less height than its top), centred in the room left, the total and the face bars
   * inside it.
   */
  function ringLayout(W, top, bottom, pad, nf) {
    const room = bottom - top - 4;
    const r = Math.max(16, Math.min((W - 2 * pad) / 2.12, room / (1.12 + Math.SQRT1_2)));
    const cy = top + 2 + r * 1.06 + Math.max(0, room - r * (1.12 + Math.SQRT1_2)) / 2;
    const gap = Math.max(6, r * 0.06);
    const bw = Math.min(r * 0.24, (r * 1.1 - gap * Math.max(0, nf - 1)) / Math.max(1, nf));
    return { r, cx: W / 2, cy, stroke: r * 0.12, num: cy - r * 0.36, by: cy - r * 0.2, bh: r * 0.68, bw, gap, span: nf * bw + Math.max(0, nf - 1) * gap };
  }

  /** Shield ring: the total on a 270 degree arc and a bar per face below the number. */
  DRAW.ring = (w, c) => {
    const s = shields(c.vals);
    const m = s.total === undefined ? "nd" : "";
    const nf = s.faces.length;
    const g = ringLayout(c.W, topOf(c), bottomOf(c, m), c.pad, nf);
    const { r, cx, cy } = g;
    const a = (f) => -135 + 270 * f;
    const pt = (rr, deg) => [cx + rr * Math.sin((deg * Math.PI) / 180), cy - rr * Math.cos((deg * Math.PI) / 180)];
    const arcD = (a0, a1) => { const [x0, y0] = pt(r, a0); const [x1, y1] = pt(r, a1); return `M${n1(x0)} ${n1(y0)}A${n1(r)} ${n1(r)} 0 ${a1 - a0 > 180 ? 1 : 0} 1 ${n1(x1)} ${n1(y1)}`; };
    let body = `<path class="g-trk" d="${arcD(-135, 135)}" stroke-width="${n1(g.stroke)}"/>`;
    if (s.total > 0.002) body += `<path class="g-fill t-${s.tone}" d="${arcD(-135, a(s.total))}" stroke-width="${n1(g.stroke)}"/>`;
    body += txt(cx, g.num, s.text, `g-val t-${s.tone}`, Math.max(c.fs.big, Math.min(r * 0.28, 56)), "middle");
    s.faces.forEach((f, i) => {
      const bx = cx - g.span / 2 + i * (g.bw + g.gap);
      body += bar(c, bx, g.by, g.bw, g.bh, f.f || 0, f.tone, true) + txt(bx + g.bw / 2, g.by + g.bh + c.fs.label + 3, s.named ? FACE_NAMES[i] : i + 1, "lbl", c.fs.label, "middle");
    });
    if (!nf) body += txt(cx, g.by + c.fs.label, "NO FACES", "lbl", c.fs.label, "middle");
    return frame(c, "lib-ring", m, w.label || "Shields", svgOf(c.W, c.H, body), `Shields ${s.text}; faces ${s.faces.map((f) => f.text).join(", ") || DASH}`);
  };

  /** Face bars: one bar per face with its name and value, the total top right. */
  DRAW.facebars = (w, c) => {
    const s = shields(c.vals);
    const m = s.total === undefined ? "nd" : "";
    const top = topOf(c) + 4;
    const bottom = bottomOf(c, m);
    const rows = Math.max(4, s.faces.length);
    const rh = (bottom - top) / rows;
    const names = s.named ? ["FRONT", "BACK", "LEFT", "RIGHT"] : s.faces.map((_, i) => String(i + 1));
    const lw = Math.max(...names.map((x) => textWidth(x, c.fs.label, c.mono, true)), 0) + 8;
    const size = rh >= c.fs.value * 2.5 ? c.fs.value : c.fs.small;
    const vw = textWidth("100%", size, c.mono) + 12;
    const bh = clamp(rh * 0.42, 8, 34);
    let body = "";
    s.faces.forEach((f, i) => {
      const y = top + i * rh;
      const mid = y + rh / 2;
      body += txt(c.pad, mid + c.fs.label * 0.36, names[i], "lbl", c.fs.label) + bar(c, c.pad + lw, mid - bh / 2, c.W - 2 * c.pad - lw - vw, bh, f.f || 0, f.tone, false) +
        txt(c.W - c.pad, mid + size * 0.36, f.text, `g-val t-${f.tone}`, size, "end");
    });
    if (!s.faces.length) body += txt(c.pad, top + rh * 0.6, "NO FACES", "lbl", c.fs.label);
    const head = `<span class="ttl-r gv t-${tv(s.tone)}">${c.esc(s.text)}</span>`;
    return frame(c, "lib-facebars", m, w.label || "Shields", svgOf(c.W, c.H, body) + head, `Shields ${s.text}; faces ${s.faces.map((f) => f.text).join(", ") || DASH}`);
  };

  /** Power pips: the columns as the in-game MFD, each with an empty pip stack (the game sends no pips) and its power key. */
  DRAW["pip-stack"] = (w, c) => {
    const cols = power(c.vals);
    const known = cols.some((x) => x.on !== undefined);
    const gap = c.cell <= 48 ? 3 : 6;
    const top = topOf(c) + 2;
    const cw = Math.floor((c.W - 2 * c.pad - gap * (cols.length - 1)) / cols.length);
    const nameH = c.fs.label + 4;
    const keyH = c.cell <= 48 ? 30 : 38;
    const foot = known ? 0 : c.fs.label + 6;
    const adjH = Math.max(14, Math.min(keyH * 0.6, 24));
    const colTop = top + nameH + adjH + 6;
    const colBottom = c.H - c.pad - foot - keyH - 6 - adjH - 6;
    const ph = (colBottom - colTop) / PIPS;
    let body = "";
    const keys = cols.map((x, i) => {
      const left = c.pad + i * (cw + gap);
      const m = x.on === undefined ? "nd" : x.on ? "on" : "off";
      body += txt(left + cw / 2, top + c.fs.label, x.name, "lbl", c.fs.label, "middle");
      body += `<rect class="adj" x="${left + 2}" y="${n1(top + nameH + 2)}" width="${cw - 4}" height="${n1(adjH)}"/><rect class="adj" x="${left + 2}" y="${n1(colBottom + 6)}" width="${cw - 4}" height="${n1(adjH)}"/>`;
      body += txt(left + cw / 2, top + nameH + 2 + adjH / 2 + c.fs.label * 0.36, "+", "lbl adj-t", c.fs.label, "middle") + txt(left + cw / 2, colBottom + 6 + adjH / 2 + c.fs.label * 0.36, "-", "lbl adj-t", c.fs.label, "middle");
      for (let j = 0; j < PIPS; j++) body += `<rect class="pip" x="${n1(left + cw * 0.2)}" y="${n1(colBottom - (j + 1) * ph + 2)}" width="${n1(cw * 0.6)}" height="${n1(ph - 4)}"/>`;
      const ic = cw >= 28 ? c.icon("power", 24, `left:${Math.floor((cw - 24) / 2)}px;top:${Math.floor((keyH - 24) / 2)}px`) : "";
      const tip = `${c.valueLabel(x.valueId)}: ${x.on === undefined ? DASH : x.on ? "ON" : "OFF"}${x.toggleId ? "" : " (no game action, read-only)"}; pips not in the game's telemetry`;
      return `<div class="pkey ${x.toggleId ? "press" : ""}" ${x.toggleId ? `data-click="toggle:${c.esc(x.toggleId)}"` : ""} title="${c.esc(tip)}" style="left:${left}px;top:${c.H - c.pad - foot - keyH}px;width:${cw}px;height:${keyH}px"><div class="key" data-m="${m}">${ic}<span class="kbar"></span></div></div>`;
    }).join("");
    const head = `<span class="ttl-r lbl">OUTPUT -- · PIPS NOT SENT</span>`;
    return frame(c, "lib-pips", known ? "" : "nd", w.label || "Power", svgOf(c.W, c.H, body) + keys + head);
  };

  /**
   * The boost meter's geometry: the state word, then the bar taking the height left, at most a cell
   * tall; what is left over is shared above and below, so the meter fills its panel.
   */
  function boostLayout(top, bottom, word, cell) {
    const room = bottom - top - 4;
    const bh = clamp(room - word - 10, 10, cell);
    const slack = Math.max(0, room - word - 10 - bh) / 2;
    return { wordTop: top + 2 + slack, by: top + 2 + slack + word + 10, bh };
  }

  DRAW["boost-meter"] = (w, c) => {
    const b = boost(c.vals);
    const m = b.known ? (b.tone === "warn" || b.tone === "bad" ? b.tone : "") : "nd";
    const top = topOf(c);
    const bottom = bottomOf(c, m);
    const size = bottom - top >= c.fs.big + 10 + c.cell * 0.75 ? c.fs.big : c.fs.value;
    const g = boostLayout(top, bottom, size, c.cell);
    const withIcon = c.ICONS.boost && g.bh >= 30 && c.W >= 240;
    const bx = c.pad + (withIcon ? 34 : 0);
    const bw = c.W - c.pad - bx;
    let body = bar(c, bx, g.by, bw, g.bh, b.f, b.tone, false);
    if (b.out !== undefined) body += `<path class="mark-out" d="M${n1(bx + bw * b.out)} ${n1(g.by - 5)}v${n1(g.bh + 10)}"/>`;
    const word = `<div class="mid" style="top:${Math.round(g.wordTop)}px;text-align:left;left:${c.pad}px"><span class="gv t-${tv(b.tone)}" style="font-size:${size}px">${c.esc(b.word)}</span></div>`;
    const head = `<span class="ttl-r gv t-${tv(b.tone)}">${c.esc(b.text)}</span>`;
    const ic = withIcon ? `<span class="t-${tv(b.tone)}">${c.icon("boost", 24, `left:${c.pad}px;top:${Math.round(g.by + g.bh / 2 - 12)}px`)}</span>` : "";
    return frame(c, "lib-boost", m, w.label || "Boost", svgOf(c.W, c.H, body) + word + head + ic, `Boost reserves ${b.text}, ${b.word}`);
  };

  DRAW.session = (w, c) => {
    const rows = session(c.vals);
    const top = topOf(c) + 2;
    const rh = (c.H - top - c.pad) / rows.length;
    // Tall rows carry their values at the value size, so the panel is not left mostly empty.
    const size = clamp(rh * 0.3, c.fs.small, c.fs.value);
    let body = "";
    rows.forEach(([k, v, cls], i) => {
      const y = top + i * rh;
      const base = y + rh / 2 + size * 0.36;
      const room = c.W - 2 * c.pad - textWidth(k, c.fs.label, c.mono, true) - 10;
      const max = Math.max(3, Math.floor(room / (size * (c.mono ? 0.6 : 0.5))));
      const val = String(v).toUpperCase().replace(/_/g, " ");
      body += `<path class="rule" d="M${c.pad} ${n1(y + rh - 1)}H${n1(c.W - c.pad)}"/>` + txt(c.pad, y + rh / 2 + c.fs.label * 0.36, k, "lbl", c.fs.label) +
        txt(c.W - c.pad, base, val.length > max ? `${val.slice(0, max - 1)}…` : val, cls === "dim" ? "lbl" : "g-val", size, "end");
    });
    return frame(c, "lib-session", c.vals ? "" : "nd", w.label || "Session", svgOf(c.W, c.H, body));
  };

  /** A plain standing figure, h tall and 0.6 h wide, its top left at (x, y). */
  function figure(x, y, h) {
    const s = h / 100;
    const P = (d) => `<path class="body" transform="translate(${n1(x - 20 * s)} ${n1(y)}) scale(${(s).toFixed(3)})" d="${d}"/>`;
    return P("M50 2a8 8 0 1 1 0 16a8 8 0 1 1 0-16z") + P("M38 22h24l4 30h-6l-2 10h-16l-2-10h-6z") + P("M36 23l-9 4-5 24 4 1 7-20 3-1z") + P("M64 23l9 4 5 24-4 1-7-20-3-1z") +
      P("M42 63h7l-1 35h-6l-2-17z") + P("M51 63h7l2 18-2 17h-6z");
  }
  DRAW.silhouette = (w, c) => {
    const rows = body(c.vals);
    const m = rows.every((r) => !r.known) ? "nd" : "";
    const top = topOf(c) + 6;
    const bottom = bottomOf(c, m);
    // Drake's mono letter is a full 0.6 em, so uncounted, the .04 em tracking svg text carries puts
    // the longest value on the frame; counted, the values keep the panel's padding at the right.
    const tracked = c.mono ? 0.64 / 0.6 : 1;
    const rowsW = Math.max(...rows.map((r) => textWidth(r.text, c.fs.value, c.mono))) * tracked + 12;
    const fh = Math.max(40, Math.min(bottom - top, (c.W - 2 * c.pad - rowsW) / 0.62));
    const fx = c.pad;
    const hr = rows[1];
    const beat = hr.known && numberOf(valueOf(c.vals, "actor.heart_rate")) > 0 && ((c.t * clamp(numberOf(valueOf(c.vals, "actor.heart_rate")), BPM_MIN, BPM_MAX)) / 60) % 1 < 0.25;
    let svg = `<g class="fig t-${rows[0].tone}">${figure(fx, top, fh)}</g><circle class="pt ${beat ? "on" : ""}" cx="${n1(fx + fh * 0.33)}" cy="${n1(top + fh * 0.32)}" r="${n1(Math.max(2, fh * 0.025))}"/>`;
    const x0 = fx + fh * 0.62 + 10;
    const rh = (bottom - top) / 3;
    rows.forEach((r, i) => {
      const y = top + i * rh;
      svg += txt(x0, y + c.fs.label, r.lbl, "lbl", c.fs.label) + txt(x0, y + c.fs.label + c.fs.value + 4, r.text, `g-val t-${r.tone}`, c.fs.value);
    });
    if (hr.known) c.animate();
    return frame(c, "lib-body", m, w.label || "Body", svgOf(c.W, c.H, svg), rows.map((r) => `${r.lbl} ${r.text}`).join(", "));
  };

  /** Zone chips share the panel's width, each at least as wide as its word, and fill its height. */
  function chipWidths(words, room, gap, need) {
    const even = (room - gap * Math.max(0, words.length - 1)) / Math.max(1, words.length);
    const out = [];
    let left = room;
    for (const word of words) {
      const w = Math.floor(Math.min(left, Math.max(even, need(word))));
      if (w < 40) break;
      out.push(w);
      left -= w + gap;
    }
    return out;
  }

  DRAW["zone-chips"] = (w, c) => {
    const z = zones(c.vals);
    const top = topOf(c);
    const h = Math.max(c.fs.value + 10, c.H - top - c.pad);
    const widths = chipWidths(z.map((k) => k.word), c.W - 2 * c.pad, 6, (word) => Math.ceil(textWidth(word, c.fs.small, c.mono, true) + 26));
    let x = c.pad;
    const chips = widths.map((width, i) => {
      const k = z[i];
      const html = `<div class="dseg" style="left:${x}px;top:${top}px;width:${width}px;height:${h}px">${c.keyHtml({ m: k.m, box: [width, h], words: [["val", k.word, 40]] })}</div>`;
      x += width + 6;
      return html;
    });
    return frame(c, "lib-zones same", z.length ? "" : "nd", w.label || "Zones", chips.join(""), z.map((k) => k.word).join(", ") || "No zone data");
  };

  /** A title short enough for the smallest cell, where the core's label is longer than the library's. */
  const TITLES = { "actor.external_temperature": "Outside temp" };
  const defaultLabel = (w) => (w && w.bind && LOOKS[w.look] ? TITLES[w.bind.id] : undefined);

  /** The look's HTML, or undefined for a look the page draws itself. */
  function draw(w, ctx) {
    return has(w) ? DRAW[w.look](w, ctx) : undefined;
  }
  const has = (w) => Boolean(w && Object.prototype.hasOwnProperty.call(DRAW, w.look));

  /** The looks' own styles, every colour a theme token. */
  const CSS = `
    .lib .ttl-r { position: absolute; right: var(--pad); top: calc(var(--pad) - 2px); line-height: 1.15; white-space: nowrap; }
    .lib .ttl-r .lbl { font-size: var(--fs-label); }
    .lib .ttl-r .lbl::before, .lib-tile .opt::before { content: none; }
    .lib .grid-line { stroke: var(--line); stroke-width: 1; stroke-dasharray: 4 6; }
    .lib .grid-minor { stroke: color-mix(in srgb, var(--line) 35%, transparent); stroke-width: 1; }
    .lib .grid-major { stroke: color-mix(in srgb, var(--line) 80%, transparent); stroke-width: 1; }
    .lib .trace { fill: none; stroke-width: 2.5; stroke-linejoin: round; stroke: var(--bar); }
    .lib .trace.old { opacity: .45; }
    .lib .trace.t-warn { stroke: var(--warn); } .lib .trace.t-bad { stroke: var(--bad); }
    .lib .head { fill: var(--bar); } .lib .head.t-warn { fill: var(--warn); } .lib .head.t-bad { fill: var(--bad); }
    .lib .lubber-line { stroke: var(--accent); stroke-width: 2; }
    .lib .hdg-box { fill: var(--panel-2); stroke: var(--fg); stroke-width: 1.5; rx: var(--radius); }
    .lib .dseg, .lib .pkey { position: absolute; container-type: size; }
    .lib-tile { container-type: size; }
    .lib-tile.landed .key { --k-bg: color-mix(in srgb, var(--ok) 22%, var(--bg)); --k-fg: var(--fg); --k-bd: var(--ok); --k-bar: var(--ok); }
    .lib .pkey .key { padding: 0; }
    .lib .dseg .key[data-m="nd"] { padding-bottom: 0; }
    .lib .dseg .key .kstrip { display: none; }
    .lib .adj { fill: none; stroke: var(--line); rx: var(--lamp-radius); }
    .lib .adj-t { fill: var(--faint); }
    .lib .pip { fill: none; stroke: var(--line); stroke-width: 1; }
    .lib .mark-out { stroke: var(--accent); stroke-width: 3; }
    .lib .rule { stroke: var(--line); stroke-width: 1; }
    [data-base="drake"] .lib .rule { stroke-dasharray: 6 4; }
    .lib .body { fill: var(--panel-2); stroke: var(--dim); stroke-width: 1.5; stroke-linejoin: round; vector-effect: non-scaling-stroke; }
    .lib .fig.t-warn .body { stroke: var(--warn); } .lib .fig.t-bad .body { stroke: var(--bad); } .lib .fig.t-unknown .body { stroke: var(--faint); stroke-dasharray: 4 3; }
    .lib .pt { fill: var(--faint); } .lib .pt.on { fill: var(--bad); }
    .lib .hull { fill: var(--panel-2); stroke: var(--dim); stroke-width: 1.5; stroke-linejoin: round; }
    .lib .track { fill: none; stroke: var(--lamp-off-bg); stroke-width: 10; }
    .lib .track.none { stroke: var(--faint); stroke-width: 2; stroke-dasharray: 5 4; }
    .lib .face-arc { fill: none; stroke-width: 10; stroke: var(--bar); } .lib .face-arc.t-warn { stroke: var(--warn); } .lib .face-arc.t-bad { stroke: var(--bad); }
    .lib .face-badge { fill: var(--bg); stroke: var(--line); }
    .lib .face-l { fill: var(--dim); }
    .lib .t-unknown.seg-on, .lib .lb.t-unknown .seg-off { fill: none; stroke: var(--faint); stroke-dasharray: 3 3; }
  `;

  if (typeof document !== "undefined") {
    const style = document.createElement("style");
    style.textContent = CSS;
    document.head.appendChild(style);
  }

  return {
    LOOKS, CSS, palette, picks, lookName, has, draw, defaultLabel,
    numberOf, gauge, column, pulse, beatsUntil, heightAt, tapeGeometry, tapeMarks, atmosphere, gravity, gearTile, doors, tiles, shields, faceMarkShown, FACE_MARK, counter, power, boost, session, body, zones, textWidth, ringLayout, boostLayout, chipWidths,
  };
});
