// The push button files (pages/widgets/push-*.json): each sends only its own action, shows the
// approved states through the press steps, and never draws a status word.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const E = require("../../pages/widget-engine.js");

const { widgetFile, F1_DIR, PAGES_DIR } = require("./widget-file.js");

const pushes = (dir) => fs.readdirSync(dir).filter((f) => /^push-.*\.json$/.test(f));
const FILES = [...pushes(PAGES_DIR), ...pushes(F1_DIR)].sort();
const SENDS = { "": "v_atc_request", lock: "v_lock_all_doors", ping: "v_invoke_ping", atc: "v_atc_request" };
const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 48: { label: 11, small: 12, value: 15, big: 22 } };
const GAME = { values: { "app.link": { text: "LIVE", tone: "ok", on: true } } };
const WAITING = { values: { "app.link": { text: "WAITING", tone: "unknown", on: false } } };

const raw = (f) => JSON.parse(fs.readFileSync(widgetFile(f.replace(/\.json$/, "")), "utf8"));
const load = (f) => {
  const c = E.compile(raw(f));
  assert.equal(c.errors, undefined, `${f}: ${JSON.stringify(c.errors)}`);
  return c.widget;
};
const layoutOf = (def, cell, more = {}) => ({ W: def.size.w * cell - 8, H: def.size.h * cell - 8, cell, pad: cell === 48 ? 6 : 9, fs: FS[cell], mono: false, label: "", ...more });

/** One frame, frozen dt seconds after a press (no press when dt is null). */
function at(f, { cell = 72, vals = GAME, dt = null, refused = false, label = "", radius } = {}) {
  const def = raw(f);
  const inst = E.instance(load(f));
  const t = 10;
  if (dt !== null) {
    E.pressArea(inst, "push", t - dt);
    if (refused) E.answered(inst, "push", false);
  }
  return { def, out: E.frame(inst, { vals, layout: layoutOf(def, cell, { label, radius }), t, reduced: true }) };
}
/** Every drawn layer, depth first. */
function drawn(layers, list = []) {
  for (const o of layers) {
    if (!o || !o.on && !o.items) continue;
    for (const one of o.items || [o]) {
      if (!one.on) continue;
      list.push(one);
      if (one.kids) drawn(one.kids, list);
    }
  }
  return list;
}
const texts = (out) => drawn(out.layers).filter((o) => o.text !== undefined).map((o) => o.text);
const kindOf = (f) => (f.match(/^push-[a-z]+-?([a-z]*)\.json$/) || [])[1] || "";

test("push: there are the three shapes, each with words, ping and lock, and the icon set", () => {
  for (const s of ["round", "square", "wide"]) for (const k of ["", "-ping", "-lock"]) assert.ok(FILES.includes(`push-${s}${k}.json`), `push-${s}${k}.json`);
  assert.ok(FILES.includes("push-square-atc.json"));
});

test("push: every file compiles as format 1, its id is its file name, and it is sized as the mockup", () => {
  for (const f of FILES) {
    const def = raw(f);
    load(f);
    assert.equal(def.format, 1);
    assert.equal(`${def.id}.json`, f);
    assert.deepEqual(def.size, f.startsWith("push-wide") ? { w: 3, h: 2 } : { w: 2, h: 2 }, f);
  }
});

test("push: one press area over the whole widget, sending only the file's own action, with the timed steps", () => {
  for (const f of FILES) {
    const w = load(f);
    assert.equal(w.press.length, 1, f);
    const P = w.press[0];
    assert.deepEqual(P.send, { action: SENDS[kindOf(f)] }, f);
    assert.deepEqual(P.steps, { pressed: 520, sent: 1000, refused: 2200 }, f);
    for (const cell of [72, 48]) {
      const { def, out } = at(f, { cell });
      const L = layoutOf(def, cell);
      for (const [x, y] of [[1, 1], [L.W / 2, L.H / 2], [L.W - 1, L.H - 1]]) assert.equal(E.hitTest(out, x, y), "push", `${f} at ${x},${y}`);
      const inst = E.instance(w);
      const fr = E.frame(inst, { vals: GAME, layout: L, t: 1 });
      assert.deepEqual(E.press(inst, fr, L.W / 2, L.H / 2, 1), { id: "push", send: { action: SENDS[kindOf(f)] } }, f);
    }
  }
});

test("push: no data while the link is not live, the press is off and the edge is dashed", () => {
  for (const f of FILES) {
    assert.equal(at(f, { vals: WAITING }).out.state, "nd", f);
    const { out } = at(f, { vals: {} });
    assert.equal(out.state, "nd", f);
    assert.equal(out.press[0].on, false, f);
    const edge = out.layers[3];
    assert.equal(edge.paint.dashes, true, f);
    assert.equal(edge.paint.stroke, "faint", f);
    assert.equal(E.hitTest(out, 20, 20), null, f);
    const ok = at(f).out;
    assert.equal(ok.state, "", f);
    assert.equal(ok.press[0].on, true, f);
    assert.notEqual(ok.layers[3].paint.dashes, true, f);
  }
});

test("push: the refused step turns the edge red; no other step does; the REFUSED plate is the app's", () => {
  for (const f of FILES) {
    const r = at(f, { dt: 0.9, refused: true }).out;
    assert.equal(r.layers[3].paint.stroke, "bad", f);
    assert.ok(!texts(r).includes("REFUSED"), f);
    for (const o of [at(f).out, at(f, { dt: 0.2 }).out, at(f, { dt: 0.9 }).out, at(f, { vals: {} }).out]) assert.notEqual(o.layers[3].paint.stroke, "bad", f);
    // After the refused step the button is idle again.
    assert.notEqual(at(f, { dt: 0.52 + 2.3, refused: true }).out.layers[3].paint.stroke, "bad", f);
  }
});

test("push: pressed floods the cap and sinks it, sent keeps a faint light, idle is dark", () => {
  for (const f of FILES) {
    const cap = (o) => o.layers[5];
    const flood = (o) => cap(o).kids[3];
    const idle = at(f).out, pressed = at(f, { dt: 0.2 }).out, sent = at(f, { dt: 0.9 }).out, after = at(f, { dt: 1.6 }).out;
    assert.equal(flood(idle).on, false, f);
    assert.equal(flood(pressed).a.opacity, 1, f);
    assert.ok(cap(pressed).a.scale < 1, f);
    assert.ok(flood(sent).a.opacity > 0 && flood(sent).a.opacity < 0.3, f);
    assert.equal(cap(sent).a.scale, 1, f);
    assert.equal(flood(after).on, false, f);
    // The light runs round the edge while pressed.
    const light = pressed.layers[4];
    if (f.startsWith("push-round")) assert.ok(light.a.to - light.a.from > 359, f);
    else assert.equal(light.paint.dash[0], 1, f);
    assert.equal(idle.layers[4].on, false, f);
  }
});

test("push: no status words; the only words are the button's own", () => {
  for (const f of FILES) {
    const own = { "push-round": "ATC", "push-square": "ATC", "push-wide": "REQUEST ATC" }[f.replace(".json", "")] ||
      { lock: f.startsWith("push-wide") ? "LOCK DOORS" : "LOCK ALL", ping: f.startsWith("push-wide") ? "RADAR PING" : "PING", atc: "ATC" }[kindOf(f)];
    for (const cell of [72, 48]) {
      for (const o of [{}, { dt: 0.2 }, { dt: 0.9 }, { dt: 0.9, refused: true }, { vals: {} }]) {
        for (const t of texts(at(f, { cell, ...o }).out)) assert.ok(t === own, `${f}: '${t}'`);
      }
    }
    assert.ok(texts(at(f, { label: "Hangar" }).out).includes("Hangar"), `${f}: the board name replaces the words`);
  }
});

test("push: words fit inside the widget at 72 and 48 px cells, never under 10 px", () => {
  for (const f of FILES) {
    for (const cell of [72, 48]) {
      const { def, out } = at(f, { cell });
      const L = layoutOf(def, cell);
      for (const o of drawn(out.layers).filter((x) => x.text !== undefined)) {
        assert.ok(o.a.size >= 10, `${f} ${cell}: ${o.text} at ${o.a.size}`);
        const w = E.textw(o.text, o.a.size, false);
        assert.ok(o.a.x - w / 2 >= 0 && o.a.x + w / 2 <= L.W, `${f} ${cell}: ${o.text} is cut`);
        assert.ok(o.a.y > o.a.size * 0.7 && o.a.y <= L.H, `${f} ${cell}: ${o.text} is cut`);
      }
    }
  }
});

test("push: the icon set shows its own icon per step and falls back to the idle one", () => {
  const f = "push-square-atc.json";
  const w = load(f);
  const names = w.layers[5].layers.filter((L) => L.type === "icon").map((L) => L.icon);
  assert.deepEqual(names, ["atc", "atc-loading", "lock"]);
  const shown = (o) => o.layers[5].kids.slice(-3).map((k, i) => (k.on ? names[i] : null)).filter(Boolean);
  assert.deepEqual(shown(at(f).out), ["atc"]);
  assert.deepEqual(shown(at(f, { dt: 0.2 }).out), ["atc-loading"]);
  // Dark on the lit cap while pressed, as the words are.
  assert.equal(at(f, { dt: 0.2 }).out.layers[5].kids.find((k) => k.on && k.cls !== undefined && k.a.size && k.text === undefined && k.cls.includes("t-bg")) !== undefined, true);
  assert.deepEqual(shown(at(f, { dt: 0.9 }).out), ["atc"]);
  assert.deepEqual(shown(at(f, { dt: 0.9, refused: true }).out), ["lock"]);
  assert.deepEqual(shown(at(f, { vals: {} }).out), ["atc"]);
});

test("push: under no data the legend stays, faint, above the app's strip where it fits, and hides at 48 px", () => {
  for (const f of FILES.filter((n) => !/push-(round|square|wide)\.json$/.test(n))) {
    for (const [cell, shown] of [[72, true], [48, false]]) {
      const legend = at(f, { cell, vals: {} }).out.layers.find((o) => o.text !== undefined && o.cls && o.cls.includes("r-label"));
      assert.equal(Boolean(legend), shown, `${f} at ${cell}`);
      if (legend) assert.ok(legend.a.y <= 2 * cell - 8 - FS[cell].label - 6, `${f}: above the strip`);
    }
  }
});

test("push: corners follow the theme's radius; a pressed cap's icon is dark", () => {
  for (const f of FILES.filter((n) => n.startsWith("push-square") || n.startsWith("push-wide"))) {
    const rxs = (radius) => at(f, { radius }).out.layers.filter((o) => o.a && o.a.rx !== undefined).map((o) => o.a.rx);
    assert.ok(rxs(0).every((r) => r === 0) && rxs(6).every((r) => r > 0), f);
  }
  for (const f of FILES.filter((n) => n.includes("lock") || n.includes("ping"))) {
    const icon = (o) => [o].flatMap(function walk(x) { return [x, ...(x.kids || []).flatMap(walk)]; }).find((x) => x.a && x.a.size !== undefined && x.text === undefined);
    assert.match(icon({ kids: at(f, { dt: 0.2 }).out.layers }).cls, /t-bg/, f);
  }
});
