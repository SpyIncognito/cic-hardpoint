// Widgets from files (pages/widget-engine.js): the built-in files give the same numbers as the
// library looks they replace, at default and wide sizes, and the app keeps its own rules.
const test = require("node:test");
const assert = require("node:assert/strict");
require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");
const L = require("../../pages/looks-library.js");
const { widgetFile } = require("./widget-file.js");

const load = (name) => {
  const c = E.compile(require(widgetFile(name)));
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return c.widget;
};
const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 64: { label: 11, small: 13, value: 18, big: 28 }, 48: { label: 11, small: 12, value: 15, big: 22 } };
const layout = (W, H, cell, more = {}) => ({ W, H, cell, pad: 9, fs: FS[cell], mono: false, label: "", ...more });
const n1 = (x) => Math.round(x * 10) / 10;
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const libCtx = (vals, W, H, cell, mono = false) => ({ vals, W, H, pad: 9, fs: FS[cell], cell, bars: "solid", mono, t: 0, esc, ND: "", ICONS: {}, icon: () => "", keyHtml: () => "", valueLabel: (x) => x, animate() {} });

// ------------------------------------------------------------ tape

const TAPE_SIZES = [
  { cell: 72, W: 576, H: 144, what: "default 8 x 2 at 72 px" },
  { cell: 48, W: 384, H: 96, what: "default 8 x 2 at 48 px" },
  { cell: 48, W: 960, H: 96, what: "wide: 20 cells of 48 px, 960 px" },
  { cell: 64, W: 1400, H: 128, what: "wide and tall at 64 px" },
  { cell: 72, W: 1728, H: 144, what: "24 cells of 72 px" },
];
const headings = () => {
  const out = [359.6, 0, 0.4, 0.5, 359.5, 180, 89.99, 720.4, -30];
  for (let h = 0; h < 360; h += 0.7) out.push(h);
  return out;
};
const tapeVals = (h) => ({ values: { "ship.heading": { text: String(h), tone: "info" } } });

test("tape: every mark and label equals tapeMarks and the library tape, at default and wide sizes", (t) => {
  const w = load("heading-tape");
  let marks = 0, labels = 0, worst = 0;
  for (const s of TAPE_SIZES) {
    for (const h of headings()) {
      const f = E.frame(E.instance(w), { binds: { h }, layout: layout(s.W, s.H, s.cell), t: 1 });
      const cx = s.W / 2;
      const ticks = f.layers[0].items.filter((it) => it.on && it.kids[0].on).map((it) => it.kids[0]);
      const want = L.tapeMarks(h, cx - 9, s.cell);
      assert.equal(ticks.length, want.length, `${s.what}, heading ${h}: mark count`);
      want.forEach((m, i) => {
        const a = ticks[i].a;
        worst = Math.max(worst, Math.abs(a.x1 - cx - m.x), Math.abs(a.opacity - m.op));
        assert.ok(Math.abs(a.x1 - cx - m.x) < 1e-9 && Math.abs(a.opacity - m.op) < 1e-12, `${s.what}, heading ${h}, mark ${i}`);
        marks++;
      });
      // The labels the library tape draws, after it drops those that would touch: same words, same places.
      const html = L.draw({ look: "tape", bind: { id: "ship.heading" } }, libCtx(tapeVals(h), s.W, s.H, s.cell));
      const theirs = [...html.matchAll(/<text class="(rose-n|lbl)" opacity="([^"]*)" font-size="([^"]*)" text-anchor="middle" transform="translate\(([^ ]*) ([^)]*)\) scale\(([^ ]*) 1\)">([^<]*)<\/text>/g)]
        .map((m) => [m[7], Number(m[4]), Number(m[5]), Number(m[6]), m[1]].join("|"));
      const mine = f.layers[0].items.filter((it) => it.on && it.kids[1].on).map((it) => it.kids[1])
        .map((o) => [o.text, n1(o.a.x), n1(o.a.y), n1(o.a.scaleX), o.cls].join("|"));
      for (let i = 0; i < theirs.length; i++) theirs[i] = theirs[i].replace(/\|(rose-n|lbl)$/, (m, c) => `|${ROLE_OF[c]}`);
      assert.deepEqual(mine, theirs, `${s.what}, heading ${h}: labels`);
      labels += mine.length;
      const head = f.layers[4].text;
      const box = html.match(/<text class="g-val" [^>]*>([^<]*)<\/text>/)[1];
      assert.equal(head, box, `${s.what}, heading ${h}: the heading box`);
    }
  }
  t.diagnostic(`tape: ${marks} marks and ${labels} labels equal over ${TAPE_SIZES.length} sizes; largest difference ${worst.toExponential(2)}`);
});

test("tape: 359.6 degrees shows 000, and 48 px cells at 960 px wide put 472 px each side, not 275", () => {
  const w = load("heading-tape");
  const f = E.frame(E.instance(w), { binds: { h: 359.6 }, layout: layout(960, 96, 48), t: 1 });
  assert.equal(f.layers[4].text, "000°");
  const g = L.tapeGeometry(480 - 9, 48);
  assert.ok(g.R > 471 && g.R < 472.1, `R ${g.R}`);
  const xs = f.layers[0].items.filter((it) => it.on && it.kids[0].on).map((it) => it.kids[0].a.x1 - 480);
  assert.ok(Math.max(...xs.map(Math.abs)) > 400, "marks reach the wide tape's ends");
});

test("tape: no heading draws no marks, the box says ---, and the state is no data", () => {
  const f = E.frame(E.instance(load("heading-tape")), { vals: { values: {} }, layout: layout(576, 144, 72), t: 1 });
  assert.equal(f.state, "nd");
  assert.deepEqual(f.layers[0].items, []);
  assert.equal(f.layers[4].text, "---°");
});

// ------------------------------------------------------------ pulse

/** Runs the pulse file at 30 frames a second; bpmAt gives the rate at a frame's time. */
function runPulse(bpmAt, from, to, cell = 72) {
  const inst = E.instance(load("pulse"));
  const frames = [];
  for (let t = from; t <= to + 1e-9; t += 1 / 30) {
    const bpm = bpmAt(t);
    const tone = bpm === undefined ? undefined : "ok";
    const f = E.frame(inst, { binds: { bpm, tone, scaled: bpm === undefined ? undefined : String(bpm) }, layout: layout(4 * cell, 3 * cell, cell), t });
    frames.push({ t, bpm, f, samples: f.layers[3].samples.map((p) => [...p]) });
  }
  return { inst, frames };
}
/** Today's height at each sample time, from the library's own beat clock and shape. */
function todaysHeights(frames, key) {
  const want = new Map();
  let prev = -Infinity;
  for (const fr of frames) {
    for (const [ts] of fr.samples) {
      if (ts <= prev + 1e-12) continue;
      const gap = L.pulse({ values: { "actor.heart_rate": { text: `${fr.bpm} bpm`, tone: "ok" } } }).gap;
      want.set(ts, L.heightAt(L.beatsUntil(key, ts, gap, 4), gap, ts));
      prev = ts;
    }
  }
  return want;
}

test("pulse: at a steady rate every sample equals today's beat shape (30, 62, 72, 120, 200 bpm)", (t) => {
  for (const bpm of [30, 62, 72, 120, 200]) {
    const { frames } = runPulse(() => bpm, 100, 106);
    const want = todaysHeights(frames, `steady-${bpm}`);
    const last = frames[frames.length - 1].samples;
    let worst = 0;
    for (const [ts, v] of last) worst = Math.max(worst, Math.abs(v - want.get(ts)));
    assert.ok(worst < 1e-9, `${bpm} bpm: worst ${worst}`);
    assert.ok(Math.max(...last.map((p) => p[1])) > 0.95, `${bpm} bpm: the spike is sampled`);
    t.diagnostic(`pulse ${bpm} bpm: ${last.length} samples, worst difference ${worst.toExponential(2)}`);
  }
});

test("pulse: through rate changes each sample equals today's at its time, and the past is never redrawn", (t) => {
  const bpmAt = (x) => (x < 103 ? 60 : x < 106 ? 150 : 45);
  const { frames } = runPulse(bpmAt, 100, 110);
  const want = todaysHeights(frames, "change");
  const seen = new Map();
  let worst = 0, count = 0;
  for (const fr of frames) {
    for (const [ts, v] of fr.samples) {
      if (seen.has(ts)) assert.equal(v, seen.get(ts), `sample at ${ts} changed after it was drawn`);
      else { seen.set(ts, v); worst = Math.max(worst, Math.abs(v - want.get(ts))); count++; }
    }
  }
  // A faster rate cuts the beat in progress short when it is already past the new gap, today as here.
  assert.ok(worst < 1e-9, `worst ${worst}`);
  t.diagnostic(`pulse through 60 -> 150 -> 45 bpm: ${count} samples, worst difference ${worst.toExponential(2)}`);
});

test("pulse: a spike past the scale is held to 200, no rate draws a flat break, and reduced motion freezes it", () => {
  const spike = runPulse(() => 900, 100, 102).frames.at(-1).f;
  const beats = runPulse(() => 200, 100, 102).frames.at(-1).f;
  assert.deepEqual(spike.layers[3].samples, beats.layers[3].samples);
  const none = runPulse(() => undefined, 100, 101).frames.at(-1).f;
  assert.equal(none.state, "nd");
  assert.ok(E.tracePoints(none.layers[3]).every((p) => p === null), "no rate: every sample missing");
  const zero = runPulse(() => 0, 100, 101).frames.at(-1).f;
  assert.ok(E.tracePoints(zero.layers[3]).every((p) => p === null), "0 bpm draws no beats");

  const inst = E.instance(load("pulse"));
  const at = (t, reduced) => E.frame(inst, { binds: { bpm: 72, tone: "ok", scaled: "72" }, layout: layout(288, 216, 72), t, reduced });
  at(100, false);
  const before = at(100.5, false).layers[3].samples.length;
  const frozen = at(102, true);
  assert.equal(frozen.layers[3].samples.length, before, "reduced motion adds no samples");
  assert.equal(frozen.moving, false);
});

test("pulse: the head text and tone follow the scale", () => {
  const vals = { values: { "actor.heart_rate": { text: "900 bpm", tone: "bad" } } };
  const f = E.frame(E.instance(load("pulse")), { vals, layout: layout(288, 216, 72), t: 1 });
  assert.equal(f.state, "bad");
  assert.deepEqual([f.layers[4].text, f.layers[4].cls], ["Pulse", "r-title"], "the panel title, as the library's");
  const head = f.layers[5].kids.map((k) => [k.text, k.cls, k.a.size]);
  assert.deepEqual(head, [[">200", "r-value t-bad in-line", 12], ["BPM", "r-label in-line", 12]], "the head line at the label size, as the library's");
});

// ------------------------------------------------------------ combat shields

const shieldVals = (total, faces, cms) => ({
  values: total === undefined ? {} : { "ship.shields": { text: `${Math.round(total * 100)}%`, tone: "ok", fraction: total } },
  shieldFaces: faces.map((f) => (f === undefined ? { label: "Face", text: "—", tone: "unknown" } : { label: "Face", text: "x", tone: "ok", fraction: f })),
  weapons: cms === null ? null : { countermeasures: cms },
});
const COMBAT_CASES = [
  ["four faces", shieldVals(0.82, [0.9, 0.3, 0.1, 0], [{ type: "Decoy", amount: 2 }, { type: "NOISE", amount: 7.6 }])],
  ["no faces", shieldVals(0.5, [], [])],
  ["three faces, one missing", shieldVals(0.4, [0.6, undefined, 1], [{ type: "decoy", amount: -3 }])],
  ["spikes past the ends", shieldVals(1.7, [1.4, -0.2, 2, 0.5], null)],
  ["no data", shieldVals(undefined, [], null)],
];

// The library's classes in the app's words (roles, tones); classes that were only paint drop out.
const ROLE_OF = { lbl: "r-label", "g-val": "r-value", "rose-n": "r-value", "face-arc": "r-value", track: "r-track", none: "t-unknown", mark: "r-mark" };
const asRoles = (cls) => cls.split(" ").filter(Boolean).map((c) => (c.startsWith("t-") || c.startsWith("r-") ? c : ROLE_OF[c] || "")).filter(Boolean).sort().join(" ");
function myCombat(f) {
  const texts = [], arcs = [], badges = [];
  const walk = (o) => {
    if (!o || o.on === false) return;
    if (o.items) return o.items.forEach(walk);
    if (o.text !== undefined) texts.push([o.text, n1(o.a.x), n1(o.a.y), n1(o.asked), o.a.anchor, asRoles(o.cls)].join("|"));
    if (o.a && o.a.from !== undefined) arcs.push([asRoles(o.cls), E.arcD(o.a)].join("|"));
    if (o.paint && o.paint.fill === "bg" && o.a.r !== undefined) badges.push([n1(o.a.cx), n1(o.a.cy)].join("|"));
    (o.kids || []).forEach(walk);
  };
  f.layers.forEach(walk);
  return { texts: texts.sort(), arcs: arcs.sort(), badges: badges.sort() };
}
function theirCombat(html) {
  const texts = [...html.matchAll(/<text class="([^"]*)" x="([^"]*)" y="([^"]*)" font-size="([^"]*)" text-anchor="([^"]*)">([^<]*)<\/text>/g)]
    .map((m) => [m[6], Number(m[2]), Number(m[3]), Number(m[4]), m[5], asRoles(m[1])].join("|"));
  const arcs = [...html.matchAll(/<path class="((?:track|face-arc)[^"]*)" d="([^"]*)"\/>/g)].map((m) => [asRoles(m[1]), m[2]].join("|"));
  const badges = [...html.matchAll(/<circle class="face-badge" cx="([^"]*)" cy="([^"]*)"/g)].map((m) => [Number(m[1]), Number(m[2])].join("|"));
  return { texts: texts.sort(), arcs: arcs.sort(), badges: badges.sort() };
}

test("combat shields: every number, word, tone and arc equals the library's combat look", (t) => {
  const w = load("combat-shields");
  let checked = 0;
  for (const [cell, cells] of [[72, 6], [64, 6], [48, 6], [48, 4], [72, 8]]) {
    for (const [what, vals] of COMBAT_CASES) {
      const W = cell * cells, H = cell * cells;
      const f = E.frame(E.instance(w), { vals, layout: layout(W, H, cell), t: 1 });
      const html = L.draw({ look: "combat", kind: "shields", bind: { kind: "shields" } }, libCtx(vals, W, H, cell));
      const mine = myCombat(f), theirs = theirCombat(html);
      assert.deepEqual(mine.arcs, theirs.arcs, `${what} at ${cells} x ${cell}: arcs`);
      assert.deepEqual(mine.badges, theirs.badges, `${what} at ${cells} x ${cell}: badges`);
      assert.deepEqual(mine.texts, theirs.texts, `${what} at ${cells} x ${cell}: texts`);
      assert.equal(f.state, /data-m="nd"/.test(html) ? "nd" : "", `${what}: state`);
      checked += mine.texts.length + mine.arcs.length;
    }
  }
  t.diagnostic(`combat shields: ${checked} texts and arcs equal over 5 sizes and ${COMBAT_CASES.length} cases`);
});

test("combat shields: the faces' values and tones are today's shields() output", () => {
  const w = load("combat-shields");
  for (const [what, vals] of COMBAT_CASES) {
    const s = L.shields(vals);
    const f = E.frame(E.instance(w), { vals, layout: layout(432, 432, 72), t: 1 });
    const faces = f.layers[1].items.map((it) => it.kids[0]).map((o) => [o.text, o.cls.replace("r-value t-", "")]);
    const want = s.faces.length ? s.faces.map((x) => [x.text, x.tone]) : [0, 1, 2, 3].map(() => ["--", "unknown"]);
    assert.deepEqual(faces, want, what);
    assert.equal(f.layers[3].text, s.text, `${what}: total`);
  }
});

// ------------------------------------------------------------ the rocker

const modeVals = (text, spooled) => ({ values: { "ship.master_mode": { text, tone: "info" }, ...(spooled === undefined ? {} : { "ship.master_mode_spooled": { text: spooled ? "YES" : "NO", tone: "info", on: spooled } }) } });
const centreOf = (p) => [p.x + p.w / 2, p.y + p.h / 2];

for (const name of ["nav-scm-rocker", "nav-scm-rocker-3"]) {
  for (const orientation of ["horizontal", "vertical"]) {
    test(`${name}, ${orientation}: each half sends only its own position, then waits for the game`, () => {
      const inst = E.instance(load(name));
      const lay = layout(orientation === "vertical" ? 144 : 288, orientation === "vertical" ? 288 : 144, 72, { options: { orientation } });
      let f = E.frame(inst, { vals: modeVals("NAV"), layout: lay, t: 10 });
      assert.equal(f.state, "");
      const nav = f.press.find((p) => p.id === "nav"), scm = f.press.find((p) => p.id === "scm");
      assert.deepEqual(E.press(inst, f, ...centreOf(nav), 10), { id: "nav", send: { state: "master_mode", position: "nav" } });
      assert.equal(inst.pending, null, "a press on the mode already reported waits for nothing");
      assert.deepEqual(E.press(inst, f, ...centreOf(scm), 10.1), { id: "scm", send: { state: "master_mode", position: "scm" } });
      if (name.endsWith("-3")) {
        const mid = orientation === "vertical" ? [lay.W / 2, (nav.y + nav.h + scm.y) / 2] : [(nav.x + nav.w + scm.x) / 2, nav.y + nav.h / 2];
        assert.equal(E.press(inst, f, ...mid, 10.1), null, "the centre sends nothing");
      }
      assert.equal(E.press(inst, f, 1, 1, 10.1), null, "outside every area sends nothing");
      f = E.frame(inst, { vals: modeVals("NAV"), layout: lay, t: 10.5 });
      assert.equal(f.state, "arm");
      assert.equal(f.layers.at(-1).text, "To SCM, waiting");
      f = E.frame(inst, { vals: modeVals("SCM"), layout: lay, t: 10.8 });
      f = E.frame(inst, { vals: modeVals("SCM"), layout: lay, t: 10.9 });
      assert.equal(f.state, "");
      assert.equal(f.layers.at(-1).text, "Game: SCM");
      E.press(inst, f, ...centreOf(f.press.find((p) => p.id === "nav")), 11);
      assert.equal(E.frame(inst, { vals: modeVals("SCM"), layout: lay, t: 12.9 }).state, "arm");
      assert.equal(E.frame(inst, { vals: modeVals("SCM"), layout: lay, t: 13.1 }).state, "", "after 2 s it shows what the game reports");
    });
  }
}

test("rocker: no data, a mode that is neither, spooling, and the service's modes", () => {
  const two = E.instance(load("nav-scm-rocker"));
  const three = E.instance(load("nav-scm-rocker-3"));
  const lay = layout(432, 144, 72);
  assert.equal(E.frame(two, { vals: { values: {} }, layout: lay, t: 1 }).state, "nd");
  assert.equal(E.frame(two, { vals: { values: {} }, layout: lay, t: 1 }).layers.at(-1).on, false, "the app's NO DATA strip takes the status line's place");
  const stealth = { modes: { master_mode: { kind: "mode", id: "master_mode", freshness: "fresh", raw: "VEHICLE_MASTER_MODE_STEALTH", rawText: "STEALTH" } } };
  const f3 = E.frame(three, { vals: stealth, layout: lay, t: 1 });
  const flat = (o) => (o.kids ? o.kids.flatMap(flat) : [o]);
  assert.ok(f3.layers.flatMap(flat).some((o) => o.on && o.text === "STEALTH"), "the centre names the reported mode");
  assert.equal(f3.layers.at(-1).text, "Game: STEALTH");
  assert.equal(E.frame(two, { vals: modeVals("NAV", false), layout: lay, t: 2 }).state, "arm", "spooling into the reported mode");
  const stale = { modes: { master_mode: { freshness: "stale", position: "nav" } } };
  assert.equal(E.frame(two, { vals: stale, layout: lay, t: 3 }).state, "nd");
  const small = E.frame(E.instance(load("nav-scm-rocker")), { vals: modeVals("SCM"), layout: layout(192, 96, 48), t: 1 });
  assert.equal(small.layers.at(-1).text, "Game SCM", "48 px cells use the short form");
});

test("rocker: at 2 cells of 48 px in Drake the footer has the widget's width, so a mode fits whole", () => {
  const two = E.instance(load("nav-scm-rocker"));
  const foot = (mode) => E.frame(two, { vals: modeVals(mode), layout: layout(90, 90, 48, { pad: 7, mono: true }), t: 1 }).layers.at(-1);
  assert.equal(foot("NAV").text, "Game NAV");
  assert.equal(foot("SCM").text, "Game SCM");
  assert.equal(foot("QUANTUM").text, "Game QUA…", "only a longer word is cut, at the label floor");
  assert.equal(foot("QUANTUM").a.size, 11);
});

// ------------------------------------------------------------ what the app keeps

const tiny = (layers, extra = {}) => {
  const c = E.compile({ format: 1, id: "t", name: "t", tip: "t", layers, ...extra });
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return E.instance(c.widget);
};

test("the text floor: never under 10 px, labels never under the label step, inside a scaled group too", () => {
  const inst = tiny([
    { type: "text", text: "'a'", size: 4 },
    { type: "text", role: "'label'", text: "'b'", size: 4 },
    { type: "group", scale: 0.5, layers: [{ type: "text", text: "'c'", size: 4 }] },
  ]);
  const f = E.frame(inst, { binds: {}, layout: layout(192, 96, 48), t: 1 });
  assert.deepEqual([f.layers[0].a.size, f.layers[1].a.size, f.layers[2].kids[0].a.size], [10, 11, 20]);
});

test("the state's second sign is the app's: only the five states, missing reads as no data", () => {
  for (const [state, want] of [["'warn'", "warn"], ["'blink'", ""], ["missing", "nd"], ["3", ""]]) {
    const f = E.frame(tiny([], { state }), { binds: {}, layout: layout(100, 100, 72), t: 1 });
    assert.equal(f.state, want, state);
  }
});

test("text fitting: shorten with an ellipsis, share a row, skip an overlap", () => {
  const inst = tiny([
    { type: "text", text: "'ABCDEFGHIJKLMNOP'", size: 10, fit: { width: 40 } },
    {
      type: "row", x: 0, y: 20, width: 80, gap: 4, items: [
        { type: "text", text: "'TELEMETRY LINK'", size: 10, shorten: true },
        { type: "text", text: "'LIVE'", size: 10, align: "end" },
      ],
    },
    { type: "text", repeat: { as: "i", from: 0, to: 4, step: 1 }, overlap: "skip", anchor: "'middle'", text: "'WIDE'", size: 10, x: "20 + i * 15", y: 40 },
  ]);
  const f = E.frame(inst, { binds: {}, layout: { ...layout(200, 100, 72), pad: 0 }, t: 1 });
  assert.equal(f.layers[0].text, "ABCDEFG…");
  assert.deepEqual(f.layers[1].kids.map((k) => [k.text, k.a.x, k.a.anchor]), [["TELEMETRY…", 0, "start"], ["LIVE", 80, "end"]]);
  assert.deepEqual(f.layers[2].items.map((it) => it.on), [true, false, true, false, true]);
});

test("press steps: pressed, then sent or refused, then idle, on the app's clock", () => {
  const inst = tiny([{ type: "text", text: "step + ':' + stepArea", size: 10 }], {
    press: [{ id: "go", x: 0, y: 0, w: 50, h: 50, send: { action: "v_toggle_lights" }, steps: { pressed: 500, sent: 1000, refused: 2000 } }],
  });
  const at = (t) => E.frame(inst, { binds: {}, layout: layout(100, 100, 72), t }).layers[0].text;
  const f = E.frame(inst, { binds: {}, layout: layout(100, 100, 72), t: 1 });
  assert.deepEqual(E.press(inst, f, 10, 10, 1), { id: "go", send: { action: "v_toggle_lights" } });
  assert.equal(at(1.2), "pressed:go");
  assert.equal(at(1.7), "sent:go");
  assert.equal(at(2.6), ":");
  E.press(inst, f, 10, 10, 3);
  E.answered(inst, "go", false);
  assert.equal(at(3.7), "refused:go");
  assert.equal(at(5.4), "refused:go");
  assert.equal(at(5.6), ":");
});

test("a press area may place its hold ring: the frame carries the centre, read each frame; a stray key is refused", () => {
  const inst = tiny([], {
    let: { mid: "W / 2" },
    press: [
      { id: "a", x: 0, y: 20, w: "mid", h: 40, ring: { x: 4, y: 20 }, send: { action: "v_open_all_doors" } },
      { id: "b", x: "mid", y: 20, w: "mid", h: 40, send: { action: "v_close_all_doors" } },
    ],
  });
  const f = E.frame(inst, { binds: {}, layout: layout(120, 80, 48), t: 1 });
  assert.deepEqual([f.press[0].ringX, f.press[0].ringY], [4, 20]);
  assert.equal(f.press[1].ringX, undefined, "without it, the ring keeps the area's corner");
  const bad = E.compile({ format: 1, id: "t", name: "t", tip: "t", layers: [], press: [{ id: "a", x: 0, y: 0, w: 1, h: 1, ring: { x: 1, y: 1, z: 1 }, send: { action: "v_eject" } }] });
  assert.match(JSON.stringify(bad.errors), /press\[0\]\.ring/);
});

test("phase and smooth: a pulse from the app's clock, a fade that settles, both still with reduced motion", () => {
  const inst = tiny([{ type: "rect", x: "smooth(target, 0.1)", y: 0, w: 1, h: 1, opacity: "phase(1)" }], { let: { target: "100" } });
  const at = (t, reduced) => E.frame(inst, { binds: {}, layout: layout(100, 100, 72), t, reduced }).layers[0].a;
  assert.equal(at(10).x, 100);
  assert.ok(Math.abs(at(10.25).opacity - 0.25) < 1e-9);
  assert.ok(Math.abs(at(11, true).opacity - 0.25) < 1e-9, "reduced motion freezes the phase");
});

test("a repeat over a bound list names each item's fields", () => {
  const inst = tiny([{ type: "text", repeat: { each: "faces", as: "face", index: "i" }, text: "i + ':' + (known(face.fraction) ? fmt(face.fraction, 1) : '--')", size: 10 }], {
    binds: { faces: { list: "shieldFaces" } },
  });
  const f = E.frame(inst, { vals: { shieldFaces: [{ fraction: 0.5 }, { text: "—" }, { fraction: 1 }] }, layout: layout(100, 100, 72), t: 1 });
  assert.deepEqual(f.layers[0].items.map((o) => o.text), ["0:0.5", "1:--", "2:1.0"]);
});

test("traceD keeps a spike that falls inside one px column", () => {
  const pts = [[0, 50], [0.2, 50], [0.4, 5], [0.6, 50], [1, 50], [2, 50]];
  const d = E.traceD(pts);
  assert.match(d, /L0\.4 5/);
  assert.equal(E.traceD([[0, 1], null, [5, 1]]), "M0 1M5 1");
});

test("tape: numbers at the label size and the four letters at the value size, as the library's CSS sets them", () => {
  const f = E.frame(E.instance(load("heading-tape")), { binds: { h: 10 }, layout: layout(576, 144, 72), t: 1 });
  const words = f.layers[0].items.filter((it) => it.on && it.kids[1].on).map((it) => [it.kids[1].text, it.kids[1].asked]);
  assert.ok(words.length >= 2);
  for (const [word, size] of words) assert.equal(size, /^[NESW]$/.test(word) ? FS[72].value : FS[72].label, word);
});

test("a centred row centres its words on x, gap apart; a gap may be a formula", () => {
  const c = E.compile({ format: 1, id: "t", name: "t", tip: "t", layers: [
    { type: "row", anchor: "'middle'", x: 100, y: 50, width: 200, gap: "mono ? 8 : 3", items: [{ type: "text", text: "'21'", size: 20 }, { type: "text", text: "'C'", size: 10 }] },
  ] });
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  const kids = E.frame(E.instance(c.widget), { binds: {}, layout: layout(200, 100, 72), t: 1 }).layers[0].kids;
  const w21 = 2 * 20 * 0.5, wC = 10 * 0.5;
  assert.deepEqual(kids.map((k) => [k.a.x, k.a.anchor]), [[100 - (w21 + 3 + wC) / 2, "start"], [100 - (w21 + 3 + wC) / 2 + w21 + 3, "start"]]);
});

test("a number the page has no scale for keeps the app's tone and still reads", () => {
  const w = { binds: [{ name: "v", value: "my.pulse", as: "number" }, { name: "tone", value: "my.pulse", as: "tone" }, { name: "scaled", value: "my.pulse", as: "scaled" }] };
  const vals = (r) => ({ values: { "my.pulse": { id: "my.pulse", text: "75 /min", ...r } } });
  assert.deepEqual({ ...E.readBinds(w, vals({ tone: "warn" })) }, { v: 75, tone: "warn", scaled: "75" });
  assert.deepEqual({ ...E.readBinds(w, vals({ tone: "info" })) }, { v: 75, tone: "ok", scaled: "75" });
  assert.deepEqual({ ...E.readBinds(w, vals({ tone: "unknown" })) }, { v: undefined, tone: undefined, scaled: undefined });
});
