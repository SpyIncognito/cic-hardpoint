// Icons per state: an icon layer names one icon, or one per state, of the app's or the widget's own.
const test = require("node:test");
const assert = require("node:assert/strict");

let built = 0;
class Node {
  constructor(tag) { this.tag = tag; this.attrs = {}; this.kids = []; this.dataset = {}; this.style = { setProperty() {} }; built++; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  removeAttribute(k) { delete this.attrs[k]; }
  appendChild(c) { this.kids.push(c); return c; }
  append(...cs) { cs.forEach((c) => this.appendChild(c)); }
  get firstChild() { return this.kids[0]; }
  get isConnected() { return true; }
  addEventListener() {}
  getBoundingClientRect() { return { left: 0, top: 0, width: 200, height: 100 }; }
}
global.document = { createElementNS: (ns, tag) => new Node(tag), createElement: (tag) => new Node(tag), hidden: false, addEventListener() {}, head: new Node("head") };
const E = require("../../pages/widget-engine.js");

const geo = (r) => ({ viewBox: [0, 0, 24, 24], shapes: [{ t: "circle", cx: 12, cy: 12, r }] });
const ICONS = { cap: { idle: geo(4), on: geo(6), pressed: geo(8) }, lit: { off: geo(3), on: geo(9) } };
const file = (layer, more = {}) => ({ format: 1, id: "x", name: "x", tip: "x", icons: ICONS, binds: { s: { value: "a.b", as: "text" } }, layers: [{ type: "icon", x: 0, y: 0, size: 24, state: "s", ...layer }], ...more });
const LAYOUT = { W: 200, H: 100, cell: 72, pad: 9 };
const frame = (def, s) => {
  const c = E.compile(def);
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return E.frame(E.instance(c.widget), { binds: { s }, layout: LAYOUT, t: 1 }).layers[0];
};
const refused = (def, key, why) => {
  const c = E.compile(def);
  assert.ok(c.errors, "accepted");
  assert.equal(c.errors[0].key, key);
  if (why) assert.match(c.errors[0].reason, why);
};

test("one app icon, or one per state, picked by the state", () => {
  assert.equal(frame(file({ name: "lights" }), "on").icon, "lights");
  const def = file({ name: { off: "gear-up", on: "gear-down", changing: "gear-moving" } });
  assert.equal(frame(def, "on").icon, "gear-down");
  assert.equal(frame(def, "changing").icon, "gear-moving");
  assert.equal(E.compile(file({ name: "lights" })).widget.layers[0].icon, "lights");
});

test("a state with no entry falls back to idle, then off", () => {
  const both = file({ name: { idle: "lights", off: "power", on: "gear-down" } });
  assert.equal(frame(both, "pressed").icon, "lights");
  assert.equal(frame(both, undefined).icon, "lights");
  const offOnly = file({ name: { off: "power", on: "gear-down" } });
  assert.equal(frame(offOnly, "refused").icon, "power");
  assert.equal(frame(offOnly, "nonsense").icon, "power");
});

test("the widget's own icons per state: the chosen icon then draws its own state", () => {
  const def = file({ file: { idle: "cap", on: "lit" } });
  assert.deepEqual([frame(def, "on").icon, frame(def, "on").iconState], ["lit", "on"]);
  // lit has no idle: its own fallback is off.
  assert.deepEqual([frame(file({ file: { idle: "lit" } }), "pressed").icon, frame(file({ file: { idle: "lit" } }), "pressed").iconState], ["lit", "off"]);
  assert.deepEqual([frame(def, "pressed").icon, frame(def, "pressed").iconState], ["cap", "pressed"]);
  assert.equal(frame(file({ file: "cap" }), "on").iconState, "on");
});

test("bad icon maps are refused with the key", () => {
  refused(file({ name: { glowing: "lights", idle: "lights" } }), "layers[0].name.glowing", /not a key/);
  refused(file({ name: { on: "lights" } }), "layers[0].name", /needs idle or off/);
  refused(file({ name: { idle: "../x" } }), "layers[0].name.idle", /app's icon names/);
  refused(file({ name: { idle: 3 } }), "layers[0].name.idle", /app's icon names/);
  refused(file({ name: ["lights"] }), "layers[0].name", /app's icon names/);
  refused(file({ file: { idle: "cap", on: "nope" } }), "layers[0].file.on", /no icon 'nope'/);
  refused(file({ file: "nope" }), "layers[0].file", /no icon 'nope'/);
  refused(file({ file: { idle: "cap", __proto__: null, constructor: "cap" } }), "layers[0].file.constructor", /never allowed/);
  refused(file({ name: "lights", file: "cap" }), "layers[0]", /either name/);
});

test("every icon a layer can show is built once; frames only show and hide them", () => {
  const appIcon = () => new Node("svg");
  for (const layer of [{ name: { idle: "lights", on: "gear-down", off: "power" } }, { file: { idle: "cap", on: "lit" } }]) {
    const view = E.mount(E.compile(file(layer)).widget, { icon: appIcon, send() {} });
    let s = "on";
    view.update({ values: { "a.b": { text: s, tone: "ok" } } }, LAYOUT);
    view.draw(1, false);
    const after = built;
    const g = view.el.kids[0].kids.find((k) => k.tag === "g" && k.kids.length > 1);
    const shown = () => g.kids.filter((k) => k.attrs.display !== "none").length;
    assert.equal(shown(), 1);
    for (let i = 0; i < 30; i++) {
      s = ["on", "off", "pressed", "idle"][i % 4];
      view.update({ values: { "a.b": { text: s, tone: "ok" } } }, LAYOUT);
      view.draw(1 + i / 30, false);
      assert.equal(shown(), 1, `one icon shown at ${s}`);
    }
    assert.equal(built, after, "no element built after the first frame");
    view.destroy();
  }
});
