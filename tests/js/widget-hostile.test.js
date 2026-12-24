// Widgets from files: hostile files are refused with their key and reason, or drawn safely, and
// the parser never throws anything but its own errors. Our own icons go through as plain data.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const E = require("../../pages/widget-engine.js");
const { widgetFile } = require("./widget-file.js");

const base = (more = {}) => ({ format: 1, id: "x", name: "x", tip: "x", layers: [], ...more });
const refused = (def, key, reason) => {
  const c = E.compile(def);
  assert.ok(c.errors, `accepted: ${JSON.stringify(def).slice(0, 120)}`);
  assert.equal(c.errors[0].key, key);
  if (reason) assert.match(c.errors[0].reason, reason);
};
const layout = { W: 200, H: 100, cell: 72, pad: 9 };
const run = (def, binds = {}, t = 1) => {
  const c = E.compile(def);
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return E.frame(E.instance(c.widget), { binds, layout, t });
};

test("format numbers: a newer one is refused with a clear message, a missing or wrong one too", () => {
  refused(base({ format: 2 }), "format", /made for a newer Hardpoint \(format 2\); this one reads format 1/);
  refused({ id: "x", name: "x", tip: "x", layers: [] }, "format", /required/);
  refused(base({ format: "1" }), "format", /must be 1/);
  refused(base({ format: 0.5 }), "format", /must be 1/);
  assert.equal(E.compile(base({ copiedFrom: { id: "heading-tape", version: "1.0.0" } })).errors, undefined);
});

test("deep nesting is refused: formulas, layers and icon groups", () => {
  refused(base({ let: { a: "(".repeat(40) + "1" + ")".repeat(40) } }), "let.a", /nested deeper than 30/);
  refused(base({ let: { a: "-".repeat(40) + "1" } }), "let.a", /nested deeper than 30/);
  let layer = { type: "line", x1: 0, y1: 0, x2: 1, y2: 1 };
  for (let i = 0; i < 10; i++) layer = { type: "group", layers: [layer] };
  refused(base({ layers: [layer] }), "layers[0]" + ".layers[0]".repeat(8), /nested deeper than 8/);
  refused(base({ let: { a: Array(120).fill("1").join(" + ") } }), "let.a", /more than 200 parts|longer than/);
});

test("huge numbers, NaN and Infinity are refused wherever a file can write a number", () => {
  refused(base({ let: { a: "99999999999" } }), "let.a", /past 1000000000/);
  refused(base({ let: { a: 1e300 } }), "let.a", /within/);
  refused(base({ let: { a: NaN } }), "let.a", /within/);
  refused(base({ let: { a: Infinity } }), "let.a", /within/);
  refused(base({ tables: { t: [Infinity] } }), "tables.t[0]");
  refused(base({ tables: { p: [[0, 0], [NaN, 1]] } }), "tables.p[1][0]");
  refused(JSON.parse('{"format":1,"id":"x","name":"x","tip":"x","layers":[],"let":{"a":1e999}}'), "let.a");
  // Sums that run past any finite number become missing, never Infinity in an attribute.
  const f = run(base({ let: { a: "999999999 * 999999999", big: "a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a * a" }, layers: [{ type: "rect", x: "big", y: 0, w: 1, h: 1 }, { type: "rect", x: "1 / 0", y: 0, w: 1, h: 1 }, { type: "rect", x: 5000000, y: 0, w: 1, h: 1 }] }));
  assert.deepEqual(f.layers.map((l) => l.on), [false, false, false]);
});

test("long strings: formulas, tips and texts are capped", () => {
  refused(base({ let: { a: `'${"x".repeat(500)}'` } }), "let.a", /longer than 400/);
  refused(base({ tip: "x".repeat(201) }), "tip");
  refused(base({ name: "x".repeat(41) }), "name");
  const def = base({ binds: { s: { value: "ship.name", as: "text" } }, layers: [{ type: "text", text: "s + s + s", size: 10 }] });
  const c = E.compile(def);
  const f = E.frame(E.instance(c.widget), { vals: { values: { "ship.name": { text: "y".repeat(5000), tone: "info" } } }, layout, t: 1 });
  assert.equal(f.layers[0].text.length, 200);
});

test("names outside the widget's scope do not exist", () => {
  for (const name of ["window", "document", "globalThis", "process", "require", "self", "this", "fetch", "eval", "Function", "x.constructor", "h.__proto__"]) {
    refused(base({ binds: { h: { value: "ship.heading" } }, let: { a: name } }), "let.a", /no name|cannot be a name/);
  }
  for (const call of ["alert(1)", "eval('1')", "constructor(1)", "Function('x')", "send('v_eject')", "fetch('/')", "random()"]) {
    refused(base({ let: { a: call } }), "let.a", /no function/);
  }
  for (const src of ["a = 1", "a.b.c", "x[0]", "`x`", "a; b", "1 ++ 2 ;", "{}", "=>", "\\u0041"]) {
    refused(base({ let: { a: src } }), "let.a");
  }
  refused(base({ let: { a: "b", b: "a" } }), "let.a", /needs itself \(a -> b -> a\)/);
  refused(base({ tables: { t: { a: 1 } }, let: { a: "t + 1" } }), "let.a", /is a table/);
});

test("markup in text stays text: the engine hands it on as a string, never as markup", () => {
  const bad = '<img src=x onerror="alert(1)"><script>alert(2)</script>';
  const def = base({ binds: { s: { value: "ship.name", as: "text" } }, layers: [{ type: "text", text: "s", size: 10 }] });
  const f = E.frame(E.instance(E.compile(def).widget), { vals: { values: { "ship.name": { text: bad, tone: "info" } } }, layout, t: 1 });
  assert.equal(f.layers[0].text, bad);
  const src = fs.readFileSync(path.join(__dirname, "../../pages/widget-engine.js"), "utf8");
  assert.doesNotMatch(src, /innerHTML|outerHTML|insertAdjacentHTML|document\.write|\beval\(|new Function|DOMParser/, "the engine never parses markup or code");
  assert.match(src, /e\.textContent = o\.text/);
});

test("__proto__, constructor and prototype keys are refused everywhere", () => {
  const withKey = (where) => JSON.parse(`{"format":1,"id":"x","name":"x","tip":"x","layers":[]${where}}`);
  refused(withKey(',"__proto__":{"polluted":1}'), "file.__proto__", /never allowed/);
  refused(withKey(',"binds":{"__proto__":{"value":"ship.heading"}}'), "binds.__proto__", /not a plain name/);
  refused(withKey(',"binds":{"constructor":{"value":"ship.heading"}}'), "binds.constructor", /not a plain name/);
  refused(withKey(',"let":{"__proto__":"1"}'), "let.__proto__");
  refused(withKey(',"let":{"prototype":"1"}'), "let.prototype");
  refused(withKey(',"tables":{"t":{"__proto__":"x"}}'), "tables.t.__proto__", /never allowed/);
  refused(withKey(',"tables":{"constructor":{"a":1}}'), "tables.constructor");
  refused(base({ layers: [JSON.parse('{"type":"line","x1":0,"y1":0,"x2":1,"y2":1,"__proto__":{"onclick":"x"}}')] }), "layers[0].__proto__");
  assert.equal({}.polluted, undefined);
  // An own key named like Object.prototype's members is only a key.
  const f = run(base({ tables: { t: { a: "A" } }, layers: [{ type: "text", size: 10, text: "pick(t, 'constructor', 'no') + pick(t, 'toString', 'no') + pick(t, 'a', 'no')" }] }));
  assert.equal(f.layers[0].text, "nonoA");
});

test("over-budget repeats and over-budget frames stop that widget with a reason", () => {
  const huge = run(base({ layers: [{ type: "line", repeat: { as: "i", from: 0, to: 1000000, step: 1 }, x1: "i", y1: 0, x2: "i", y2: 1 }] }));
  assert.equal(huge.failed, "repeat over 200");
  const tiny = run(base({ layers: [{ type: "line", repeat: { as: "i", from: 0, to: 10, step: 0.0001 }, x1: "i", y1: 0, x2: "i", y2: 1 }] }));
  assert.equal(tiny.failed, "repeat over 200");
  const zero = run(base({ layers: [{ type: "line", repeat: { as: "i", from: 0, to: 10, step: 0 }, x1: "i", y1: 0, x2: "i", y2: 1 }] }));
  assert.equal(zero.failed, "repeat step not above 0");
  const heavy = "sin(i) + cos(j) + sin(i * j) + cos(i + j) + min(i, j, 3) + max(i, j, 4) + clamp(i, 0, j)";
  const slowDef = base({ layers: [{ type: "group", repeat: { as: "i", from: 0, to: 199, step: 1 }, layers: [{ type: "line", repeat: { as: "j", from: 0, to: 199, step: 1 }, x1: heavy, y1: 0, x2: 1, y2: 1 }] }] });
  const inst = E.instance(E.compile(slowDef).widget);
  assert.equal(E.frame(inst, { binds: {}, layout, t: 1 }).failed, "too slow");
  assert.equal(E.frame(inst, { binds: {}, layout, t: 2 }).failed, "too slow", "it stays stopped until the file changes");
});

test("unknown layer types, attributes and classes are refused; paints and filters come only from the app's lists", () => {
  for (const type of ["script", "foreignObject", "image", "use", "a", "iframe", "html", "style"]) refused(base({ layers: [{ type }] }), "layers[0].type", /not a layer type/);
  for (const key of ["onclick", "onload", "href", "xlink:href", "style", "src", "innerHTML", "class", "id", "filterUrl"]) {
    refused(base({ layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1, [key]: "url(javascript:alert(1))" }] }), `layers[0].${key}`, /not a key/);
  }
  // The page's own classes are not file vocabulary: a role is one of the app's six, else nothing.
  refused(base({ layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1, cls: "press" }] }), "layers[0].cls", /not a key/);
  refused(base({ layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1, flags: { lbl: "true" } }] }), "layers[0].flags", /not a key/);
  assert.equal(run(base({ layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1, role: "'w panel'" }] })).layers[0].cls, "");
  assert.equal(run(base({ layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1, role: "'track'", tone: "'warn'" }] })).layers[0].cls, "r-track t-warn");
  refused(base({ layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1, flags: { "w panel": "true" } }] }), "layers[0].flags", /not a key/);
  refused(base({ layers: [{ type: "path", d: "M0 0 L10 10\"/><script>alert(1)</script>" }] }), "layers[0].d", /not plain path data/);
  refused(base({ layers: [{ type: "path", d: "M0 0 url(#x)" }] }), "layers[0].d");
  refused(base({ layers: [{ type: "group", clip: "javascript:alert(1)", layers: [] }] }), "layers[0].clip");
  refused(base({ layers: [{ type: "icon", name: "../secret", x: 0, y: 0, size: 24 }] }), "layers[0].name");
  refused(base({ layers: [{ type: "icon", file: "nope", x: 0, y: 0, size: 24 }] }), "layers[0].file", /no icon/);
  const f = run(base({ layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1, fill: "'url(javascript:alert(1))'", stroke: "'red'", filter: "'url(#x)'", tone: "'<b>'" }] }));
  assert.deepEqual([f.layers[0].paint, f.layers[0].cls], [{}, ""]);
  const ok = run(base({ layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1, fill: "'metal'", stroke: "'lamp-on'", filter: "'glow'", dash: 0.3, dashOffset: 1.25 }] }));
  assert.deepEqual(ok.layers[0].paint, { fill: "metal", stroke: "lamp-on", filter: "glow", dash: [0.3, 0.25] });
});

test("press areas: a formula cannot send, only a named action or position, at most 8 areas", () => {
  refused(base({ press: [{ id: "a", x: 0, y: 0, w: 1, h: 1, send: { action: "send('x')" } }] }), "press[0].send.action");
  refused(base({ press: [{ id: "a", x: 0, y: 0, w: 1, h: 1, send: { type: "press", action: "v_eject" } }] }), "press[0].send.type");
  refused(base({ press: [{ id: "a", x: 0, y: 0, w: 1, h: 1, send: "v_eject" }] }), "press[0].send");
  refused(base({ press: Array.from({ length: 9 }, (_, i) => ({ id: `a${i}`, x: 0, y: 0, w: 1, h: 1, send: { action: "x" } })) }), "press", /more than 8/);
  refused(base({ press: [{ id: "a", x: 0, y: 0, w: 1, h: 1, send: { action: "x" }, wait: 60 }] }), "press[0].wait");
});

test("missing, spiking and out-of-range values stay missing or held, never NaN", () => {
  const def = base({
    binds: { h: { value: "ship.heading" }, s: { value: "ship.shields", as: "fraction" } },
    layers: [
      { type: "text", size: 10, text: "known(h) ? fmt(h, 1) : '--'" },
      { type: "text", size: 10, text: "h + 1" },
      { type: "text", size: 10, text: "fmt(clamp(s, 0, 1), 2)" },
      { type: "rect", x: "h", y: 0, w: 1, h: 1 },
      { type: "text", size: 10, show: "h > 5", text: "'shown'" },
    ],
  });
  const c = E.compile(def);
  const at = (values) => E.frame(E.instance(c.widget), { vals: { values }, layout, t: 1 }).layers;
  const none = at({});
  assert.deepEqual(none.map((l) => l.on), [true, false, false, false, false]);
  assert.equal(none[0].text, "--");
  const dash = at({ "ship.heading": { text: "—", tone: "unknown" } });
  assert.equal(dash[0].text, "--");
  const spike = at({ "ship.heading": { text: "1e308", tone: "info" }, "ship.shields": { text: "900%", tone: "ok", fraction: 9 } });
  assert.equal(spike[2].text, "1.00");
  assert.equal(spike[3].on, false, "a huge value hides the shape, never draws it far away");
  const nan = at({ "ship.heading": { text: "NaN", tone: "info" }, "ship.shields": { text: "?", tone: "ok", fraction: NaN } });
  assert.deepEqual(nan.map((l) => l.on), [true, false, false, false, false]);
});

// ------------------------------------------------------------ fuzz

function rng(seed) {
  let s = seed >>> 0;
  return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 4294967296);
}
const PIECES = ["1", "0.5", ".5", "'a'", '"b"', "h", "x", "true", "false", "missing", "+", "-", "*", "/", "==", "!=", "<", "<=", ">", ">=", "and", "or", "not", "?", ":",
  "(", ")", ",", "min(", "max(", "clamp(", "sin(", "pad(", "pick(t,", "curve(p,", "known(", "phase(", "smooth(", "count(l)", "at(l,", "find(l,", " ", "__proto__", "constructor", "x.y", "1e5", "'", "[", "]", ";", "=", "\u0000", "\u2028", "<script>"];

test("fuzz: 20,000 random formulas either parse or are refused with a reason; none throws anything else, none runs away", () => {
  const next = rng(20261221);
  let parsed = 0, refusedN = 0;
  for (let i = 0; i < 20000; i++) {
    const n = 1 + Math.floor(next() * 14);
    let src = "";
    for (let j = 0; j < n; j++) src += PIECES[Math.floor(next() * PIECES.length)];
    const def = base({
      binds: { h: { value: "ship.heading" }, l: { list: "shieldFaces" } },
      tables: { t: { a: 1 }, p: [[0, 0], [1, 1]] },
      let: { x: src },
      layers: [{ type: "text", size: 10, text: "x" }, { type: "rect", x: "x", y: 0, w: 1, h: 1 }],
    });
    const c = E.compile(def);
    if (c.errors) {
      assert.equal(typeof c.errors[0].reason, "string");
      refusedN++;
      continue;
    }
    parsed++;
    const inst = E.instance(c.widget);
    for (const h of [undefined, 0, -1, 1e9, 359.6]) {
      const f = E.frame(inst, { vals: { values: h === undefined ? {} : { "ship.heading": { text: String(h), tone: "info" } }, shieldFaces: [{ fraction: 0.5 }] }, layout, t: 1 + h / 1e9 || 1 });
      if (f.failed) continue;
      const v = f.layers[1].on ? f.layers[1].a.x : 0;
      assert.ok(Number.isFinite(v), src);
    }
  }
  assert.ok(parsed > 200 && refusedN > 1000, `parsed ${parsed}, refused ${refusedN}`);
});

test("fuzz: random path data is refused or plain", () => {
  const next = rng(7);
  const bits = ["M", "m", "L", "l", "H", "V", "C", "S", "Q", "T", "A", "Z", "z", "0", "1", "-2.5", ".5", "1e3", " ", ",", "<", "\"", "url(", "#"];
  for (let i = 0; i < 5000; i++) {
    let d = "";
    for (let j = 0; j < 1 + Math.floor(next() * 12); j++) d += bits[Math.floor(next() * bits.length)];
    const why = E.pathError(d);
    assert.equal(typeof why, "string");
    if (!why) assert.match(d, /^[MmLlHVCSQTAZz0-9 ,.e-]+$/);
  }
});

// ------------------------------------------------------------ icons as plain geometry

/** Our own icons (pages/icons) read as plain 6a geometry, element for element, for the page-side check. */
function asGeometry(svgText) {
  const root = svgText.match(/<svg([^>]*)>/)[1];
  const attrs = (s) => Object.fromEntries([...s.matchAll(/([A-Za-z-]+)="([^"]*)"/g)].map((m) => [m[1], m[2]]));
  const style = (a) => {
    const out = {};
    if (a.fill) out.fill = a.fill;
    if (a.stroke) out.stroke = a.stroke;
    if (a["stroke-width"]) out.sw = Number(a["stroke-width"]);
    if (a["stroke-linecap"]) out.cap = a["stroke-linecap"];
    if (a["stroke-linejoin"]) out.join = a["stroke-linejoin"];
    if (a["stroke-dasharray"]) out.dash = a["stroke-dasharray"].split(/[ ,]+/).map(Number);
    if (a.transform) {
      const [deg, cx, cy] = a.transform.match(/rotate\(([^)]*)\)/)[1].split(/[ ,]+/).map(Number);
      const r = (deg * Math.PI) / 180, c = Math.cos(r), s = Math.sin(r);
      out.transform = [c, s, -s, c, cx - c * cx + s * cy, cy - s * cx - c * cy];
    }
    return out;
  };
  const ra = attrs(root);
  const shapes = [...svgText.matchAll(/<(path|circle|rect)([^>]*)\/>/g)].map(([, t, rest]) => {
    const a = attrs(rest);
    const geo = { path: ["d"], circle: ["cx", "cy", "r"], rect: ["x", "y", "width", "height", "rx"] }[t];
    const out = { t, ...style(a) };
    for (const k of geo) if (a[k] !== undefined) out[k] = k === "d" ? a.d : Number(a[k]);
    return out;
  });
  return { viewBox: ra.viewBox.split(" ").map(Number), ...style(ra), shapes };
}
/** A tiny stand-in for the DOM: just what buildIcon calls. */
const fakeDoc = {
  createElementNS: (ns, tag) => ({ tag, attrs: {}, kids: [], setAttribute(k, v) { this.attrs[k] = v; }, appendChild(c) { this.kids.push(c); } }),
};
const matrixOf = (t) => (t ? t.match(/matrix\(([^)]*)\)/)[1].split(" ").map(Number) : null);

test("our own icons, sent as geometry, are accepted and draw the same elements and attributes as the files", (t) => {
  const dir = path.join(__dirname, "../../pages/icons");
  const files = fs.readdirSync(dir).filter((f) => f.endsWith(".svg"));
  for (const file of files) {
    const text = fs.readFileSync(path.join(dir, file), "utf8");
    const name = file.replace(/\.svg$/, "");
    const geometry = asGeometry(text);
    const c = E.compile(base({ icons: { [name]: { idle: geometry } }, layers: [{ type: "icon", file: name, x: 0, y: 0, size: 24 }] }));
    assert.equal(c.errors, undefined, `${file}: ${JSON.stringify(c.errors)}`);
    const box = E.buildIcon(c.widget.icons[name].idle, false, fakeDoc);
    const root = text.match(/<svg([^>]*)>/)[1];
    for (const k of ["viewBox", "fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin"]) {
      const want = (root.match(new RegExp(` ${k}="([^"]*)"`)) || [])[1];
      assert.equal(box.attrs[k], want, `${file}: root ${k}`);
    }
    const wantEls = [...text.matchAll(/<(path|circle|rect)([^>]*)\/>/g)];
    assert.equal(box.kids.length, wantEls.length, `${file}: element count`);
    wantEls.forEach(([, tag, rest], i) => {
      const got = box.kids[i];
      assert.equal(got.tag, tag);
      for (const [, k, v] of rest.matchAll(/([a-z-]+)="([^"]*)"/g)) {
        if (k === "transform") {
          const want = asGeometry(`<svg viewBox="0 0 24 24"><${tag} transform="${v}"/></svg>`).shapes[0].transform;
          matrixOf(got.attrs.transform).forEach((x, j) => assert.ok(Math.abs(x - want[j]) < 1e-9, `${file}: transform`));
        } else if (k === "fill" || k === "stroke") assert.equal(got.attrs[k], v === "none" ? "none" : "currentColor", `${file}: ${k}`);
        else if (k === "d") assert.equal(got.attrs.d, v, `${file}: d`);
        else assert.equal(Number(got.attrs[k === "stroke-dasharray" ? "stroke-dasharray" : k]) || got.attrs[k], Number(v) || v, `${file}: ${k}`);
      }
    });
  }
  t.diagnostic(`${files.length} built-in icons`);
});

// tests/fixtures/widget-icons.json is the service's converter (widgets/svg.rs, convert) run over
// pages/icons. It draws every shape as one path of M, L, C and Z; its pixels match the files to
// within anti-aliasing (measured in Chromium, see the stream A report). Here: the page takes every
// icon, and each shape keeps the paint the file gave it.
test("our own icons through the service's converter are all taken, with the files' paint", () => {
  const conv = JSON.parse(fs.readFileSync(path.join(__dirname, "../fixtures/widget-icons.json"), "utf8"));
  const dir = path.join(__dirname, "../../pages/icons");
  const files = fs.readdirSync(dir).filter((f) => f.endsWith(".svg"));
  assert.equal(Object.keys(conv).length, files.length);
  const { icons, refused: out } = E.appIcons(conv);
  assert.deepEqual(out, []);
  for (const file of files) {
    const name = file.replace(/\.svg$/, "");
    const ref = asGeometry(fs.readFileSync(path.join(dir, file), "utf8"));
    const flat = (list) => list.flatMap((sh) => (sh.t === "g" ? flat(sh.shapes) : [sh]));
    const want = flat(ref.shapes).map((sh) => ({ fill: sh.fill || ref.fill, stroke: sh.stroke || ref.stroke, sw: sh.sw || ref.sw, cap: sh.cap || ref.cap, join: sh.join || ref.join, dash: sh.dash }));
    const got = conv[name].shapes.map((sh) => ({ fill: sh.fill, stroke: sh.stroke, sw: sh.sw, cap: sh.cap, join: sh.join, dash: sh.dash }));
    assert.deepEqual(got, want, file);
    const box = E.buildIcon(icons[name], false, fakeDoc);
    assert.equal(box.kids.length, want.length, file);
    for (const k of box.kids) assert.ok(k.tag === "path" && !E.pathError(k.attrs.d), file);
  }
});

test("the app's icons, sent as geometry by the service, are all taken; a bad one is left out by name", () => {
  const dir = path.join(__dirname, "../../pages/icons");
  const map = {};
  for (const f of fs.readdirSync(dir).filter((x) => x.endsWith(".svg"))) map[f.replace(/\.svg$/, "")] = asGeometry(fs.readFileSync(path.join(dir, f), "utf8"));
  map.bad = { viewBox: [0, 0, 24, 24], shapes: [{ t: "script" }] };
  const { icons, refused: out } = E.appIcons(map);
  assert.deepEqual(out, ["bad"]);
  assert.equal(Object.keys(icons).length, Object.keys(map).length - 1);
  assert.equal(E.buildIcon(icons.shields, false, fakeDoc).tag, "svg");
  assert.deepEqual(E.appIcons(null).refused, []);
});

test("hostile icon geometry is refused with its key", () => {
  const icon = (shapes, more = {}) => base({ icons: { cap: { idle: { viewBox: [0, 0, 24, 24], shapes, ...more } } } });
  refused(icon([{ t: "script" }]), "icons.cap.idle.shapes[0].t");
  refused(icon([{ t: "image", href: "x" }]), "icons.cap.idle.shapes[0].t");
  refused(icon([{ t: "path", d: "M0 0 L1 1", onclick: "x" }]), "icons.cap.idle.shapes[0].onclick");
  refused(icon([{ t: "path", d: "M0 0 L1 1", fill: "url(#x)" }]), "icons.cap.idle.shapes[0].fill");
  refused(icon([{ t: "path", d: "M0 0 A1 1 0 2 1 2 2" }]), "icons.cap.idle.shapes[0].d", /arc flag/);
  refused(icon([{ t: "circle", cx: NaN, cy: 0, r: 1 }]), "icons.cap.idle.shapes[0].cx");
  refused(icon([{ t: "circle", cx: 1e9, cy: 0, r: 1 }]), "icons.cap.idle.shapes[0].cx");
  refused(icon([{ t: "polygon", points: [1, 2, 3] }]), "icons.cap.idle.shapes[0].points");
  refused(icon(Array.from({ length: 501 }, () => ({ t: "circle", cx: 1, cy: 1, r: 1 }))), "icons.cap.idle.shapes[500]", /more than 500/);
  let g = [{ t: "circle", cx: 1, cy: 1, r: 1 }];
  for (let i = 0; i < 9; i++) g = [{ t: "g", shapes: g }];
  refused(icon(g), "icons.cap.idle" + ".shapes[0]".repeat(8) + ".shapes", /deeper than 8/);
  refused(base({ icons: { cap: { idle: "cap.svg" } } }), "icons.cap.idle", /service has not read/);
  refused(base({ icons: { cap: { pressed: { viewBox: [0, 0, 24, 24], shapes: [] } } } }), "icons.cap.idle", /needs idle or off/);
  // A missing state falls back to idle.
  const ok = E.compile(base({ icons: { cap: { idle: { viewBox: [0, 0, 24, 24], shapes: [] } } }, layers: [{ type: "icon", file: "cap", state: "'refused'", x: 0, y: 0, size: 24 }] }));
  const f = E.frame(E.instance(ok.widget), { binds: {}, layout, t: 1 });
  assert.equal(f.layers[0].iconState, "idle");
});

// ------------------------------------------------------------ hostile input probes, slice 1

test("a repeat whose step cannot move its number ends: the count is fixed before the loop", () => {
  const probe = (repeat, type = "path") => {
    const layer = type === "path" ? { type, d: "M0 0 L1 1", repeat } : { type, x: 0, y: 0, w: 1, h: 1, repeat };
    const c = E.compile(base({ layers: [layer] }));
    assert.equal(c.errors, undefined, JSON.stringify(c.errors));
    const started = Date.now();
    const f = E.frame(E.instance(c.widget), { binds: {}, layout, t: 1 });
    assert.ok(Date.now() - started < 1000, "ends at once");
    return f;
  };
  const one = probe({ as: "i", from: 1000000000, to: 1000000000, step: 0.00000001 });
  assert.equal(one.layers[0].items.length, 1);
  assert.equal(probe({ as: "i", from: 1000000000, to: 1000000000, step: 0.00000001 }, "rect").layers[0].items.length, 1);
  // Past 2^53 the span itself is not exact (here 256, not 199): refused, never looping.
  assert.equal(probe({ as: "i", from: "999999999 * 999999999", to: "999999999 * 999999999 + 199", step: 1 }).failed, "repeat over 200");
  assert.equal(probe({ as: "i", from: 0, to: 1, step: 0.1 }).layers[0].items.length, 11);
  assert.equal(probe({ as: "i", from: 5, to: 1, step: 1 }).layers[0].items.length, 0);
  assert.equal(probe({ as: "i", from: 1000000000, to: "1000000000 + 1", step: 0.00000001 }).failed, "repeat over 200");
});

test("drawing costs steps and has its own cap: plain paths in repeats cannot make thousands of shapes", () => {
  const plain = { type: "path", d: "M0 0 L1 1", repeat: { as: "i", from: 0, to: 199, step: 1 } };
  const ten = run(base({ layers: Array.from({ length: 10 }, () => plain) }));
  assert.ok(ten.steps >= 10 * 200, `charged ${ten.steps}`);
  const many = run(base({ layers: Array.from({ length: 11 }, () => plain) }));
  assert.equal(many.failed, "over 2000 shapes");
  const nested = run(base({ layers: [{ type: "group", repeat: { as: "i", from: 0, to: 199, step: 1 }, layers: [{ type: "group", repeat: { as: "j", from: 0, to: 199, step: 1 }, layers: [{ ...plain, repeat: { as: "k", from: 0, to: 199, step: 1 } }] }] }] }));
  assert.ok(nested.failed === "over 2000 shapes" || nested.failed === "too slow", nested.failed);
});

test("smooth and phase keep their memory per repeat item", () => {
  const def = base({
    binds: { faces: { list: "shieldFaces" } },
    layers: [{ type: "text", size: 10, repeat: { each: "faces", as: "f" }, text: "fmt(smooth(f.fraction, 0.5), 2)" }],
  });
  const inst = E.instance(E.compile(def).widget);
  const vals = { shieldFaces: [1, 0.5, 0.1, 0].map((fraction) => ({ fraction })) };
  let f;
  for (let t = 1; t < 10; t += 0.1) f = E.frame(inst, { vals, layout, t });
  assert.deepEqual(f.layers[0].items.map((o) => o.text), ["1.00", "0.50", "0.10", "0.00"]);
});

test("icon path text is held only to a runaway length; the service caps commands", () => {
  const pts = Array.from({ length: 701 }, (_, i) => `${i === 0 ? "M" : "L"}${(i * 0.0337).toFixed(3)} ${(12 + Math.sin(i) * 9).toFixed(3)}`).join("");
  assert.ok(pts.length > 9000);
  const c = E.compile(base({ icons: { cap: { idle: { viewBox: [0, 0, 24, 24], shapes: [{ t: "path", d: pts }] } } } }));
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
});

test("names starting app_ or _ are kept for Hardpoint: a file may not define them", () => {
  refused(base({ let: { app_scale: "1" } }), "let.app_scale", /kept for Hardpoint/);
  refused(base({ let: { _x: "1" } }), "let._x", /kept for Hardpoint/);
  refused(base({ binds: { app_h: { value: "ship.heading" } } }), "binds.app_h", /kept for Hardpoint/);
  refused(base({ tables: { _t: [1] } }), "tables._t", /kept for Hardpoint/);
  refused(base({ layers: [{ type: "line", repeat: { as: "_i", from: 0, to: 1, step: 1 }, x1: 0, y1: 0, x2: 1, y2: 1 }] }), "layers[0].repeat.as");
  assert.equal(E.compile(base({ let: { apple: "1", a_b: "2" } })).errors, undefined);
});

test("cell is the board's real cell size; textStep is the type scale's step", () => {
  const def = base({ layers: [{ type: "text", size: 10, text: "fmt(cell, 0) + '/' + fmt(textStep, 0)" }] });
  const at = (lay) => E.frame(E.instance(E.compile(def).widget), { binds: {}, layout: lay, t: 1 }).layers[0].text;
  assert.equal(at({ ...layout, cell: 80 }), "80/72");
  assert.equal(at({ ...layout, cell: 96, textStep: 72 }), "96/72");
  assert.equal(at({ ...layout, cell: 56 }), "56/64");
  assert.equal(at({ ...layout, cell: 48 }), "48/48");
});

// ------------------------------------------------------------ more hostile input probes, slice 1

test("a press area may not move or appear with the clock, directly or through a let", () => {
  const area = (more) => ({ id: "a", x: 0, y: 0, w: 10, h: 10, send: { action: "v_lights" }, ...more });
  const def = (press, lets = {}) => base({ let: lets, press });
  refused(def([area({ show: "phase(1) < 0.5" })]), "press[0].show", /with the clock/);
  refused(def([area({ show: "stepArea == 'b'" })]), "press[0].show", /with the clock/);
  refused(def([area({ x: "smooth(W, 1)" })]), "press[0].x", /with the clock/);
  refused(def([area({ w: "late" })], { late: "waiting == 'a' ? 5 : 10" }), "press[0].w", /with the clock/);
  refused(def([area({ h: "b" })], { a: "step == 'sent' ? 1 : 2", b: "a * 3" }), "press[0].h", /with the clock/);
  // Three areas over one box, picked by the clock: a LIGHTS-then-EJECT drawing.
  refused(def([area({ id: "l", show: "phase(2) < 0.5" }), area({ id: "e", show: "phase(2) >= 0.5", send: { action: "v_eject" } })]), "press[0].show");
  // Binds and options are fine.
  const ok = E.compile(base({ binds: { on: { value: "ship.lights", as: "on" } }, press: [area({ show: "known(on) and not vertical" })] }));
  assert.equal(ok.errors, undefined);
});

test("no data is the app's: all read binds missing raises it, some missing marks them, views of one mode count as there", () => {
  const rocker = E.compile(JSON.parse(fs.readFileSync(widgetFile("nav-scm-rocker"), "utf8"))).widget;
  const healthy = E.frame(E.instance(rocker), { vals: { modes: { master_mode: { freshness: "fresh", position: "nav", spooled: true } } }, layout, t: 1 });
  assert.equal(healthy.state, "", "raw missing on a healthy rocker is no data gap");
  assert.deepEqual(healthy.missing, []);
  const none = E.frame(E.instance(rocker), { vals: {}, layout, t: 1 });
  assert.equal(none.state, "nd");
  // A file with no state of its own still gets the app's no data.
  const plain = E.compile(base({ binds: { a: { value: "ship.heading" }, b: { value: "ship.speed" } }, layers: [{ type: "text", size: 10, text: "known(a) ? fmt(a, 0) : '--'" }, { type: "text", size: 10, text: "known(b) ? fmt(b, 0) : '--'" }] })).widget;
  const at = (values) => E.frame(E.instance(plain), { vals: { values }, layout, t: 1 });
  assert.equal(at({}).state, "nd");
  const some = at({ "ship.heading": { text: "90", tone: "info" } });
  assert.equal(some.state, "");
  assert.deepEqual(some.missing, ["b"]);
  assert.deepEqual(at({ "ship.heading": { text: "90", tone: "info" }, "ship.speed": { text: "5", tone: "info" } }).missing, []);
  // A file cannot hide it: a state formula saying all is well loses to the app.
  const hides = E.compile(base({ binds: { a: { value: "ship.heading" } }, state: "''", layers: [{ type: "text", size: 10, text: "known(a) ? 'x' : 'y'" }] })).widget;
  assert.equal(E.frame(E.instance(hides), { vals: {}, layout, t: 1 }).state, "nd");
  // A bind only a hidden layer reads does not count.
  const hidden = E.compile(base({ binds: { a: { value: "ship.heading" }, b: { value: "ship.speed" } }, layers: [{ type: "text", size: 10, text: "fmt(a, 0)" }, { type: "text", size: 10, show: "known(a)", text: "fmt(b, 0)" }] })).widget;
  assert.equal(E.frame(E.instance(hidden), { vals: { values: { "ship.speed": { text: "5", tone: "info" } } }, layout, t: 1 }).state, "nd");
});

test("the text floor: a positive scale range, squeeze and tilt counted, on the narrower axis", () => {
  const text = (wrap, more = {}) => {
    const def = base({ layers: [wrap({ type: "text", size: 4, text: "'A'", ...more })] });
    const f = E.frame(E.instance(E.compile(def).widget), { binds: {}, layout, t: 1 });
    const flat = (o) => (o.kids ? flat(o.kids[0]) : o);
    return flat(f.layers[0]);
  };
  const g = (more) => (child) => ({ type: "group", ...more, layers: [child] });
  assert.equal(text((x) => x).a.size, 10);
  assert.equal(text(g({ scale: 0.5 })).a.size, 20);
  assert.equal(text(g({ scale: -0.1 })).on, false, "a negative scale draws nothing");
  assert.equal(text(g({ scale: 0 })).on, false);
  assert.equal(text(g({ scale: 0.01 })).on, false);
  assert.equal(text((x) => x, { scaleX: 0.5 }).a.size, 20, "squeezed text is drawn larger, as the page's floor does");
  assert.equal(text((x) => x, { scaleX: 0.01 }).on, false);
  assert.equal(text((x) => x, { scaleX: -1 }).on, false);
  assert.ok(Math.abs(text(g({ tilt: 30, axis: "x" })).a.size - 10 / Math.cos(Math.PI / 6)) < 1e-9, "tilt counted");
  assert.ok(Math.abs(text(g({ tilt: 30, axis: "y" })).a.size - 10 / Math.cos(Math.PI / 6)) < 1e-9);
  assert.equal(text(g({ scale: 2 }), { scaleX: 0.5 }).a.size, 10);
  const label = text((x) => x, { role: "'label'" });
  assert.equal(label.a.size, layout.fs ? layout.fs.label : 12, "a label meets the label step");
});

test("the file's own colours only when the player keeps them", () => {
  const def = base({ options: { iconColours: "file" }, layers: [{ type: "text", size: 10, text: "fileColours ? 'file' : 'theme'" }] });
  const w = E.compile(def).widget;
  const at = (options) => E.frame(E.instance(w), { binds: {}, layout: { ...layout, options }, t: 1 }).layers[0].text;
  assert.equal(at(undefined), "theme");
  assert.equal(at({}), "theme");
  assert.equal(at({ iconColours: "file" }), "file");
});

test("the pages run under a script-src policy: no inline event handlers, no javascript: links, every script tag carries the nonce", () => {
  const dir = path.join(__dirname, "../../pages");
  const files = [];
  const walk = (d) => {
    for (const f of fs.readdirSync(d, { withFileTypes: true })) {
      const p = path.join(d, f.name);
      if (f.isDirectory()) { if (f.name !== "vendor") walk(p); } else if (/\.(js|html)$/.test(f.name)) files.push(p);
    }
  };
  walk(dir);
  for (const f of files) {
    const text = fs.readFileSync(f, "utf8");
    assert.doesNotMatch(text, /\son[a-z]+=["'`\\{$]/i, `${f}: an inline event handler`);
    assert.doesNotMatch(text, /javascript:/i, `${f}: a javascript: link`);
  }
  for (const f of files.filter((x) => x.endsWith(".html"))) {
    for (const tag of fs.readFileSync(f, "utf8").match(/<script\b[^>]*>/g) || []) assert.match(tag, /nonce="__NONCE__"/, `${f}: ${tag}`);
  }
});

test("rocker roles: the title and status are labels, the words lit only on the side the game reports", () => {
  const rocker = E.compile(JSON.parse(fs.readFileSync(widgetFile("nav-scm-rocker"), "utf8"))).widget;
  const lay = { W: 426, H: 138, cell: 72, pad: 9, fs: { label: 11, small: 12, value: 15, big: 22 } };
  const flat = (o) => (o.kids ? o.kids.flatMap(flat) : [o]);
  const texts = (vals) => E.frame(E.instance(rocker), { vals, layout: lay, t: 1 }).layers.flatMap(flat).filter((o) => o.on && o.text !== undefined).map((o) => [o.text, o.cls, o.paint.fill]);
  assert.deepEqual(texts({}), [["Flight mode", "r-title", undefined], ["NAV", "", "faint"], ["SCM", "", "faint"]]);
  const nav = texts({ modes: { master_mode: { freshness: "fresh", position: "nav", spooled: true } } });
  assert.deepEqual(nav, [["Flight mode", "r-title", undefined], ["NAV", "", "lamp-on"], ["SCM", "", "fg"], ["Game: NAV", "r-label", "dim"]]);
  for (const [, cls] of nav) assert.doesNotMatch(cls, /t-warn/);
});
