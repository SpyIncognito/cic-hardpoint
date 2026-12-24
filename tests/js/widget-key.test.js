// The key layer: a file gives data only, the app draws the key. Hostile files are refused at load;
// what reaches the page goes in as text, and the app's marks (NO DATA, the hold ring) are the app's.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const K = require("../../pages/widget-key.js");

class El {
  constructor(tag) {
    this.tagName = tag;
    this.kids = [];
    this.attrs = {};
    this.dataset = {};
    this.style = { setProperty: (k, v) => { this.style[k] = v; } };
    this.hidden = false;
    this.textContent = "";
    this.title = "";
    this._cls = new Set();
    this.ownerDocument = DOC;
    const self = this;
    this.classList = {
      add: (...c) => c.forEach((x) => self._cls.add(x)),
      remove: (...c) => c.forEach((x) => self._cls.delete(x)),
      toggle: (c, on) => (on ? self._cls.add(c) : self._cls.delete(c)),
      contains: (c) => self._cls.has(c),
    };
  }
  set className(v) { this._cls = new Set(String(v).split(/\s+/).filter(Boolean)); }
  get className() { return [...this._cls].join(" "); }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  appendChild(c) { this.kids.push(c); return c; }
  append(...cs) { cs.forEach((c) => this.appendChild(c)); }
  replaceChildren(...cs) { this.kids = cs; }
}
const DOC = { createElement: (t) => new El(t) };
const all = (n) => [n, ...n.kids.flatMap(all)];

const fail = (at, why) => { const e = new Error(why); e.at = at; throw e; };
// Formulas stand in as their own value: what a file writes is what run() gives back.
const ctxOf = (more = {}) => ({ formula: (src) => ({ v: src }), icons: { cap: {} }, parents: [], fail, ...more });
const io = (more = {}) => ({ run: (t) => t.v, nd: false, part: false, W: 300, H: 200, ...more });
const base = (more = {}) => ({ type: "key", x: 0, y: 0, w: 120, h: 72, meaning: "on", label: "LIGHTS", words: ["ON"], ...more });
const refused = (l, at, why, ctx) => {
  assert.throws(() => K.compile(l, "layers[0]", ctxOf(ctx)), (e) => {
    assert.equal(e.at, at, `refused at ${e.at}: ${e.message}`);
    if (why) assert.match(e.message, why);
    return true;
  });
};
const drawn = (l, ioMore, ctx) => {
  const host = new El("div");
  const node = K.build(host, DOC);
  const o = K.out(K.compile(l, "layers[0]", ctxOf()), io(ioMore));
  K.apply(node, o, { appIcon: () => new El("svg"), fileIcon: () => new El("svg"), ...ctx });
  return { node, o, key: node.key, wrap: node.wrap };
};

test("a file never gets a class, an attribute, a colour, a size, a skin or a style through the key", () => {
  for (const k of ["cls", "class", "attrs", "className", "style", "html", "onclick", "fill", "stroke", "opacity", "filter", "role", "tone", "size", "fontSize", "colour", "color", "skin", "theme", "repeat", "let", "strokeWidth", "dashes", "__proto__"]) {
    const l = base();
    Object.defineProperty(l, k, { value: "x", enumerable: true });
    refused(l, `layers[0].${k}`, /not a key of a key layer/);
  }
});

test("a press inside the key is refused: presses stay press areas, one action each", () => {
  refused(base({ send: { action: "v_eject" } }), "layers[0].send");
  refused(base({ action: "v_eject" }), "layers[0].action");
  refused(base({ press: { action: "v_eject" } }), "layers[0].press", /id of one of the widget's press areas/);
  const L = K.compile(base({ press: "eject" }), "layers[0]", ctxOf());
  assert.throws(() => K.link([L], ["lights"], fail), (e) => e.at === "layers[0].press" && /no press area 'eject'/.test(e.message));
  K.link([L], ["eject"], fail);
});

test("a key may not sit in a tilted, scaled, clipped, masked, faded or filtered group", () => {
  for (const k of K.GROUP_REFUSED) refused(base(), "layers[0]", new RegExp(`group with ${k}`), { parents: [{ type: "group", x: 4 }, { type: "group", [k]: "1" }] });
  // Moving a group is fine: the key moves with it.
  K.compile(base(), "layers[0]", ctxOf({ parents: [{ type: "group", x: 10, y: 20, show: "true" }] }));
});

test("the box and the meaning are required; words up to three; icons by name only", () => {
  for (const k of ["x", "y", "w", "h", "meaning"]) {
    const l = base();
    delete l[k];
    refused(l, `layers[0].${k}`, /required/);
  }
  refused(base({ words: ["A", "B", "C", "D"] }), "layers[0].words", /up to 3/);
  refused(base({ words: "ON" }), "layers[0].words");
  refused(base({ icon: "../../etc/passwd" }), "layers[0].icon", /app's icon names/);
  refused(base({ icon: "<svg onload=x>" }), "layers[0].icon");
  refused(base({ file: "nope" }), "layers[0].file", /widget's own icons/);
  refused(base({ icon: "lights", file: "cap" }), "layers[0]", /not both/);
  refused(base({ icon: { pink: "lights" } }), "layers[0].icon.pink", /not a meaning/);
  refused(base({ icon: {} }), "layers[0].icon", /names no icon/);
  refused(base({ file: { on: "cap", off: "other" } }), "layers[0].file.off", /widget's own icons/);
});

test("no new meanings: anything outside the fixed list is no data, never a colour", () => {
  for (const said of ["pink", "nd", "", "ON", 1, true, undefined, "<b>on</b>", "on;color:red"]) {
    assert.equal(K.out(K.compile(base({ meaning: said }), "l", ctxOf()), io()).m, "nd", String(said));
  }
  for (const m of K.MEANINGS) assert.equal(K.out(K.compile(base({ meaning: m }), "l", ctxOf()), io()).m, m);
});

test("the app's NO DATA wins whatever the file says; some binds missing is the small mark", () => {
  const { key, o } = drawn(base({ meaning: "on" }), { nd: true });
  assert.equal(o.m, "nd");
  assert.equal(key.dataset.m, "nd");
  assert.equal(all(key).find((e) => e.classList.contains("kstrip")).textContent, "NO DATA");
  const part = drawn(base({ meaning: "on" }), { part: true });
  assert.equal(part.o.m, "on");
  assert.ok(part.key.classList.contains("part"));
  // No data already says it all: no second mark.
  assert.equal(drawn(base(), { nd: true, part: true }).key.classList.contains("part"), false);
});

test("words and labels go in as text, cut to 40 characters, never as markup", () => {
  const evil = '<img src=x onerror="alert(1)">';
  const { key } = drawn(base({ label: evil, words: [evil, "x".repeat(500), 12] }));
  const texts = all(key).filter((e) => e.classList.contains("fit"));
  assert.deepEqual(texts.map((e) => e.textContent), [evil.slice(0, 40), evil.slice(0, 40), "x".repeat(40), "12"]);
  assert.ok(all(key).every((e) => ["div", "span", "svg"].includes(e.tagName)));
  // The file's text never reaches an attribute or a title.
  assert.ok(all(key).every((e) => !Object.values(e.attrs).some((v) => v.includes("onerror")) && !e.title.includes("onerror")));
});

test("the hold ring, the confirm look and hover come from the press area's action, not the file", () => {
  const held = drawn(base({ press: "eject" }), {}, { holds: (id) => id === "eject", hot: "eject" });
  assert.ok(held.key.classList.contains("confirm") && held.key.classList.contains("held") && held.key.classList.contains("hot"));
  assert.ok(held.wrap.kids.some((e) => e.classList.contains("hold-ring")));
  // Over another area, or with no area, the key does not light as if it would press.
  const elsewhere = drawn(base({ press: "eject" }), {}, { holds: () => false, hot: "lights" });
  assert.equal(elsewhere.key.classList.contains("hot"), false);
  assert.equal(elsewhere.wrap.kids.some((e) => e.classList.contains("hold-ring")), false);
  const lamp = drawn(base(), {}, { hot: undefined });
  assert.equal(lamp.key.classList.contains("press"), false);
  // Read only: Hardpoint cannot send it, so nothing offers a press.
  const ro = drawn(base({ press: "eject" }), {}, { holds: () => true, hot: "eject", readOnly: true });
  assert.equal(ro.key.classList.contains("press") || ro.key.classList.contains("hot") || ro.key.classList.contains("confirm"), false);
  const pressed = drawn(base({ press: "eject" }), {}, { step: { id: "eject", name: "pressed" } });
  assert.equal(pressed.key.dataset.step, "pressed");
  assert.equal(drawn(base({ press: "eject" }), {}, { step: { id: "eject" }, stepName: "refused" }).key.dataset.step, "refused");
  assert.equal(drawn(base({ press: "eject" }), {}, { down: "eject" }).key.dataset.step, "pressed");
  assert.equal(drawn(base({ press: "eject" }), {}, { down: "lights" }).key.dataset.step, undefined);
});

test("a key is kept inside its widget and never smaller than the app's marks need", () => {
  const tiny = K.out(K.compile(base({ x: -50, y: 190, w: 1, h: 0.1 }), "l", ctxOf()), io());
  assert.deepEqual(tiny.box, [0, 200 - K.MIN_BOX.h, K.MIN_BOX.w, K.MIN_BOX.h]);
  const huge = K.out(K.compile(base({ x: 10, y: 10, w: 1e9, h: 1e9 }), "l", ctxOf()), io());
  assert.deepEqual(huge.box, [0, 0, 300, 200]);
  assert.equal(K.out(K.compile(base({ w: "NaN" }), "l", ctxOf()), io()).hidden, true);
  assert.equal(K.out(K.compile(base({ show: false }), "l", ctxOf()), io()).hidden, true);
  // A moved group moves the key.
  assert.deepEqual(K.out(K.compile(base({ x: 5, y: 5 }), "l", ctxOf()), io({ ox: 20, oy: 30 })).box.slice(0, 2), [25, 35]);
});

test("two keys that overlap are found, so one can never cover the other's marks", () => {
  const at = (x, y) => ({ key: true, hidden: false, box: [x, y, 100, 60] });
  assert.equal(K.overlap([at(0, 0), at(100, 0)]), false);
  assert.equal(K.overlap([at(0, 0), { kids: [{ items: [at(50, 30)] }] }]), true);
  assert.equal(K.overlap([at(0, 0), { key: true, hidden: true }]), false);
});

test("icons: the app's by name, the file's own by meaning, the caution glyph takes a small key's icon", () => {
  const asked = [];
  const ctx = { appIcon: (n) => { asked.push(`app:${n}`); return new El("svg"); }, fileIcon: (f, st) => { asked.push(`file:${f}:${st}`); return new El("svg"); } };
  drawn(base({ meaning: "on", icon: { on: "gear-down", off: "gear-up" } }), {}, ctx);
  assert.ok(asked.includes("app:gear-down"));
  asked.length = 0;
  drawn(base({ meaning: "arm", icon: { on: "gear-down", off: "gear-up" } }), {}, ctx);
  assert.ok(asked.includes("app:gear-up"), "a meaning with no icon falls back to off");
  asked.length = 0;
  drawn(base({ meaning: "arm", file: "cap" }), {}, ctx);
  assert.ok(asked.includes("file:cap:changing"));
  asked.length = 0;
  drawn(base({ meaning: "on", file: "cap", press: "p" }), {}, { ...ctx, step: { id: "p", name: "pressed" } });
  assert.ok(asked.includes("file:cap:pressed"));
  const small = drawn(base({ meaning: "warn", icon: "lights", w: 100, h: 48 }), {}, ctx);
  assert.ok(small.key.classList.contains("gly-in"));
});

test("the key builds the same elements as keyHtml, class for class", () => {
  const src = fs.readFileSync(path.join(__dirname, "../../pages/dash.html"), "utf8");
  const body = /function keyHtml\([^)]*\) \{[\s\S]*?\n    \}\n/.exec(src)[0];
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
  const keyHtml = new Function("icon", "fit1", "wrapFit", "labelStep", `return ${body.trim()}`)(
    (n, size) => (n ? `<span class="ic${size === 48 ? " i48" : ""}"><svg></svg></span>` : ""),
    (cls, t) => `<span class="fit ${cls}">${esc(t)}</span>`, (t) => t, () => 11);
  const classesOf = (html) => [...html.matchAll(/<(div|span)\s+class="([^"]*)"/g)].map((m) => m[2].split(/\s+/).filter(Boolean).sort().join("."));
  // kw marks a file key's word, sized by the key's box and role (widget-key.js wordText); the rest is keyHtml's.
  const domClasses = (n) => all(n).filter((e) => e.tagName !== "svg").map((e) => [...e._cls].filter((c) => c !== "kw").sort().join("."));
  for (const [m, W, H] of [["on", 200, 120], ["off", 120, 72], ["warn", 100, 48], ["bad", 200, 120], ["nd", 160, 120], ["sel", 90, 40], ["arm", 300, 140]]) {
    const html = keyHtml({ m, ic: "lights", box: [W, H], words: [["lbl", "LIGHTS", 15], ["val", "ON", 28]] });
    const { key } = drawn(base({ meaning: m, icon: "lights", w: W, h: H }), { W: 400, H: 300 });
    assert.deepEqual(domClasses(key), classesOf(html), `${m} ${W}x${H}`);
    assert.equal(key.dataset.m, /data-m="([^"]+)"/.exec(html)[1]);
  }
});

test("the module builds no markup: no innerHTML, no outerHTML, no insertAdjacentHTML, no eval", () => {
  const src = fs.readFileSync(path.join(__dirname, "../../pages/widget-key.js"), "utf8");
  for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "eval(", "new Function", "setAttribute(\"on", "javascript:"]) assert.equal(src.includes(bad), false, bad);
});
