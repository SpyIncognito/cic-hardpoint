// Widgets from files: the page side of the engine (mount, draw), on a minimal stand-in for the DOM.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { widgetFile } = require("./widget-file.js");

class Node {
  constructor(tag) {
    this.tag = tag;
    this.attrs = {};
    this.kids = [];
    this.parentNode = null;
    this.dataset = {};
    this.hidden = false;
    this.title = "";
    this.textContent = "";
    this.className = "";
    this.style = { setProperty() {} };
    this.writes = 0;
  }
  setAttribute(k, v) { this.attrs[k] = String(v); this.writes++; }
  removeAttribute(k) { delete this.attrs[k]; this.writes++; }
  appendChild(c) { c.parentNode = this; this.kids.push(c); return c; }
  insertBefore(c, ref) { c.parentNode = this; const i = this.kids.indexOf(ref); this.kids.splice(i < 0 ? this.kids.length : i, 0, c); return c; }
  append(...cs) { for (const c of cs) this.appendChild(c); }
  remove() { if (this.parentNode) this.parentNode.kids = this.parentNode.kids.filter((k) => k !== this); this.parentNode = null; }
  get firstChild() { return this.kids[0]; }
  get isConnected() { return true; }
  addEventListener(type, fn) { (this.on || (this.on = {}))[type] = fn; }
  fire(type, x, y) { if (this.on && this.on[type]) this.on[type]({ clientX: x, clientY: y }); }
  getBoundingClientRect() { return { left: 0, top: 0, width: 200, height: 100 }; }
}
global.document = { createElementNS: (ns, tag) => new Node(tag), createElement: (tag) => new Node(tag), hidden: false, addEventListener() {}, head: new Node("head") };
const E = require("../../pages/widget-engine.js");

const LAYOUT = { W: 186, H: 138, cell: 48, pad: 9, fs: { label: 11, small: 12, value: 15, big: 22 }, mono: false, label: "" };
const pulse = () => E.compile(JSON.parse(fs.readFileSync(widgetFile("pulse"), "utf8"))).widget;
const vals = (bpm) => ({ values: { "actor.heart_rate": { text: `${bpm} bpm`, tone: "ok" } } });
const all = (n, tag) => [n, ...n.kids.flatMap((k) => all(k, tag))].filter((x) => !tag || x.tag === tag);

/** The trace's vertices on screen, read back from its pieces' path text and their slide. */
function drawnVertices(view) {
  const slide = all(view.el).find((n) => n.tag === "g" && /^translate/.test(n.attrs.transform || "") && n.kids.every((k) => k.tag === "path"));
  const dx = Number(/translate\(([-\d.]+)/.exec(slide.attrs.transform)[1]);
  const pts = [];
  for (const p of slide.kids) for (const m of (p.attrs.d || "").matchAll(/([ML])([-\d.]+) ([-\d.]+)/g)) pts.push({ cmd: m[1], x: Number(m[2]) + dx, y: Number(m[3]) });
  return { slide, pts };
}

test("the trace drawn in pieces shows the samples: every vertex is a sample, each spike stays, no gap inside", () => {
  const view = E.mount(pulse(), { icon: () => null, send() {} });
  let bpm = 60;
  for (let t = 100; t < 112; t += 1 / 30) {
    if (t > 104) bpm = 150;
    if (t > 108) bpm = 45;
    view.update(vals(bpm), LAYOUT);
    view.draw(t, false);
  }
  const layer = view.last.layers.find((l) => l.samples);
  const want = E.tracePoints(layer).filter(Boolean);
  const { slide, pts } = drawnVertices(view);
  assert.ok(slide.kids.length > 2, `pieces: ${slide.kids.length}`);
  const left = layer.scroll.x1 - (layer.scroll.now - layer.scroll.keep) * layer.scroll.speed;
  const shown = pts.filter((p) => p.x >= left);
  for (const p of shown) assert.ok(want.some((q) => Math.abs(q[0] - p.x) < 0.03 && Math.abs(q[1] - p.y) < 0.02), `vertex ${p.x},${p.y} is no sample`);
  const ys = want.filter((q) => q[0] >= left + 1).map((q) => q[1]);
  for (const extreme of [Math.min(...ys), Math.max(...ys)]) assert.ok(shown.some((p) => Math.abs(p.y - extreme) < 0.02), `extreme ${extreme} kept`);
  // Each piece after the first starts where the last ended, so the line has no break.
  for (let i = 1; i < slide.kids.length; i++) {
    const prev = [...slide.kids[i - 1].attrs.d.matchAll(/([-\d.]+) ([-\d.]+)/g)].pop();
    const first = /^M([-\d.]+) ([-\d.]+)/.exec(slide.kids[i].attrs.d);
    assert.deepEqual([first[1], first[2]], [prev[1], prev[2]], `piece ${i} carries on`);
  }
  assert.ok(pts.filter((p) => p.cmd === "M").length === slide.kids.length, "no break inside a piece");
  // Old pieces go: the pieces cover the window, not the whole run.
  assert.ok(slide.kids.length <= Math.ceil((layer.scroll.x1 - layer.scroll.x0) / 24) + 2, `pieces ${slide.kids.length}`);
  view.destroy();
});

test("a frame rewrites only the newest piece of the trace", () => {
  const view = E.mount(pulse(), { icon: () => null, send() {} });
  for (let t = 100; t < 106; t += 1 / 30) { view.update(vals(72), LAYOUT); view.draw(t, false); }
  const { slide } = drawnVertices(view);
  const before = slide.kids.map((k) => k.writes);
  view.update(vals(72), LAYOUT);
  view.draw(106 + 1 / 30, false);
  const after = slide.kids.map((k) => k.writes);
  const changed = after.filter((w, i) => w !== before[i]).length;
  assert.ok(changed <= 2, `${changed} pieces rewritten`);
  view.destroy();
});

test("the board's trace samples are capped together: the widget that would pass the cap stops with a reason", () => {
  // A 60 s trace keeps 12,002 samples: five of them pass the board's 60,000.
  const long = E.compile({ format: 1, id: "long", name: "long", tip: "long", layers: [{ type: "trace", x0: 0, x1: 100, seconds: 60, y: 50, amp: 10, sample: "0" }] }).widget;
  const views = [];
  let stopped = null;
  for (let i = 0; i < 10 && !stopped; i++) {
    const v = E.mount(long, { icon: () => null, send() {} });
    views.push(v);
    v.update({}, LAYOUT);
    v.draw(100, false);
    if (v.last.failed) stopped = { i, why: v.last.failed };
  }
  assert.deepEqual(stopped, { i: 4, why: "too many trace samples on the board" });
  for (const v of views) v.destroy();
  const again = E.mount(long, { icon: () => null, send() {} });
  again.update({}, LAYOUT);
  again.draw(100, false);
  assert.equal(again.last.failed, undefined, "taken off the board, the samples are free again");
  again.destroy();
});

test("the bad-binds tooltip stays: the next draw does not write the file's tip over it", () => {
  const view = E.mount(pulse(), { icon: () => null, send() {} });
  view.update(vals(72), LAYOUT);
  view.binds({ bpm: "not_in_game" });
  view.draw(100, false);
  assert.match(view.el.title, /The game does not send this: bpm/);
  view.binds({ bpm: "ok" });
  view.draw(100.1, false);
  assert.doesNotMatch(view.el.title, /does not send/);
  view.destroy();
});

test("an unchanged frame writes nothing", () => {
  const view = E.mount(pulse(), { icon: () => null, send() {} });
  view.update(vals(72), LAYOUT);
  view.draw(100, true);
  const count = () => all(view.el).reduce((n, x) => n + x.writes, 0);
  const before = count();
  view.update(vals(72), LAYOUT);
  view.draw(100, true);
  assert.equal(count(), before);
  view.destroy();
});

// ------------------------------------------------------------ one press, one action

const BOX = { ...LAYOUT, W: 200, H: 100 };
function pressWidget(extra) {
  return E.compile({
    format: 1, id: "p", name: "p", tip: "p",
    binds: { lit: { value: "ship.lights", as: "on" } },
    layers: [{ type: "rect", x: 0, y: 0, w: "W", h: "H" }],
    press: extra,
  }).widget;
}
function mountPress(w, holds = () => false) {
  const sent = [];
  const view = E.mount(w, { icon: () => null, holds, send: (p, done) => { sent.push(p.press); done(true); } });
  return { view, sent };
}
const area = (id, x, more = {}) => ({ id, x, y: 0, w: 100, h: 100, send: { action: `a_${id}` }, ...more });

test("a press sends the area under the pointer at pointer down, and only if the release lands on it", () => {
  const { view, sent } = mountPress(pressWidget([area("left", 0), area("right", 100)]));
  view.update({}, BOX);
  view.draw(1, false);
  view.el.fire("pointerdown", 50, 50);
  view.el.fire("click", 150, 50);
  assert.deepEqual(sent, [], "released on another area: nothing sent");
  view.el.fire("pointerdown", 150, 50);
  view.el.fire("click", 150, 50);
  assert.deepEqual(sent, ["right"]);
  view.el.fire("click", 150, 50);
  assert.deepEqual(sent, ["right"], "a click with no pointer down of its own sends nothing");
  view.destroy();
});

test("areas swapped by a bind between pointer down and release send nothing", () => {
  const w = pressWidget([area("lights", 0, { w: 200, show: "known(lit) and not lit" }), area("eject", 0, { w: 200, show: "known(lit) and lit" })]);
  const { view, sent } = mountPress(w);
  const v = (on) => ({ values: { "ship.lights": { text: on ? "ON" : "OFF", tone: "ok", on } } });
  view.update(v(false), BOX);
  view.draw(1, false);
  view.el.fire("pointerdown", 50, 50);
  view.update(v(true), BOX);
  view.draw(1.1, false);
  view.el.fire("click", 50, 50);
  assert.deepEqual(sent, [], "the area under the finger changed: nothing sent");
  view.destroy();
});

test("a held area never sends on its click: the page's hold ring sends it, once", () => {
  const { view, sent } = mountPress(pressWidget([area("eject", 0, { w: 200 })]), (id) => id === "eject");
  view.update({}, BOX);
  view.draw(1, false);
  view.el.fire("pointerdown", 50, 50);
  view.fire("eject", true);
  view.el.fire("click", 50, 50);
  assert.deepEqual(sent, ["eject"]);
  view.destroy();
});

test("over a press area the tooltip is the app's words for what it sends", () => {
  const view = E.mount(pressWidget([area("left", 0), area("right", 100)]), { icon: () => null, send() {}, describe: (id) => `Sends a_${id}` });
  view.update({}, BOX);
  view.draw(1, false);
  view.el.fire("pointermove", 150, 50);
  assert.equal(view.el.title, "Sends a_right");
  view.draw(1.1, false);
  assert.equal(view.el.title, "Sends a_right", "a frame does not write the file's tip over it");
  view.el.fire("pointerleave", 0, 0);
  view.el.fire("pointermove", 500, 500);
  assert.equal(view.el.title, "p");
  view.destroy();
});

const tiny = (def) => {
  const c = E.compile({ format: 1, id: "t", name: "t", tip: "t", ...def });
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return c.widget;
};
const refusedAt = (def) => {
  const c = E.compile({ format: 1, id: "t", name: "t", tip: "t", ...def });
  return c.errors && c.errors[0].key;
};

test("draft: a group masked by the widget's own picture, placed by formulas; the page names the picture's address", () => {
  const w = tiny({ images: { skin: "body-skin.webp" }, layers: [{ type: "group", mask: { image: "skin", x: "pad", y: 10, w: "W / 2", h: "H - 20" }, layers: [{ type: "rect", x: 0, y: 0, w: "W", h: "H", fill: "'low'" }] }] });
  const asked = [];
  const view = E.mount(w, { icon: () => null, image: (name, file) => { asked.push([name, file]); return `/widgets/images/${file}`; }, send() {} });
  view.update({}, LAYOUT);
  view.draw(1, false);
  assert.deepEqual(asked, [["skin", "body-skin.webp"]]);
  const mask = all(view.el, "mask")[0];
  const image = mask.kids[0];
  assert.equal(image.attrs.href, "/widgets/images/body-skin.webp");
  for (const t of [mask, image]) assert.deepEqual([t.attrs.x, t.attrs.y, t.attrs.width, t.attrs.height], ["9", "10", "93", "118"]);
  const g = all(view.el, "g").find((n) => n.attrs.mask);
  assert.equal(g.attrs.mask, `url(#${mask.attrs.id})`);
  assert.equal(refusedAt({ images: { skin: "x.svg" }, layers: [] }), "images.skin");
  assert.equal(refusedAt({ images: { skin: "../x.png" }, layers: [] }), "images.skin");
  assert.equal(refusedAt({ layers: [{ type: "group", mask: { image: "skin", x: 0, y: 0, w: 1, h: 1 }, layers: [] }] }), "layers[0].mask.image");
  assert.equal(refusedAt({ images: { skin: "s.png" }, layers: [{ type: "group", mask: { image: "skin", x: 0, y: 0, w: 1 }, layers: [] }] }), "layers[0].mask.h");
  const off = E.frame(E.instance(tiny({ images: { skin: "s.png" }, layers: [{ type: "group", mask: { image: "skin", x: 0, y: 0, w: 0, h: 1 }, layers: [] }] })), { binds: {}, layout: LAYOUT, t: 1 });
  assert.equal(off.layers[0].on, false);
});

test("draft: hatch paints in the app's colours, one pattern per colour; the dashed pattern; the theme's low colour", () => {
  const w = tiny({ layers: [
    { type: "rect", x: 0, y: 0, w: 10, h: 4, fill: "'hatch:low'" },
    { type: "rect", x: 0, y: 5, w: 10, h: 4, fill: "'hatch:low'" },
    { type: "rect", x: 0, y: 10, w: 10, h: 4, fill: "'hatch:bad'", dashes: "'dashed'", stroke: "'faint'" },
    { type: "rect", x: 0, y: 15, w: 10, h: 4, fill: "'hatch:nothing'" },
  ] });
  const view = E.mount(w, { icon: () => null, send() {} });
  view.update({}, LAYOUT);
  view.draw(1, false);
  const pats = all(view.el, "pattern").map((p) => p.attrs.id.replace(/^wff\d+-/, ""));
  assert.deepEqual(pats.sort(), ["hatch-bad", "hatch-low"]);
  const rects = all(view.el, "rect").filter((r) => r.attrs.height === "4");
  assert.equal(rects[2].attrs["stroke-dasharray"], "3 3");
  assert.equal(rects[0].attrs["stroke-dasharray"], undefined);
  const f = E.frame(E.instance(w), { binds: {}, layout: LAYOUT, t: 1 });
  assert.equal(f.layers[3].paint.fill, undefined, "an unknown hatch colour paints nothing");
  assert.equal(refusedAt({ layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1, dash: 0.5, dashes: "'dashed'" }] }), "layers[0].dashes");
});

test("draft: dashes 'rule' draws the theme's rule line, solid or dashed by the theme's own token", () => {
  const w = tiny({ layers: [
    { type: "line", x1: 0, y1: 1, x2: 10, y2: 1, stroke: "'line'", dashes: "'rule'" },
    { type: "line", x1: 0, y1: 2, x2: 10, y2: 2, stroke: "'line'", dashes: "'dashed'" },
  ] });
  const view = E.mount(w, { icon: () => null, send() {} });
  view.update({}, LAYOUT);
  view.draw(1, false);
  const [rule, dashed] = all(view.el, "line");
  assert.equal(rule._s["stroke-dasharray"], "var(--wff-rule)");
  assert.equal(rule.attrs["stroke-dasharray"], undefined);
  assert.equal(dashed.attrs["stroke-dasharray"], "3 3");
  assert.ok(!dashed._s || !dashed._s["stroke-dasharray"]);
});

test("a resting widget is not drawn again when what it reads and its layout are unchanged", () => {
  const w = tiny({ binds: { h: { value: "actor.health", as: "fraction" } }, layers: [{ type: "rect", x: 0, y: 0, w: "known(h) ? h * 10 : 1", h: 4 }] });
  const view = E.mount(w, { icon: () => null, send() {} });
  const vals = (f) => ({ values: { "actor.health": { text: "", tone: "ok", fraction: f }, "ship.heading": { text: String(Math.random()), tone: "info" } } });
  view.update(vals(0.5), { ...LAYOUT });
  view.draw(1, false);
  assert.equal(view.dirty, false);
  view.update(vals(0.5), { ...LAYOUT });
  assert.equal(view.dirty, false, "a value it does not read changed: nothing to draw");
  view.update(vals(0.6), { ...LAYOUT });
  assert.equal(view.dirty, true, "a value it reads changed");
  view.draw(2, false);
  view.update(vals(0.6), { ...LAYOUT, W: LAYOUT.W + 10 });
  assert.equal(view.dirty, true, "the layout changed");
});

test("a key the size of the widget is the widget: the panel goes, as around the built-in tiles", (t) => {
  const box = { b: [0, 0, LAYOUT.W, LAYOUT.H] };
  const saved = globalThis.HP_KEY;
  globalThis.HP_KEY = {
    compile: (l, at, { formula }) => ({ at, f: { show: formula(l.show, `${at}.show`) } }),
    link() {}, overlap: () => false, build: () => ({}), apply() {},
    out: (L, io) => (io.run(L.f.show) === true ? { key: true, hidden: false, box: box.b } : { key: true, hidden: true }),
  };
  t.after(() => { globalThis.HP_KEY = saved; });
  const w = tiny({ binds: { on: { value: "ship.landed", as: "on" } }, layers: [{ type: "key", show: "known(on)" }, { type: "key", show: "known(on) and not on" }] });
  const view = E.mount(w, { icon: () => null, send() {} });
  const at = (on) => {
    view.update({ values: { "ship.landed": { text: "", tone: "ok", on } } }, { ...LAYOUT });
    view.draw(1, false);
    return view.el.className;
  };
  assert.equal(at(true), "w key-tile gauge lib wff", "one key, the whole box");
  assert.equal(at(false), "w panel gauge lib wff", "two keys: the panel stays");
  box.b = [9, 9, LAYOUT.W - 18, LAYOUT.H - 18];
  assert.equal(at(true), "w panel gauge lib wff", "a key inside the panel keeps it");
});

test("a title draws the panel title's rule under it; a label does not, and a hidden title hides it", () => {
  const w = tiny({ binds: { on: { value: "ship.landed", as: "on" } }, layers: [
    { type: "text", role: "'title'", show: "known(on)", x: "pad", y: "pad + fsLabel", size: "fsLabel", text: "'Doors'" },
    { type: "text", role: "'label'", x: "pad", y: 60, size: "fsLabel", text: "'H2'" },
  ] });
  const view = E.mount(w, { icon: () => null, send() {} });
  const rules = () => view.el.kids.filter((n) => n.className === "wff-title-rule");
  view.update({ values: { "ship.landed": { text: "", tone: "ok", on: true } } }, { ...LAYOUT });
  view.draw(1, false);
  assert.equal(rules().length, 1, "one rule, for the title only");
  const r = rules()[0];
  assert.ok(view.el.kids.indexOf(r) < view.el.kids.indexOf(view.keys), "under the keys");
  assert.deepEqual([r._s.left, r._s.top], [`${LAYOUT.pad}px`, `${LAYOUT.pad + 1.5 * LAYOUT.fs.label}px`]);
  assert.equal(r.hidden, false);
  view.update({ values: {} }, { ...LAYOUT });
  view.draw(2, false);
  assert.equal(r.hidden, true);
});

test("a title fits as the page fits a panel title: smaller to the floor, then without the title mark, then two lines, then cut", () => {
  const w = tiny({ layers: [{ type: "text", role: "'title'", x: "pad", y: "pad + fsLabel", size: "fsLabel", text: "titlePre + label", fit: { width: 70 } }] });
  const inst = E.instance(w);
  const title = (label, measureTitle) => {
    const o = E.frame(inst, { vals: {}, layout: { ...LAYOUT, fs: { ...LAYOUT.fs, label: 11 }, titlePre: "// ", label }, t: 0, measureTitle }).layers[0];
    return [o.text, Math.round(o.a.size * 100) / 100];
  };
  const px = (per) => (t, size) => t.length * per * (size / 11);
  assert.deepEqual(title("Fuel", px(7)), ["// Fuel", 11], "whole at its size");
  assert.deepEqual(title("Shields", px(7)), ["// Shields", 11], "70 px exactly");
  assert.deepEqual(title("Shields", px(7.3)), ["// Shields", 10.13], "smaller, above the floor, in whole pixels and 4% under, as the page shrinks");
  assert.deepEqual(title("Body temp", px(7)), ["Body temp", 11], "below the floor with the mark: the mark goes first");
  const two = E.frame(inst, { vals: {}, layout: { ...LAYOUT, fs: { ...LAYOUT.fs, label: 11 }, titlePre: "// ", label: "Body temperature" }, t: 0, measureTitle: px(7) }).layers[0];
  assert.deepEqual([two.text, two.text2, two.a.size], ["Body", "temperature", 10], "still too wide: two lines at the floor, as the page wraps a title");
  assert.deepEqual(title("Bodytemperature", px(7)), ["Bodytemper…", 10], "one word too wide even so: cut at the floor");
  // The page measures; where it cannot (0), the estimate stands in.
  assert.equal(title("Fuel", () => 0)[0], "// Fuel");
});

test("a drawn press area whose action is held carries the app's hold ring, over the drawing; others do not", () => {
  const w = tiny({ binds: { on: { value: "ship.landed", as: "on" } }, layers: [{ type: "rect", x: 0, y: 0, w: "W", h: "H", fill: "'bar'" }], press: [
    { id: "unlock", show: "known(on)", x: 10, y: 20, w: 60, h: 40, send: { action: "v_unlock_all_doors" } },
    { id: "lights", x: 80, y: 20, w: 60, h: 40, send: { action: "v_lights" } },
  ] });
  const view = E.mount(w, { icon: () => null, send() {}, holds: (id) => id === "unlock" });
  const rings = () => view.el.kids.filter((n) => n.className === "wff-hold");
  const draw = (on) => {
    view.update({ values: on === undefined ? {} : { "ship.landed": { text: "", tone: "ok", on } } }, { ...LAYOUT });
    view.draw(1, false);
  };
  draw(true);
  assert.equal(rings().length, 1, "only the held area");
  const box = rings()[0];
  // The area's top right corner, 6 px in, as on a built-in key: 10 + 60 - 6 - 14, 20 + 6.
  assert.deepEqual([box._s.left, box._s.top], ["50px", "26px"]);
  assert.equal(box.kids[0].className, "hold-ring");
  assert.equal(box.kids[0].title, "Hold to send");
  assert.ok(view.el.kids.indexOf(box) > view.el.kids.indexOf(view.keys), "over the drawing and the keys");
  draw(undefined);
  assert.equal(box.hidden, true, "the area is not shown: no ring");
  draw(true);
  assert.equal(box.hidden, false);
});

test("a title's baseline sits where the page's font puts it in the line; the rule stays a half size under the line", () => {
  const w = tiny({ layers: [{ type: "text", role: "'title'", x: "pad", y: "pad + fsLabel", size: "fsLabel", text: "'Doors'" }] });
  const inst = E.instance(w);
  const at = (titleBase) => E.frame(inst, { vals: {}, layout: { ...LAYOUT, fs: { ...LAYOUT.fs, label: 11 } }, t: 0, titleBase }).layers[0];
  const page = at((size) => size * 0.8);
  assert.equal(page.a.y, Math.round(LAYOUT.pad + 8.8));
  assert.equal(page.ruleY, LAYOUT.pad + 16.5);
  assert.equal(at(undefined).a.y, LAYOUT.pad + 11, "without the page, where the file put it");
  assert.equal(at(() => 0).a.y, LAYOUT.pad + 11);
});

test("a text or a row with line sits on the baseline the page's font gives that line; a row's words share it", () => {
  const w = tiny({ layers: [
    { type: "text", role: "'label'", anchor: "'end'", x: "W - pad", y: "pad - 2 + fsLabel", size: "fsLabel", line: 1.15, text: "'OUTPUT'" },
    { type: "row", x: "pad", y: 60, width: 100, line: 1, items: [{ type: "text", role: "'value'", size: 20, text: "'21'" }, { type: "text", role: "'label'", size: 11, align: "end", text: "'C'" }] },
  ] });
  const inst = E.instance(w);
  const calls = [];
  const titleBase = (size, line, role) => { calls.push([size, line, role]); return size * line * 0.8; };
  const f = E.frame(inst, { vals: {}, layout: { ...LAYOUT, fs: { ...LAYOUT.fs, label: 11 } }, t: 0, titleBase });
  assert.equal(f.layers[0].a.y, Math.round(LAYOUT.pad - 2 + 11 * 1.15 * 0.8));
  assert.deepEqual(f.layers[1].kids.map((k) => k.a.y), [Math.round(40 + 16), Math.round(40 + 16)], "the largest word sets the row's line");
  assert.deepEqual(calls, [[11, 1.15, "r-label"], [20, 1, "r-value"]]);
  assert.equal(refusedAt({ layers: [{ type: "text", text: "'x'", line: 5 }] }), "layers[0].line");
});

test("a look's PNG and WebP state pictures draw as images over the look, the shown state's only", () => {
  const slot = { of: "v_invoke_ping", type: "action", label: "Ping", short: "PING", word: "PING", press: "my-ping|lamp", sided: false, pressImages: ["lamp-dark", "lamp-lit"] };
  const look = { fits: ["action"], size: [2, 2], images: { "lamp-dark": { raster: "dark.webp" }, "lamp-lit": { raster: "lit.png" } }, layers: [], press: [{ id: "push", x: 0, y: 0, w: "W", h: "H", send: { slot: "action" } }] };
  const r = E.compileLook(look, slot, {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const asked = [];
  const view = E.mount(r.widget, { icon: () => null, image: (name, file) => { asked.push([name, file]); return `blob:${file}`; }, send() {} });
  const shown = (image) => {
    view.update({ values: {}, modes: {}, presses: { "my-ping|lamp": { state: image === "lamp-lit" ? "lit" : "dark", image } } }, LAYOUT);
    view.draw(1, false);
    return all(view.el, "image").filter((n) => n.attrs.display !== "none").map((n) => [n.attrs.href, n.attrs.width, n.attrs.height]);
  };
  assert.deepEqual(shown("lamp-lit"), [["blob:lit.png", "186", "138"]]);
  assert.deepEqual(shown("lamp-dark"), [["blob:dark.webp", "186", "138"]]);
  assert.deepEqual(asked.sort(), [["lamp-dark", "dark.webp"], ["lamp-lit", "lit.png"]]);
  const bad = E.compileLook({ ...look, images: { "lamp-lit": { raster: "../lit.png" } } }, { ...slot, pressImages: ["lamp-lit"] }, {});
  assert.equal(bad.errors[0].key, "images.lamp-lit");
  view.destroy();
});
