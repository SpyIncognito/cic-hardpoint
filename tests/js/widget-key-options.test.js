// The key options added for the built-in key looks (section 6c, draft): one word size across a
// widget's keys, icon only when small, a sub-word line, and the ok meaning. Each is data the app
// draws; none lets a file pick a size, a colour or a class.
const test = require("node:test");
const assert = require("node:assert/strict");
global.HP_GAUGES = require("./catalog-scales.js");
const K = require("../../pages/widget-key.js");
global.HP_KEY = K;
const E = require("../../pages/widget-engine.js");

class El {
  constructor(tag) {
    this.tagName = tag;
    this.kids = [];
    this.dataset = {};
    this.style = { setProperty: (k, v) => { this.style[k] = v; } };
    this.hidden = false;
    this.textContent = "";
    this.title = "";
    this._cls = new Set();
    const self = this;
    this.classList = {
      add: (...c) => c.forEach((x) => self._cls.add(x)),
      toggle: (c, on) => (on ? self._cls.add(c) : self._cls.delete(c)),
      contains: (c) => self._cls.has(c),
    };
  }
  set className(v) { this._cls = new Set(String(v).split(/\s+/).filter(Boolean)); }
  get className() { return [...this._cls].join(" "); }
  setAttribute() {}
  appendChild(c) { this.kids.push(c); return c; }
  append(...cs) { cs.forEach((c) => this.appendChild(c)); }
  replaceChildren(...cs) { this.kids = cs; }
}
const DOC = { createElement: (t) => new El(t) };
const all = (n) => [n, ...n.kids.flatMap(all)];
const texts = (n) => all(n).filter((e) => e.className.startsWith("fit")).map((e) => [e.className, e.textContent]);

const fail = (at, why) => { const e = new Error(why); e.at = at; throw e; };
const ctxOf = () => ({ formula: (src) => ({ v: src }), icons: {}, parents: [], fail });
const io = (more = {}) => ({ run: (t) => t.v, nd: false, part: false, W: 600, H: 400, ...more });
const base = (more = {}) => ({ type: "key", x: 0, y: 0, w: 120, h: 72, meaning: "on", label: "GEAR", words: ["DOWN"], ...more });
const refused = (l, at, why) => assert.throws(() => K.compile(l, "layers[0]", ctxOf()), (e) => {
  assert.equal(e.at, at, `refused at ${e.at}: ${e.message}`);
  if (why) assert.match(e.message, why);
  return true;
});
const drawn = (l, ioMore, ctx) => {
  const node = K.build(new El("div"), DOC);
  const o = K.out(K.compile(l, "layers[0]", ctxOf()), io(ioMore));
  K.apply(node, o, { appIcon: () => new El("svg"), labelStep: 11, ...ctx });
  return { o, key: node.key };
};

test("wordsWhenSmall takes hide or keep only; nothing else, not a formula, not a size", () => {
  for (const v of ["HIDE", "hidden", true, 1, "", "small ? 'hide' : 'keep'", { hide: true }, ["hide"], null]) {
    refused(base({ icon: "power", wordsWhenSmall: v }), "layers[0].wordsWhenSmall", /hide or keep/);
  }
  assert.equal(K.compile(base({ wordsWhenSmall: "keep" }), "layers[0]", ctxOf()).hideSmall, false);
});

test("icon only: the app decides, and only for a key with an icon and no room for it beside its words", () => {
  const small = { w: 43, h: 30, icon: "power", wordsWhenSmall: "hide" };
  const { key } = drawn(base(small));
  assert.ok(key.classList.contains("icon-only"));
  assert.deepEqual(texts(key), [], "no label, no words: the icon alone");
  const ic = all(key).find((e) => e.className === "ic");
  assert.deepEqual([ic.style.left, ic.style.top], ["9px", "3px"], "a 24 px icon in the middle, as the built-in power key");
  assert.equal(key.title, "", "the tooltip is the app's words for the press, never the file's");
  // Room for the icon beside the words: the words stay.
  assert.ok(!drawn(base({ ...small, w: 160, h: 72 })).key.classList.contains("icon-only"));
  // keep, the default: the words stay and the icon goes, as before.
  assert.deepEqual(texts(drawn(base({ ...small, wordsWhenSmall: "keep" })).key).map((t) => t[1]), ["GEAR", "DOWN"]);
  assert.deepEqual(texts(drawn(base({ w: 43, h: 30, icon: "power" })).key).map((t) => t[1]), ["GEAR", "DOWN"]);
  // No icon: nothing to show alone, so the words stay.
  assert.deepEqual(texts(drawn(base({ w: 43, h: 30, wordsWhenSmall: "hide" })).key).map((t) => t[1]), ["GEAR", "DOWN"]);
});

test("icon only keeps the app's marks: no data still dashes and says NO DATA, below an icon that fits above it", () => {
  const { key } = drawn(base({ w: 43, h: 60, icon: "power", wordsWhenSmall: "hide" }), { nd: true });
  assert.equal(key.dataset.m, "nd");
  assert.equal(all(key).find((e) => e.className === "kstrip").textContent, "NO DATA");
  assert.equal(all(key).find((e) => e.className === "ic").style.top, `${Math.floor((60 - 11 - 8 - 24) / 2)}px`);
  // No room above the strip: the words come back rather than an icon over the strip.
  assert.ok(!drawn(base({ w: 43, h: 40, icon: "power", wordsWhenSmall: "hide" }), { nd: true }).key.classList.contains("icon-only"));
});

test("sub: a small label line, as text, cut to 40 characters, the first to go when room runs out", () => {
  const hostile = "<img src=x onerror=alert(1)>".padEnd(60, "x");
  const { key, o } = drawn(base({ sub: hostile }));
  assert.equal(o.sub, hostile.slice(0, 40));
  const line = all(key).find((e) => e.className === "fit lbl opt");
  assert.equal(line.textContent, hostile.slice(0, 40), "text, never markup");
  assert.equal(line.style["--fh"], "13", "the app's size for a sub-word, as the built-in tiles");
  assert.deepEqual(texts(key).map((t) => t[0]), ["fit lbl", "fit kw val", "fit lbl opt"], "under the words");
  for (const [v, want] of [[42, "42"], [{}, ""], [["x"], ""], [null, ""], ["   ", ""]]) {
    assert.equal(K.out(K.compile(base({ sub: v }), "l", ctxOf()), io()).sub, want);
  }
  assert.ok(!all(drawn(base({ sub: "" })).key).some((e) => e.className === "fit lbl opt"), "an empty sub draws no line");
});

test("ok is a meaning from the fixed list; a colour or a near miss is still no data", () => {
  assert.equal(drawn(base({ meaning: "ok" })).key.dataset.m, "ok");
  for (const m of ["OK", "ok ", "green", "#00ff00", "var(--ok)", "landed"]) assert.equal(drawn(base({ meaning: m })).o.m, "nd", m);
  assert.equal(drawn(base({ meaning: "ok" }), { nd: true }).o.m, "nd", "no data stays the app's");
  assert.equal(K.compile(base({ icon: { ok: "gear-down", off: "gear-up" } }), "l", ctxOf()).icon.map.ok, "gear-down");
});

const fileWith = (more) => ({
  format: 1, id: "t", version: "1.0.0", name: "T", tip: "", binds: { on: { value: "ship.landed", as: "on" } },
  layers: [{ type: "key", x: 0, y: 0, w: 100, h: 60, meaning: "on ? 'on' : 'off'", words: ["'A'"] }], ...more,
});
const errAt = (def) => (E.compile(def).errors || [{}])[0].key;

test("keyWords: own or same at the top level, only in a widget with keys", () => {
  assert.equal(E.compile(fileWith({ keyWords: "same" })).widget.keyWords, "same");
  assert.equal(E.compile(fileWith({ keyWords: "own" })).widget.keyWords, "own");
  for (const v of ["SAME", true, 1, "", { same: true }, ["same"], null, "fit"]) assert.equal(errAt(fileWith({ keyWords: v })), "keyWords", JSON.stringify(v));
  assert.equal(errAt(fileWith({ keyWords: "same", layers: [{ type: "rect", x: 0, y: 0, w: 1, h: 1 }] })), "keyWords");
  // Inside a key it is not a key of the layer: a file cannot size one key against another.
  assert.equal(errAt(fileWith({ layers: [{ type: "key", x: 0, y: 0, w: 100, h: 60, meaning: "'on'", keyWords: "same" }] })), "layers[0].keyWords");
});

test("the key options are listed in the schema the service reads keys from", () => {
  const schema = require("../../pages/widget-format-v1.schema.json");
  assert.deepEqual(schema.properties.keyWords.enum, ["own", "same"]);
  const key = (schema.$defs.layer.anyOf || schema.$defs.layer.oneOf).find((a) => a.properties && a.properties.type && a.properties.type.const === "key");
  assert.deepEqual(key.properties.wordsWhenSmall.enum, ["hide", "keep"]);
  assert.ok(key.properties.sub);
  assert.ok(key.properties.icon.anyOf[1].properties.ok);
});

test("a key word is sized by its key's box and role, never its own length; short is its one-line form", () => {
  const bare = (more) => { const { label, ...l } = base(more); return l; };
  const n = (key) => all(key).filter((e) => e.className === "fit kw val").map((e) => [e.textContent, e.style["--n"]]);
  // A name with no label: every word measured as WORD_REF characters, ESP and Shields on alike.
  for (const word of ["ESP", "Shields on", "Thrusters on"]) assert.deepEqual(n(drawn(bare({ words: [word] })).key), [[word, String(K.WORD_REF)]]);
  // A state under a label: measured as STATE_REF characters, ON and DOWN alike.
  for (const word of ["ON", "DOWN"]) assert.deepEqual(n(drawn(base({ words: [word] })).key), [[word, String(K.STATE_REF)]]);
  const { key, o } = drawn(bare({ words: ["Caution PWR"], short: "PWR" }));
  assert.equal(o.short, "PWR");
  const word = all(key).find((e) => e.className === "fit kw val");
  assert.equal(word.textContent, "Caution PWR", "the page swaps in the short form only when the word does not fit");
  assert.equal(word.dataset.short, "PWR");
  assert.equal(word.dataset.long, "Caution PWR");
  assert.equal(all(drawn(bare({ words: ["PWR"], short: "PWR" })).key).find((e) => e.className === "fit kw val").dataset.short, undefined, "a word that is its own short form has none");
});
