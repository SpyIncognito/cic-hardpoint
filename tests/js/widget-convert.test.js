"use strict";
// Library looks converted to widget files: each must draw what today's look draws.
const test = require("node:test");
const assert = require("node:assert/strict");
global.HP_GAUGES = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");
const L = require("../../pages/looks-library.js");
const fs = require("node:fs");
const path = require("node:path");
const { widgetFile } = require("./widget-file.js");

const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 64: { label: 11, small: 13, value: 18, big: 28 }, 48: { label: 11, small: 12, value: 15, big: 22 } };
const n1 = (x) => Math.round(x * 10) / 10;
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const unesc = (s) => s.replace(/&(lt|gt|quot|amp);/g, (_, e) => ({ lt: "<", gt: ">", quot: '"', amp: "&" })[e]);
const load = (name) => {
  const c = E.compile(require(widgetFile(name)));
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return c.widget;
};
const layout = (W, H, cell, bars) => ({ W, H, cell, pad: 9, fs: FS[cell], mono: false, label: "", bars });
const libCtx = (vals, W, H, cell, bars) => ({ vals, W, H, pad: 9, fs: FS[cell], cell, bars, mono: false, t: 0, esc, ND: "", ICONS: {}, icon: () => "", keyHtml: () => "", valueLabel: (x) => x, animate() {} });

/** Every drawn shape of a frame, flat. */
function flat(f) {
  const out = [];
  const walk = (o) => {
    if (!o || o.on === false || o.hidden) return;
    if (o.items) return o.items.forEach(walk);
    out.push(o);
    (o.kids || []).forEach(walk);
  };
  f.layers.forEach(walk);
  return out;
}
const COLOUR_TONE = { bar: "", warn: "warn", bad: "bad" };
const nums = (d) => (d.match(/-?\d+(\.\d+)?/g) || []).map((x) => n1(+x)).join(" ");

/**
 * The frame against the library's HTML: bar segments (with the bar's tone), bands, arcs and SVG
 * texts. `skip` leaves out texts the library draws as HTML (titles).
 */
function compare(f, html, what, skip = []) {
  const shapes = flat(f);
  const tones = [...html.matchAll(/<g class="lb t-([a-z]+)">(.*?)<\/g>/g)];
  const theirRects = tones.flatMap((g) => [...g[2].matchAll(/<rect class="(seg-o[nf]+)" x="([^"]*)" y="([^"]*)" width="([^"]*)" height="([^"]*)"\/>/g)]
    .map((m) => [m[1], g[1], +m[2], +m[3], +m[4], +m[5]].join("|"))).sort();
  const myRects = shapes.filter((o) => o.a.w !== undefined && o.a.h !== undefined).map((o) => {
    const on = o.paint.fill !== "bar-off" && o.paint.fill !== "none";
    const tone = on ? COLOUR_TONE[o.paint.fill] || "ok" : o.paint.fill === "none" ? "unknown" : "?";
    return [on ? "seg-on" : "seg-off", tone, n1(o.a.x), n1(o.a.y), n1(o.a.w), n1(o.a.h)].join("|");
  });
  // An off segment's tone is its bar's; a lit one says it by colour.
  const strip = (r) => r.replace(/^seg-off\|[a-z?]+\|/, (m) => (m.includes("unknown") ? m : "seg-off|*|"));
  assert.deepEqual(myRects.map(strip).sort(), theirRects.map(strip).sort(), `${what}: bars`);
  const theirBands = [...html.matchAll(/<path class="band band-(\w+)" d="M([^ ]+) ([^V]+)V([^"]+)"/g)].map((m) => [m[1], +m[2], +m[3], +m[4]].join("|")).sort();
  const myBands = shapes.filter((o) => o.a.x1 !== undefined && (o.paint.stroke === "warn" || o.paint.stroke === "bad")).map((o) => [o.paint.stroke, n1(o.a.x1), n1(o.a.y1), n1(o.a.y2)].join("|")).sort();
  assert.deepEqual(myBands, theirBands, `${what}: bands`);
  const theirArcs = [...html.matchAll(/<path class="g-(trk|fill)( t-\w+)?" d="([^"]*)" stroke-width="([^"]*)"\/>/g)].map((m) => [m[1], (m[2] || "").trim(), nums(m[3]), +m[4]].join("|")).sort();
  const myArcs = shapes.filter((o) => o.a.from !== undefined).map((o) => [o.paint.stroke === "bar-off" ? "trk" : "fill", o.paint.stroke === "bar-off" ? "" : `t-${(/t-(\w+)/.exec(o.cls) || [])[1]}`, nums(E.arcD(o.a)), n1(o.paint.strokeWidth)].join("|")).sort();
  // Each side rounds its own trigonometry: a tenth of a px apart is the same arc.
  const close = (p, q) => p.length === q.length && p.every((x, i) => {
    const [a, b] = [x.split("|"), q[i].split("|")];
    const [na, nb] = [a[2].split(" ").map(Number), b[2].split(" ").map(Number)];
    return a[0] === b[0] && a[1] === b[1] && a[3] === b[3] && na.length === nb.length && na.every((v, k) => Math.abs(v - nb[k]) <= 0.15);
  });
  assert.ok(close(myArcs, theirArcs), `${what}: arcs\n${myArcs.join("\n")}\n${theirArcs.join("\n")}`);
  const theirTexts = [...html.matchAll(/<text class="([^"]*)" x="([^"]*)" y="([^"]*)" font-size="([^"]*)" text-anchor="([^"]*)">([^<]*)<\/text>/g)]
    .map((m) => [unesc(m[6]), +m[2], +m[3], +m[4], m[5]].join("|")).sort();
  const myTexts = shapes.filter((o) => o.text !== undefined && !(typeof skip === "function" ? skip(o) : skip.includes(o.text))).map((o) => [o.text, n1(o.a.x), n1(o.a.y), n1(o.asked), o.a.anchor || "start"].join("|")).sort();
  assert.deepEqual(myTexts, theirTexts, `${what}: texts`);
  return myRects.length + myBands.length + myArcs.length + myTexts.length;
}
const state = (html) => (/data-m="([^"]*)"/.exec(html) || [])[1] || "";

test("column: every segment, band, number and tone equals the library's column", (t) => {
  const w = load("body-temp-column");
  const temps = [undefined, 30, 32, 34.2, 35.4, 36.6, 38.4, 39.5, 41.9, 44];
  let checked = 0;
  for (const bars of ["plain", "segmented"]) {
    for (const [cell, cw, ch] of [[72, 2, 4], [64, 2, 4], [48, 2, 4], [72, 3, 6], [48, 2, 3]]) {
      for (const x of temps) {
        const vals = { values: x === undefined ? {} : { "actor.body_temperature": { text: `${x} °C`, tone: "ok" } } };
        const W = cell * cw, H = cell * ch;
        const what = `${bars} ${cw}x${ch}@${cell} ${x}`;
        const f = E.frame(E.instance(w), { vals, layout: layout(W, H, cell, bars), t: 1 });
        const html = L.draw({ look: "column", kind: "readout", bind: { kind: "readout", id: "actor.body_temperature" } }, libCtx(vals, W, H, cell, bars === "plain" ? "solid" : "segmented"));
        assert.equal(f.state, state(html), `${what}: state`);
        checked += compare(f, html, what, ["Body temp"]);
      }
    }
  }
  t.diagnostic(`column: ${checked} shapes equal`);
});

const SHIELD_CASES = [
  ["no data", { values: {}, shieldFaces: [] }],
  ["full, four faces", { values: { "ship.shields": { text: "100%", tone: "ok", fraction: 1 } }, shieldFaces: [1, 1, 1, 1].map((fraction) => ({ fraction })) }],
  ["mixed", { values: { "ship.shields": { text: "41%", tone: "warn", fraction: 0.41 } }, shieldFaces: [{ fraction: 0.8 }, { fraction: 0.3 }, { fraction: 0.1 }, {}] }],
  ["low, two faces", { values: { "ship.shields": { text: "12%", tone: "bad", fraction: 0.12 } }, shieldFaces: [{ fraction: 0.2 }, { fraction: 0.04 }] }],
  ["six faces", { values: { "ship.shields": { text: "66%", tone: "ok", fraction: 0.66 } }, shieldFaces: [0.9, 0.7, 0.5, 0.49, 0.25, 0].map((fraction) => ({ fraction })) }],
  ["no faces", { values: { "ship.shields": { text: "0%", tone: "bad", fraction: 0 } }, shieldFaces: [] }],
];

test("shield ring: the ring, the number, every face bar and name equal the library's ring", (t) => {
  const w = load("shield-ring");
  let checked = 0;
  for (const bars of ["plain", "segmented"]) {
    for (const [cell, cw, ch] of [[72, 6, 6], [64, 6, 6], [48, 6, 6], [72, 4, 4], [48, 4, 5], [72, 8, 6]]) {
      for (const [name, vals] of SHIELD_CASES) {
        const W = cell * cw, H = cell * ch;
        const what = `${bars} ${cw}x${ch}@${cell} ${name}`;
        const f = E.frame(E.instance(w), { vals, layout: layout(W, H, cell, bars), t: 1 });
        const html = L.draw({ look: "ring", kind: "shields", bind: { kind: "shields" } }, libCtx(vals, W, H, cell, bars === "plain" ? "solid" : "segmented"));
        assert.equal(f.state, state(html), `${what}: state`);
        checked += compare(f, html, what, ["Shields"]);
      }
    }
  }
  t.diagnostic(`shield ring: ${checked} shapes equal`);
});

test("shield face bars: every bar, name and value equal the library's face bars", (t) => {
  const w = load("shield-face-bars");
  let checked = 0;
  for (const mono of [false, true]) {
    for (const bars of ["plain", "segmented"]) {
      for (const [cell, cw, ch] of [[72, 6, 6], [64, 6, 6], [48, 6, 6], [72, 4, 3], [48, 4, 4], [72, 8, 6]]) {
        for (const [name, vals] of SHIELD_CASES) {
          const W = cell * cw, H = cell * ch;
          const what = `${mono ? "mono " : ""}${bars} ${cw}x${ch}@${cell} ${name}`;
          const f = E.frame(E.instance(w), { vals, layout: { ...layout(W, H, cell, bars), mono }, t: 1 });
          const html = L.draw({ look: "facebars", kind: "shields", bind: { kind: "shields" } }, { ...libCtx(vals, W, H, cell, bars === "plain" ? "solid" : "segmented"), mono });
          assert.equal(f.state, state(html), `${what}: state`);
          const head = /<span class="ttl-r gv t-(\w+)">([^<]*)<\/span>/.exec(html);
          const mine = flat(f).find((o) => o.a.anchor === "end" && Math.abs(o.a.y - (9 - 2 + FS[cell].label)) < 0.01);
          assert.equal(mine.text, head[2], `${what}: total`);
          checked += compare(f, html, what, (o) => o === mine || o.text === "Shields");
        }
      }
    }
  }
  t.diagnostic(`shield face bars: ${checked} shapes equal`);
});

const BOOST_CASES = [
  ["no data", {}],
  ["ready", { "ship.boost_reserves": { text: "88%", tone: "ok", fraction: 0.88 }, "ship.boost_engaged": { text: "OFF", tone: "ok", on: false } }],
  ["engaged", { "ship.boost_reserves": { text: "52%", tone: "ok", fraction: 0.52 }, "ship.boost_engaged": { text: "ON", tone: "ok", on: true }, "ship.boost_output": { text: "70%", tone: "ok", fraction: 0.7 } }],
  ["low", { "ship.boost_reserves": { text: "22%", tone: "ok", fraction: 0.22 } }],
  ["critical", { "ship.boost_reserves": { text: "40%", tone: "ok", fraction: 0.4 }, "ship.boost_critical": { text: "ON", tone: "bad", on: true } }],
  ["empty", { "ship.boost_reserves": { text: "0%", tone: "ok", fraction: 0 } }],
];

test("boost meter: the bar, its tone, the output mark, the word and the total equal the library's meter", (t) => {
  const w = load("boost-meter");
  let checked = 0;
  for (const bars of ["plain", "segmented"]) {
    for (const [cell, cw, ch] of [[72, 6, 3], [64, 6, 3], [48, 6, 3], [72, 3, 2], [48, 4, 2], [72, 8, 4]]) {
      for (const [name, values] of BOOST_CASES) {
        const vals = { values };
        const W = cell * cw, H = cell * ch;
        const what = `${bars} ${cw}x${ch}@${cell} ${name}`;
        const f = E.frame(E.instance(w), { vals, layout: layout(W, H, cell, bars), t: 1 });
        const html = L.draw({ look: "boost-meter", kind: "readout", bind: { kind: "readout", id: "ship.boost_reserves" } }, { ...libCtx(vals, W, H, cell, bars === "plain" ? "solid" : "segmented"), ICONS: { boost: true }, icon: () => "<i class=icon></i>" });
        assert.equal(f.state, state(html), `${what}: state`);
        const shapes = flat(f);
        const head = /<span class="ttl-r gv t-(\w+)">([^<]*)<\/span>/.exec(html);
        const word = /<span class="gv t-(\w+)" style="font-size:(\d+)px">([^<]*)<\/span>/.exec(html);
        const texts = shapes.filter((o) => o.text !== undefined).map((o) => o.text);
        assert.ok(texts.includes(head[2]) && texts.includes(word[3]), `${what}: ${texts}`);
        assert.equal(shapes.some((o) => o.a.size === 24), html.includes("<i class=icon>"), `${what}: icon`);
        const mark = /<path class="mark-out" d="M([^ ]+) ([^v]+)v([^"]+)"/.exec(html);
        const mine = shapes.find((o) => o.paint && o.paint.stroke === "accent");
        assert.deepEqual(mine ? [n1(mine.a.x1), n1(mine.a.y1), n1(mine.a.y2 - mine.a.y1)] : null, mark ? [+mark[1], +mark[2], +mark[3]] : null, `${what}: mark`);
        checked += compare(f, html, what, () => true) + 3;
      }
    }
  }
  t.diagnostic(`boost meter: ${checked} shapes equal`);
});

test("pulse sweep: the pen, the cleared gap and the last pass sit where the library's sweep puts them", () => {
  const w = load("pulse-sweep");
  for (const cell of [72, 48]) {
    const inst = E.instance(w);
    const W = 4 * cell, H = 3 * cell;
    const vals = { values: { "actor.heart_rate": { text: "72 bpm", tone: "ok" } } };
    for (let t = 0; t <= 9 + 1e-9; t += 1 / 30) {
      const f = E.frame(inst, { vals, layout: layout(W, H, cell, "plain"), t });
      if (t < 4.5) continue;
      const o = f.layers.find((x) => x.sweep);
      const secs = (W - 18) / cell, x0 = 9, speed = cell, start = t - (t % secs);
      assert.ok(Math.abs(o.head.cx - (x0 + (t - start) * speed)) <= 0.5 * speed / 72 + 0.4, `pen at ${t}`);
      const d = E.sweepD(o);
      const xs = (s) => [...s.matchAll(/[ML](-?[\d.]+) /g)].map((m) => +m[1]);
      if (d.old) assert.ok(Math.min(...xs(d.old)) >= x0 + (t - start + 0.25) * speed - 0.5, `gap at ${t}`);
      assert.ok(Math.max(...xs(d.now)) <= o.head.cx + 0.01, `this pass ends at the pen at ${t}`);
    }
  }
});

test("body figure: the figure, its tone, the heart point and the three rows equal the library's silhouette", (t) => {
  const w = load("body-figure");
  const CASES = [
    ["no data", {}],
    ["healthy", { "actor.health": { text: "92 %", tone: "ok", fraction: 0.92 }, "actor.heart_rate": { text: "72 bpm", tone: "ok" }, "actor.body_temperature": { text: "36.6 °C", tone: "ok" } }],
    ["low", { "actor.health": { text: "38 %", tone: "warn", fraction: 0.38 }, "actor.heart_rate": { text: "130 bpm", tone: "ok" } }],
    ["critical", { "actor.health": { text: "12 %", tone: "bad", fraction: 0.12 }, "actor.body_temperature": { text: "39.9 °C", tone: "ok" } }],
    ["only temperature", { "actor.body_temperature": { text: "33.1 °C", tone: "ok" } }],
  ];
  let checked = 0;
  for (const mono of [false, true]) {
    for (const [cell, cw, ch] of [[72, 6, 8], [64, 6, 8], [48, 6, 8], [72, 4, 4], [48, 4, 4], [72, 3, 3]]) {
      for (const [name, values] of CASES) {
        const vals = { values };
        const W = cell * cw, H = cell * ch;
        const what = `${mono ? "mono " : ""}${cw}x${ch}@${cell} ${name}`;
        const f = E.frame(E.instance(w), { vals, layout: { ...layout(W, H, cell, "plain"), mono }, t: 0.5 });
        const html = L.draw({ look: "silhouette", kind: "readout", bind: { kind: "readout", id: "actor.health" } }, { ...libCtx(vals, W, H, cell, "solid"), mono, t: 0.5 });
        assert.equal(f.state, state(html), `${what}: state`);
        const shapes = flat(f);
        const g = shapes.find((o) => o.a.scale !== undefined);
        const theirs = [...html.matchAll(/<path class="body" transform="translate\(([^ ]+) ([^)]+)\) scale\(([^)]+)\)"/g)][0];
        assert.deepEqual([n1(g.a.x), n1(g.a.y), Math.round(g.a.scale * 1000) / 1000], [+theirs[1], +theirs[2], +theirs[3]], `${what}: figure`);
        const tone = /<g class="fig t-(\w+)">/.exec(html)[1];
        assert.equal(g.kids[0].paint.stroke, { ok: "dim", warn: "warn", bad: "bad", unknown: "faint" }[tone], `${what}: figure tone`);
        const pt = /<circle class="pt[^"]*" cx="([^"]*)" cy="([^"]*)" r="([^"]*)"/.exec(html);
        const mine = shapes.find((o) => o.a.r !== undefined);
        assert.deepEqual([n1(mine.a.cx), n1(mine.a.cy), n1(mine.a.r)], [+pt[1], +pt[2], +pt[3]], `${what}: heart point`);
        checked += compare(f, html, what, ["Body"]) + 2;
      }
    }
  }
  t.diagnostic(`body figure: ${checked} shapes equal`);
});

/** dash.html's own dial, lifted out of the page with what it needs, so the file is checked against the code that draws today's dial. */
function todaysDial(vals, W, H, cell) {
  const src = fs.readFileSync(path.join(__dirname, "../../pages/dash.html"), "utf8");
  const take = (re) => { const m = re.exec(src); assert.ok(m, String(re)); return m[0]; };
  const code = [
    take(/    const n1 = [^\n]*\n/), take(/    const pt = [^\n]*\n/), take(/    function arcAt\([\s\S]*?\n    }\n/), take(/    const rotAt = [^\n]*\n/),
    take(/    const TONE_M = [^\n]*\n/), take(/    const numberOf = [^\n]*\n/), take(/    function dialGauge\(w\) \{[\s\S]*?\n    }\n/),
    "return dialGauge;",
  ].join("");
  const reading = (id) => { const r = vals.values[id]; return r && r.tone !== "unknown" && r.text !== "—" ? r : undefined; };
  const dial = new Function("G", "reading", "boxOf", "fsNow", "cellStep", "getComputedStyle", "document", "esc", "glyph", "valueLabel", "HP_LOOKS", "gaugeSvg", "ND", "DASH", code)(
    global.HP_GAUGES, reading, () => [W, H], () => FS[cell], () => cell, () => ({ getPropertyValue: () => "9" }), { body: {} }, esc,
    (t) => (t === "warn" || t === "bad" ? `<glyph ${t}>` : ""), (x) => x, { defaultLabel: () => "" }, (w, h, body) => `<svg>${body}</svg>`, "", "—");
  return dial({ id: "x", bind: { id: "actor.external_temperature" } });
}

test("outside temperature dial: scale, bands, ticks, numbers, needle and hub equal today's dial", (t) => {
  const w = load("dial-outside-temp");
  let checked = 0;
  for (const [cell, cw, ch] of [[72, 3, 3], [64, 3, 3], [48, 3, 3], [72, 4, 3], [48, 2, 2], [72, 5, 5]]) {
    for (const x of [undefined, -79, -50, -20, 0, 21.4, 45, 70, 95]) {
      const vals = { values: x === undefined ? {} : { "actor.external_temperature": { text: `${x} °C`, tone: "ok" } } };
      const W = cell * cw, H = cell * ch;
      const what = `${cw}x${ch}@${cell} ${x}`;
      const f = E.frame(E.instance(w), { vals, layout: layout(W, H, cell, "plain"), t: 1 });
      const html = todaysDial(vals, W, H, cell);
      assert.equal(f.state, state(html), `${what}: state`);
      const shapes = flat(f);
      const arcs = shapes.filter((o) => o.a.from !== undefined).map((o) => [o.paint.stroke, nums(E.arcD(o.a)), o.paint.stroke === "faint" ? "" : n1(o.paint.strokeWidth)].join("|")).sort();
      const theirArcs = [...html.matchAll(/<path class="(scale|band band-(\w+))" d="([^"]*)"(?: stroke-width="([^"]*)")?\/>/g)].map((m) => [m[2] || "faint", nums(m[3]), m[4] ? +m[4] : ""].join("|")).sort();
      assert.equal(arcs.length, theirArcs.length, `${what}: arcs`);
      arcs.forEach((a, i) => {
        const [p, q] = [a.split("|"), theirArcs[i].split("|")];
        assert.equal(p[0] + p[2], q[0] + q[2], `${what}: arc ${i}`);
        p[1].split(" ").forEach((v, k) => assert.ok(Math.abs(v - q[1].split(" ")[k]) <= 0.15, `${what}: arc ${a} / ${theirArcs[i]}`));
      });
      const ticks = shapes.filter((o) => o.a.x1 !== undefined && o.paint.stroke === "dim").map((o) => [o.a.x1, o.a.y1, o.a.x2, o.a.y2].map(n1).join(" ")).sort();
      const theirTicks = [...html.matchAll(/<path class="tick" d="M([^ ]+) ([^L]+)L([^ ]+) ([^"]+)"/g)].map((m) => [m[1], m[2], m[3], m[4]].map(Number).join(" ")).sort();
      assert.deepEqual(ticks, theirTicks, `${what}: ticks`);
      const nums2 = shapes.filter((o) => o.text !== undefined && o.a.anchor === "middle").map((o) => [o.text, n1(o.a.x), n1(o.a.y)].join("|")).sort();
      const theirNums = [...html.matchAll(/<text class="lbl" x="([^"]*)" y="([^"]*)" text-anchor="middle">([^<]*)<\/text>/g)].map((m) => [m[3], +m[1], +m[2]].join("|")).sort();
      assert.deepEqual(nums2, theirNums, `${what}: scale numbers`);
      const needle = /<line class="needle rot t-(\w+)" x1="([^"]*)" y1="([^"]*)" x2="([^"]*)" y2="([^"]*)" stroke-width="([^"]*)" style="transform-origin:[^;]*;transform:rotate\(([^)]*)deg\);opacity:(\d)"/.exec(html);
      const mine = shapes.find((o) => o.cls && o.cls.includes("r-value") && o.a.x1 !== undefined);
      assert.equal(Boolean(mine), needle[8] === "1", `${what}: needle shown`);
      if (mine) {
        const a = (+needle[7] * Math.PI) / 180, len = +needle[3] - +needle[5];
        assert.ok(Math.abs(mine.a.x2 - (+needle[2] + len * Math.sin(a))) < 0.1 && Math.abs(mine.a.y2 - (+needle[3] - len * Math.cos(a))) < 0.1, `${what}: needle`);
        assert.equal(n1(mine.paint.strokeWidth), +needle[6], `${what}: needle width`);
        assert.ok(mine.cls.includes(`t-${needle[1]}`), `${what}: needle tone`);
      }
      const hub = /<circle class="hub" cx="([^"]*)" cy="([^"]*)" r="([^"]*)"/.exec(html);
      const myHub = shapes.find((o) => o.a.r !== undefined && o.a.from === undefined);
      assert.deepEqual([myHub.a.cx, myHub.a.cy, myHub.a.r].map(n1), [+hub[1], +hub[2], +hub[3]], `${what}: hub`);
      const value = /<span class="gv t-\w+">([^<]*)<\/span>/.exec(html)[1];
      assert.ok(shapes.some((o) => o.text === unesc(value)), `${what}: value ${value}`);
      assert.equal(shapes.some((o) => o.a.size !== undefined && o.text === undefined), html.includes("<glyph"), `${what}: caution mark`);
      checked += arcs.length + ticks.length + nums2.length + 3;
    }
  }
  t.diagnostic(`outside temperature dial: ${checked} shapes equal`);
});

test("session: every row's rule, key and value equal the library's session panel", (t) => {
  const w = load("session");
  const LINK = { live: ["LIVE", true], waiting: ["WAITING", false], idle: ["IDLE", false] };
  const CASES = [
    ["live, in ship", "live", true, { "ship.name": { text: "Cutlass Black", tone: "info" }, "actor.locomotion": { text: "seated", tone: "info" }, "actor.crew_role": { text: "pilot", tone: "info" }, "actor.seat": { text: "pilot_seat", tone: "info" } }],
    ["waiting, on foot", "waiting", false, { "actor.locomotion": { text: "on_foot", tone: "info" } }],
    ["idle, nothing else", "idle", false, {}],
    ["long ship name", "live", true, { "ship.name": { text: "Anvil Carrack Expedition W/C8X", tone: "info" } }],
  ];
  let checked = 0;
  for (const [cell, cw, ch] of [[72, 6, 6], [72, 4, 3], [64, 4, 4], [48, 4, 3], [48, 6, 6]]) {
    for (const [name, link, inShip, rest] of CASES) {
      const [text, on] = LINK[link];
      const values = { ...rest, "app.link": { text, on, tone: on ? "ok" : "off" }, "app.in_ship": { text: inShip ? "IN SHIP" : "ON FOOT", on: inShip, tone: inShip ? "ok" : "off" } };
      const W = cell * cw, H = cell * ch;
      const what = `${cw}x${ch}@${cell} ${name}`;
      const f = E.frame(E.instance(w), { vals: { values }, layout: layout(W, H, cell), t: 0 });
      const html = L.draw({ look: "session", kind: "status", bind: { kind: "status" } }, libCtx({ link, inShip, values }, W, H, cell));
      const shapes = flat(f);
      const theirRules = [...html.matchAll(/<path class="rule" d="M([^ ]+) ([^H]+)H([^"]+)"/g)].map((m) => [+m[1], +m[2], +m[3]].join("|"));
      const myRules = shapes.filter((o) => o.a.x1 !== undefined).map((o) => [n1(o.a.x1), n1(o.a.y1), n1(o.a.x2)].join("|"));
      assert.deepEqual(myRules, theirRules, `${what}: rules`);
      const theirTexts = [...html.matchAll(/<text class="([^"]*)" x="([^"]*)" y="([^"]*)" font-size="([^"]*)" text-anchor="([^"]*)">([^<]*)<\/text>/g)]
        // The app's CSS draws an SVG label at the label size whatever its font-size says (.gauge svg text.lbl).
        .map((m) => [m[1] === "lbl" ? "label" : "value", +m[2], +m[3], m[1] === "lbl" ? FS[cell].label : +m[4], m[5], unesc(m[6])].join("|"));
      const myTexts = shapes.filter((o) => o.text !== undefined && o.text !== "Session")
        .map((o) => [o.cls.includes("r-label") ? "label" : "value", n1(o.a.x), n1(o.a.y), n1(o.a.size), o.a.anchor, o.text].join("|"));
      // The library cuts a long value by a character count, the file by measured width: the cut may differ by a letter.
      const cutless = (s) => s.replace(/\|([^|]*)…$/, (_, v) => `|${v.slice(0, 8)}…`);
      assert.deepEqual(myTexts.map(cutless), theirTexts.map(cutless), `${what}: texts`);
      checked += myRules.length + myTexts.length;
    }
  }
  t.diagnostic(`session: ${checked} shapes equal`);
});

/** The keys a library look draws: each dseg's box and what it hands the page's keyHtml. */
function libKeys(look, vals, W, H, cell, mono, bind) {
  const keys = [];
  const html = L.draw({ look, kind: bind.kind, bind }, { ...libCtx(vals, W, H, cell, "segmented"), mono,
    keyHtml: (k) => { keys.push({ m: k.m, words: k.words.map((x) => x[1]) }); return ""; } });
  const boxes = [...html.matchAll(/<div class="dseg" style="left:([^p]+)px;top:([^p]+)px;width:([^p]+)px;height:([^p]+)px"/g)].map((m) => m.slice(1, 5).map(Number));
  return { state: /data-m="(\w*)"/.exec(html)[1], keys: keys.map((k, i) => ({ ...k, box: boxes[i] })) };
}
/** The keys a file draws, shown ones only, in the same form. */
function fileKeys(f) {
  const out = [];
  const walk = (o) => {
    if (!o || o.on === false || o.hidden) return;
    if (o.key) return out.push({ m: o.m === undefined ? "nd" : o.m, words: o.words, box: o.box.map(n1) });
    (o.kids || []).forEach(walk);
    (o.items || []).forEach(walk);
  };
  f.layers.forEach(walk);
  return out;
}

test("doors: every key's box, word and meaning equal the library's doors", (t) => {
  global.HP_KEY = require("../../pages/widget-key.js");
  const w = load("doors");
  const CASES = [
    ["open, unlocked", "OPEN", { position: "off" }],
    ["shut, locked", "SHUT", { position: "on" }],
    ["locks moving", "SHUT", { position: "off", movingTo: "on" }],
    ["only the doors", "OPEN", null],
    ["nothing", null, null],
  ];
  let checked = 0;
  for (const mono of [false, true]) {
    for (const [cell, cw, ch] of [[72, 4, 3], [48, 4, 3], [72, 6, 4], [64, 4, 3]]) {
      for (const [name, doorsText, lock] of CASES) {
        const values = doorsText ? { "ship.doors": { text: doorsText, tone: "info" } } : {};
        const modes = lock ? { door_locks: { freshness: "fresh", ...lock } } : {};
        const toggles = lock ? { door_locks: { on: lock.position === "on", movingTo: lock.movingTo === undefined ? undefined : lock.movingTo === "on" } } : {};
        const W = cell * cw, H = cell * ch, what = `${mono ? "mono " : ""}${cw}x${ch}@${cell} ${name}`;
        const f = E.frame(E.instance(w), { vals: { values, modes }, layout: { ...layout(W, H, cell), mono }, t: 0 });
        const lib = libKeys("doors", { values, toggles }, W, H, cell, mono, { kind: "toggle", id: "door_locks" });
        assert.equal(f.state, lib.state, `${what}: state`);
        assert.deepEqual(fileKeys(f), lib.keys, `${what}: keys`);
        checked += lib.keys.length;
      }
    }
  }
  t.diagnostic(`doors: ${checked} keys equal`);
});

test("zone chips: every chip's box, word and meaning equal the library's chips", (t) => {
  global.HP_KEY = require("../../pages/widget-key.js");
  const w = load("zone-chips");
  const CASES = [
    ["armistice and law", { "location.armistice": { text: "ON", tone: "ok", on: true }, "location.jurisdiction": { text: "Stanton", tone: "info" } }],
    ["no armistice, long law", { "location.armistice": { text: "OFF", tone: "off", on: false }, "location.jurisdiction": { text: "United Empire of Earth", tone: "info" } }],
    ["only law", { "location.jurisdiction": { text: "Pyro", tone: "info" } }],
    ["only armistice", { "location.armistice": { text: "ON", tone: "ok", on: true } }],
    ["nothing", {}],
  ];
  let checked = 0;
  for (const mono of [false, true]) {
    for (const [cell, cw, ch] of [[72, 6, 2], [48, 6, 2], [72, 3, 2], [48, 3, 2], [64, 4, 2]]) {
      for (const [name, values] of CASES) {
        const W = cell * cw, H = cell * ch, what = `${mono ? "mono " : ""}${cw}x${ch}@${cell} ${name}`;
        const f = E.frame(E.instance(w), { vals: { values }, layout: { ...layout(W, H, cell), mono }, t: 0 });
        const lib = libKeys("zone-chips", { values }, W, H, cell, mono, { kind: "readout", id: "location.armistice" });
        assert.equal(f.state, lib.state, `${what}: state`);
        assert.deepEqual(fileKeys(f), lib.keys, `${what}: keys`);
        checked += lib.keys.length;
      }
    }
  }
  t.diagnostic(`zone chips: ${checked} keys equal`);
});

test("pip stack: names, adjust boxes, pips and every power key equal the library's stack", (t) => {
  global.HP_KEY = require("../../pages/widget-key.js");
  const w = load("pip-stack");
  const on = (x) => ({ text: x ? "ON" : "OFF", on: x, tone: x ? "ok" : "off" });
  const CASES = [
    ["all on", { "power.powerplants": on(true), "power.engines": on(true), "power.weapons": on(true), "power.coolers": on(true), "power.life_support": on(true), "power.gravity_generators": on(true), "power.sensors": on(true), "power.shield_generators": on(true), "power.shield_emitters": on(true) }, {}],
    ["toggles beat values", { "power.engines": on(true), "power.shield_generators": on(true) }, { "power.thrusters": "off", "power.shields": "off", "power.weapons": "on" }],
    ["only toggles", {}, { "power.thrusters": "on" }],
    ["nothing", {}, {}],
  ];
  let checked = 0;
  for (const mono of [false, true]) {
    for (const [cell, cw, ch] of [[72, 9, 5], [48, 9, 5], [72, 12, 6], [64, 9, 4]]) {
      for (const [name, values, positions] of CASES) {
        const modes = Object.fromEntries(Object.entries(positions).map(([id, p]) => [id, { freshness: "fresh", position: p }]));
        const toggles = Object.fromEntries(Object.entries(positions).map(([id, p]) => [id, { on: p === "on" }]));
        const W = cell * cw, H = cell * ch, what = `${mono ? "mono " : ""}${cw}x${ch}@${cell} ${name}`;
        const f = E.frame(E.instance(w), { vals: { values, modes }, layout: { ...layout(W, H, cell), mono }, t: 0 });
        const html = L.draw({ look: "pip-stack", kind: "status", bind: { kind: "status" } }, { ...libCtx({ values, toggles }, W, H, cell), mono });
        assert.equal(f.state, state(html), `${what}: state`);
        const shapes = flat(f);
        const theirRects = [...html.matchAll(/<rect class="(adj|pip)" x="([^"]*)" y="([^"]*)" width="([^"]*)" height="([^"]*)"\/>/g)].map((m) => m.slice(2, 6).map(Number).join("|")).sort();
        const myRects = shapes.filter((o) => o.a.w !== undefined && !o.key).map((o) => [o.a.x, o.a.y, o.a.w, o.a.h].map(n1).join("|")).sort();
        assert.deepEqual(myRects, theirRects, `${what}: boxes and pips`);
        const theirTexts = [...html.matchAll(/<text class="([^"]*)" x="([^"]*)" y="([^"]*)" font-size="([^"]*)" text-anchor="([^"]*)">([^<]*)<\/text>/g)].map((m) => [unesc(m[6]), +m[2], +m[3], m[5]].join("|")).sort();
        const myTexts = shapes.filter((o) => o.text !== undefined && o.a.anchor === "middle").map((o) => [o.text, n1(o.a.x), n1(o.a.y), o.a.anchor].join("|")).sort();
        assert.deepEqual(myTexts, theirTexts, `${what}: texts`);
        const theirKeys = [...html.matchAll(/<div class="pkey [^"]*"[^>]*style="left:([^p]+)px;top:([^p]+)px;width:([^p]+)px;height:([^p]+)px"><div class="key" data-m="(\w+)">/g)].map((m) => [...m.slice(1, 5).map(Number), m[5]].join("|"));
        const myKeys = fileKeys(f).map((k) => [...k.box, k.m].join("|"));
        assert.deepEqual(myKeys, theirKeys, `${what}: keys`);
        checked += myRects.length + myTexts.length + myKeys.length;
      }
    }
  }
  t.diagnostic(`pip stack: ${checked} shapes equal`);
});

/** What a library tile hands the page's keyHtml: meaning (landed as ok), icon, label, word and sub-word. */
function libTile(look, vals, W, H, bind, label) {
  let k;
  const html = L.draw({ look, kind: bind.kind, bind, label }, { ...libCtx(vals, W, H, 72), keyHtml: (x) => { k = x; return ""; } });
  const words = k.words.map((x) => x[1]);
  return { m: / landed/.test(html) ? "ok" : k.m, icon: k.ic, label: words[0], words: [words[1]], sub: words[2] || "" };
}
function fileTile(f) {
  const o = f.layers[0];
  return { m: o.m, icon: o.icon, label: o.label, words: o.words, sub: o.sub };
}

test("gear tile, gravity and atmosphere tiles: meaning, icon, label, word and sub-word equal the library's tiles", (t) => {
  const W = 208, H = 136;
  const run = (file, look, bind, cases) => {
    const w = load(file);
    for (const [name, vals, label] of cases) {
      const modes = {};
      const toggles = (vals.toggles) || {};
      for (const [id, x] of Object.entries(toggles)) modes[id] = { freshness: "fresh", ...(x.on !== undefined ? { position: x.on ? "on" : "off" } : {}), ...(x.movingTo !== undefined ? { movingTo: x.movingTo ? "on" : "off" } : {}) };
      const f = E.frame(E.instance(w), { vals: { values: vals.values || {}, modes }, layout: { ...layout(W, H, 72), label: label || "" }, t: 0 });
      assert.deepEqual(fileTile(f), libTile(look, vals, W, H, bind, label), `${file} ${name}`);
    }
    return cases.length;
  };
  const on = (x) => ({ text: x ? "ON" : "OFF", on: x, tone: x ? "ok" : "off" });
  let n = run("gear-tile", "gear-tile", { kind: "toggle", id: "gear" }, [
    ["up", { toggles: { gear: { on: false } } }],
    ["down", { toggles: { gear: { on: true } }, values: { "ship.landed": on(false) } }],
    ["landed", { toggles: { gear: { on: true } }, values: { "ship.landed": on(true) } }],
    ["deploying", { toggles: { gear: { on: false, movingTo: true } } }],
    ["retracting", { toggles: { gear: { on: true, movingTo: false } } }],
    ["no data", {}],
    ["own label", { toggles: { gear: { on: false } } }, "Wheels"],
  ]);
  const grav = (x) => ({ values: { "actor.gravity": { text: `${x} G`, tone: "ok" } } });
  n += run("state-gravity", "state-tile", { kind: "value", id: "actor.gravity" }, [["1 G", grav(1)], ["0.1 G", grav(0.1)], ["2.4 G", grav(2.4)], ["no data", {}]]);
  const atm = (air, p, temp) => ({ values: { "actor.breathable": on(air), ...(p === undefined ? {} : { "actor.pressure": { text: `${p} atm`, tone: "ok" } }), ...(temp === undefined ? {} : { "actor.external_temperature": { text: `${temp} °C`, tone: "ok" } }) } });
  n += run("state-atmosphere", "state-tile", { kind: "value", id: "actor.breathable" }, [
    ["ok", atm(true, 1)], ["thin, low pressure", atm(true, 0.4)], ["thin, hot", atm(true, 1, 80)], ["no air", atm(false, 0)], ["air, no pressure", atm(true)], ["no data", {}],
  ]);
  t.diagnostic(`tiles: ${n} states equal`);
});

test("pip stack: thrusters, weapons and shields keys switch their system on or off by the toggle's mode", () => {
  global.HP_KEY = require("../../pages/widget-key.js");
  const w = load("pip-stack");
  const W = 9 * 72, H = 5 * 72;
  for (const [id, pos, want] of [["power.thrusters", "on", "off"], ["power.weapons", "off", "on"], ["power.shields", "on", "off"]]) {
    const inst = E.instance(w);
    const f = E.frame(inst, { vals: { values: {}, modes: { [id]: { freshness: "fresh", position: pos } } }, layout: layout(W, H, 72), t: 0 });
    const ids = new Set(w.press.filter((p) => p.send.state === id).map((p) => p.id));
    const P = f.press.find((p) => p.on && ids.has(p.id));
    assert.deepEqual(E.press(inst, f, P.x + P.w / 2, P.y + P.h / 2, 0).send, { state: id, position: want }, id);
  }
  // The other systems have no game action: their keys show, but press nothing.
  assert.equal(load("pip-stack").press.length, 6);
});
