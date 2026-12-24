// Widgets from files, the page side: one widget's failure stays on its own tile, the app's marks
// (NO DATA, keys, the hold ring) follow what is shown, and the page's measuring and a widget's
// memory are bounded. On a stand-in for the DOM that throws where a browser would.
const test = require("node:test");
const assert = require("node:assert/strict");

// A float SVG length refuses a value past float range, as the browser's interface rules do.
const FLOAT_MAX = 3.4028234663852886e38;
class Length {
  constructor() { this.v = 0; }
  get value() { return this.v; }
  set value(v) {
    if (!(Math.abs(v) <= FLOAT_MAX)) throw new TypeError("The provided float value is non-finite.");
    this.v = v;
  }
}
const LENGTHS = ["x", "y", "cx", "cy", "r", "width", "height", "x1", "y1", "x2", "y2"];
const measured = [];
class Node {
  constructor(tag, svg) {
    this.tag = tag;
    this.attrs = {};
    this.kids = [];
    this.parentNode = null;
    this.dataset = {};
    this.hidden = false;
    this.title = "";
    this.text = "";
    this.className = "";
    this.style = { setProperty() {} };
    this.ownerDocument = global.document;
    if (svg) for (const k of LENGTHS) this[k] = { baseVal: new Length() };
    const self = this;
    this.classList = { toggle() {}, add(...c) { self.className = `${self.className} ${c.join(" ")}`.trim(); } };
  }
  get textContent() { return this.text; }
  set textContent(v) {
    if (v === "THROWS WHEN SET") throw new Error("the page refused this text");
    this.text = v;
  }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  removeAttribute(k) { delete this.attrs[k]; }
  appendChild(c) { c.parentNode = this; this.kids.push(c); return c; }
  insertBefore(c, ref) { c.parentNode = this; const i = this.kids.indexOf(ref); this.kids.splice(i < 0 ? this.kids.length : i, 0, c); return c; }
  append(...cs) { for (const c of cs) this.appendChild(c); }
  replaceChildren(...cs) { this.kids = []; this.append(...cs); }
  remove() { if (this.parentNode) this.parentNode.kids = this.parentNode.kids.filter((k) => k !== this); this.parentNode = null; }
  get firstChild() { return this.kids[0]; }
  get isConnected() { return true; }
  addEventListener(type, fn) { (this.on || (this.on = {}))[type] = fn; }
  getComputedTextLength() {
    measured.push(this.text);
    if (this.text === "THROWS WHEN MEASURED") throw new Error("the page could not measure this");
    return this.text.length * 6;
  }
}
const frames = [];
global.requestAnimationFrame = (fn) => { frames.push(fn); return frames.length; };
global.document = { createElementNS: (ns, tag) => new Node(tag, true), createElement: (tag) => new Node(tag, false), hidden: false, addEventListener() {}, head: new Node("head") };
const E = require("../../pages/widget-engine.js");

const LAYOUT = { W: 200, H: 120, cell: 72, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 }, mono: false, label: "" };
const tiny = (def) => {
  const c = E.compile({ format: 1, id: "t", name: "t", tip: "t", ...def });
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return c.widget;
};
const all = (n) => [n, ...n.kids.flatMap(all)];
const vals = (x) => ({ values: { "ship.hull": { text: String(x), tone: "ok" } } });
let clock = 1000;
/** One tick of the engine's own loop, as the browser would run it. */
function tick() {
  clock += 100;
  const queued = frames.splice(0);
  for (const fn of queued) fn(clock);
}
const shows = (view) => all(view.el).filter((n) => n.tag === "text" && n.attrs.visibility !== "hidden").map((n) => n.text).filter(Boolean);

test("one widget that throws while drawing stops on its own tile, saying why; the others keep drawing (hostile)", () => {
  const good = (name) => tiny({ id: name, binds: { v: { value: "ship.hull" } }, layers: [{ type: "text", x: 10, y: 20, text: `'${name} ' + fmt(v, 0)` }] });
  const host = () => ({ icon: () => null, send() {} });
  const a = E.mount(good("a"), host());
  // In working out the frame: the page's measure of a title throws.
  const b = E.mount(tiny({ id: "b", layers: [{ type: "text", role: "'title'", x: "pad", y: "pad + fsLabel", size: "fsLabel", text: "'THROWS WHEN MEASURED'", fit: { width: 120 } }] }), host());
  // In drawing it: the page refuses an attribute.
  const c = E.mount(tiny({ id: "c", binds: { v: { value: "ship.hull" } }, layers: [{ type: "text", x: 10, y: 20, text: "v > 50 ? 'THROWS WHEN SET' : 'fine'" }] }), host());
  const d = E.mount(good("d"), host());
  for (const v of [a, b, c, d]) v.update(vals(80), LAYOUT);
  tick();
  assert.deepEqual([shows(a), shows(d)], [["a 80"], ["d 80"]], "the widgets after the failures drew");
  for (const [v, why] of [[b, /could not measure/], [c, /refused this text/]]) {
    assert.equal(v.last.failed, "draw error");
    const msg = v.el.kids.find((n) => n.className === "wff-msg");
    assert.equal(msg.hidden, false);
    assert.equal(msg.textContent, "STOPPED: DRAW ERROR");
    assert.match(v.el.title, why, "the tooltip says why");
    assert.equal(v.el.kids.find((n) => n.tag === "svg").style.display, "none");
  }
  // Later frames: the others still follow their data; the failed tiles stay stopped.
  for (const v of [a, b, c, d]) v.update(vals(42), LAYOUT);
  tick();
  assert.deepEqual([shows(a), shows(d)], [["a 42"], ["d 42"]]);
  assert.equal(c.last.failed, "draw error", "stopped until the file changes");
  for (const v of [a, b, c, d]) v.destroy();
});

test("a trace head or a mask box past float range is limited, never thrown", () => {
  const w = tiny({ binds: { v: { value: "ship.hull" } }, images: { m: "m.png" }, layers: [
    { type: "trace", x0: 0, x1: 100, seconds: 2, y: 50, amp: 1e6, sample: "v * 1000000000 * 1000000000 * 1000000000 * 1000000000 * 1000000000", head: 3 },
    { type: "group", mask: { image: "m", x: 0, y: 0, w: "v * 1000000000 * 1000000000 * 1000000000 * 1000000000 * 1000000000", h: 10 }, layers: [{ type: "rect", x: 0, y: 0, w: 10, h: 10 }] },
    { type: "trace", x0: 0, x1: 1e6, seconds: "1 / 1000000000 / 1000000000 / 1000000000 / 1000000000", y: 50, amp: 1, sample: "v" },
  ] });
  const view = E.mount(w, { icon: () => null, send() {} });
  for (let t = 10; t < 11; t += 0.1) { view.update(vals(80), LAYOUT); view.draw(t, false); }
  assert.equal(view.last.failed, undefined, view.failWhy);
  assert.equal(view.last.layers[0].head, undefined, "no head where it cannot be drawn");
  assert.equal(view.last.layers[1].on, false, "the masked group is not drawn");
  assert.equal(view.last.layers[2].on, false, "a trace shorter than one sample is not drawn");
  view.destroy();
});

const ndStrip = (view) => view.el.kids.find((n) => n.className === "nd-strip lbl");
test("the widget's NO DATA strip goes only while a shown key carries its own; a hidden key never removes it", () => {
  const w = (key) => tiny({ binds: { v: { value: "ship.hull" } }, layers: [
    { type: "rect", x: 0, y: 0, w: "v", h: 10 },
    { type: "text", x: 10, y: 30, text: "known(v) ? 'fine' : 'ALL GOOD'" },
    { type: "key", x: 0, y: 60, w: 80, h: 50, ...key },
  ] });
  const strip = (key) => {
    const view = E.mount(w(key), { icon: () => null, send() {} });
    view.update({ values: {} }, LAYOUT);
    view.draw(1, false);
    assert.equal(view.last.state, "nd");
    const hidden = ndStrip(view).hidden;
    view.destroy();
    return hidden;
  };
  assert.equal(strip({ meaning: "v > 0 ? 'on' : 'off'", show: false }), false, "a key never shown: the strip stays");
  assert.equal(strip({ meaning: "v > 0 ? 'on' : 'off'", show: "known(v)" }), false, "a key hidden for want of data: the strip stays");
  assert.equal(strip({ meaning: "'on'" }), false, "a shown key with no strip of its own: the strip stays");
  assert.equal(strip({ meaning: "v > 0 ? 'on' : 'off'" }), true, "a shown key says NO DATA itself");
});

test("a key in a group that hides, or past a repeat that shrinks, is hidden too and leaves the overlap check", () => {
  const w = tiny({ binds: { on: { value: "ship.hull" } }, layers: [
    { type: "group", show: "on > 50", layers: [{ type: "key", x: 0, y: 0, w: 80, h: 50, meaning: "'on'" }] },
    { type: "key", x: 0, y: 0, w: 80, h: 50, meaning: "on > 0 ? 'off' : 'on'", show: "on < 90" },
    { type: "group", repeat: { as: "i", from: 0, to: "on > 20 ? 1 : 0", step: 1 }, x: "100 + i * 50", y: 60, layers: [
      { type: "key", x: 0, y: 0, w: 45, h: 40, meaning: "'arm'" },
      { type: "text", role: "'title'", x: 0, y: 12, size: 12, text: "'T'" },
    ] },
  ] });
  const view = E.mount(w, { icon: () => null, send() {} });
  const wraps = () => view.keys.kids.map((k) => k.hidden);
  const rules = () => view.el.kids.filter((n) => n.className === "wff-title-rule").map((n) => n.hidden);
  const at = (x) => { view.update(vals(x), LAYOUT); view.draw(clock += 1, false); };
  at(95);
  assert.equal(view.last.failed, undefined);
  assert.deepEqual(wraps(), [false, true, false, false], "the group's key shows; the second key is hidden by its own show");
  assert.deepEqual(rules(), [false, false]);
  at(30);
  assert.deepEqual(wraps(), [true, false, false, false], "the hidden group's key is hidden, and out of the overlap check");
  at(10);
  assert.deepEqual(wraps(), [true, false, false, true], "the repeat shrank: its second key and title rule go");
  assert.deepEqual(rules(), [false, true]);
  // Both keys at 0, 0 shown together do overlap: the check still runs on what is shown.
  at(80);
  assert.equal(view.last.failed, "keys overlap");
  view.destroy();
});

test("the hold ring stays whole inside the tile, at its area's top right as on a built-in key, and clear of REFUSED", () => {
  const w = tiny({ layers: [], press: [
    { id: "full", x: 0, y: 0, w: "W", h: "H", send: { action: "v_unlock_all_doors" } },
    { id: "far", x: -5000, y: -90000, w: 40, h: 40, send: { action: "v_self_destruct" } },
    { id: "right", x: 150, y: 90, w: 9000, h: 9000, send: { action: "v_eject" } },
  ] });
  const view = E.mount(w, { icon: () => null, send() {}, holds: () => true });
  view.update({ values: {} }, LAYOUT);
  view.draw(1, false);
  const rings = view.el.kids.filter((n) => n.className === "wff-hold").map((b) => [b._s.left, b._s.top]);
  assert.deepEqual(rings, [["180px", "6px"], ["2px", "2px"], ["184px", "96px"]]);
  for (const [l, t] of rings) {
    assert.ok(parseFloat(l) >= 0 && parseFloat(l) + 14 <= LAYOUT.W, `left ${l}`);
    assert.ok(parseFloat(t) >= 0 && parseFloat(t) + 14 <= LAYOUT.H, `top ${t}`);
  }
  // A refused press: the plate, as laid out (here wide, reaching the corner), pushes the ring below it.
  const plate = view.el.kids.find((n) => n.className === "wff-refused lbl");
  plate.getBoundingClientRect = () => ({ left: 100, top: 5, width: 95, height: 15 });
  view.el.getBoundingClientRect = () => ({ left: 0, top: 0, width: LAYOUT.W, height: LAYOUT.H });
  view.inst.step = { id: "full", at: 0, steps: { refused: 5000 }, refused: true };
  view.draw(1, false);
  assert.equal(plate.hidden, false);
  assert.deepEqual([view.rings.get("full")._s.left, view.rings.get("full")._s.top], ["180px", "23px"]);
  view.destroy();
});

test("NO DATA counts the game's data only: a scale or app.link that is always there does not keep it away", () => {
  const w = tiny({ binds: { v: { value: "ship.hull" }, sc: { value: "ship.hull", as: "scale" }, link: { value: "app.link", as: "on" } }, layers: [
    { type: "text", x: 10, y: 20, text: "known(v) ? fmt(v, 0) : 'GOOD'" },
    { type: "text", x: 10, y: 40, text: "fmt(at(sc, 0, 'to'), 0)" },
    { type: "text", x: 10, y: 60, text: "link ? 'LIVE' : 'IDLE'" },
  ] });
  const inst = E.instance(w);
  const at = (values) => E.frame(inst, { vals: { values }, layout: LAYOUT, t: 1 });
  const app = { "app.link": { text: "LIVE", tone: "ok", on: true } };
  assert.equal(at(app).state, "nd", "the game value missing: NO DATA, whatever the app's own data says");
  assert.equal(at({ ...app, "ship.hull": { text: "80 %", tone: "ok" } }).state, "");
  const onlyApp = E.instance(tiny({ binds: { link: { value: "app.link", as: "on" } }, layers: [{ type: "text", x: 10, y: 20, text: "link ? 'LIVE' : 'IDLE'" }] }));
  assert.equal(E.frame(onlyApp, { vals: { values: {} }, layout: LAYOUT, t: 1 }).state, "", "app data alone is never NO DATA");
});

test("a fitted title's floor counts the tilt it is drawn under", () => {
  const w = tiny({ layers: [{ type: "group", tilt: 30, axis: "x", layers: [
    { type: "text", role: "'title'", x: "pad", y: "pad + fsLabel", size: "fsLabel", text: "'A LONG TITLE TO SHRINK'", fit: { width: 60 } },
  ] }] });
  const o = E.frame(E.instance(w), { vals: {}, layout: LAYOUT, t: 0 }).layers[0].kids[0];
  assert.ok(o.a.size >= 10 / Math.cos(Math.PI / 6) - 1e-9, `size ${o.a.size}`);
});

test("measuring: the page's cache keeps at most 512 texts, and every measure spends from the step budget", () => {
  const view = E.mount(tiny({ layers: [] }), { icon: () => null, send() {} });
  view.update({}, LAYOUT);
  view.draw(1, false);
  measured.length = 0;
  view.measureTitle("first", 12);
  view.measureTitle("first", 12);
  assert.equal(measured.length, 1, "cached");
  for (let i = 0; i < 600; i++) view.measureTitle(`t${i}`, 12);
  measured.length = 0;
  view.measureTitle("first", 12);
  assert.equal(measured.length, 1, "the oldest went past the cap: measured again");
  view.destroy();
  // A file built to measure without end: rows of new words in a repeat, each frame new.
  const hog = E.mount(tiny({ layers: [{ type: "row", repeat: { as: "i", from: 0, to: 199, step: 1 }, x: 0, y: 20, width: 9000, gap: 0, items: [0, 1, 2, 3, 4, 5, 6, 7].map((k) => ({ type: "text", text: `fmt(phase(0.01) * 1000, 6) + '${k}' + fmt(i, 0)` })) }] }), { icon: () => null, send() {} });
  hog.update({}, LAYOUT);
  measured.length = 0;
  hog.draw(5, false);
  assert.ok(measured.length <= E.CAPS.steps / 10, `${measured.length} measures in one frame`);
  assert.equal(hog.last.failed, "too slow");
  hog.destroy();
});

test("peak memory is bounded by count as well as time: per call and for the widget", () => {
  // A falling input at 200 a second keeps every sample of a plain window maximum.
  const one = E.instance(tiny({ layers: [{ type: "text", x: 0, y: 10, text: "fmt(peak(0 - phase(0.001) * 1000, 30), 3)" }] }));
  let out;
  for (let t = 0; t < 60; t += 1 / 200) out = E.frame(one, { vals: {}, layout: LAYOUT, t });
  const kept = [...one.mem.values()].reduce((n, m) => n + (m.q ? m.q.length : 0), 0);
  assert.ok(kept <= 257, `${kept} samples kept by one call`);
  // The peak is still the window's: the input 30 s ago, to within the kept spacing.
  const want = -((60 - 30) % 1000);
  assert.ok(Math.abs(Number(out.layers[0].text) - want) <= 30 / 256 + 0.01, `${out.layers[0].text} vs ${want}`);
  // Many calls together: the widget stops with a reason before memory grows past its cap.
  const many = E.instance(tiny({ layers: [{ type: "text", repeat: { as: "i", from: 0, to: 99, step: 1 }, x: 0, y: 10, text: "fmt(peak(i - phase(0.001) * 1000, 30), 3)" }] }));
  for (let t = 0; t < 40 && !out.failed; t += 1 / 30) out = E.frame(many, { vals: {}, layout: LAYOUT, t });
  assert.equal(out.failed, `over ${E.CAPS.peakSamples} peak samples`);
  assert.ok(many.peaks <= E.CAPS.peakSamples + 1);
});
