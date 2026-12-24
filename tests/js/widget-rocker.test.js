// The rocker switch files (pages/widgets/nav-scm-rocker*.json, rocker-*.json): each side sends only
// its own set action, read only and empty places send nothing, and every state draws as designed.
const test = require("node:test");
const assert = require("node:assert/strict");
const E = require("../../pages/widget-engine.js");
const { widgetFile } = require("./widget-file.js");

const load = (name) => {
  const c = E.compile(require(widgetFile(name)));
  assert.equal(c.errors, undefined, JSON.stringify(c.errors));
  return c.widget;
};
const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 48: { label: 11, small: 12, value: 15, big: 22 } };
const layout = (w, h, cell, orientation) => ({ W: w * cell - 8, H: h * cell - 8, cell, pad: cell === 48 ? 6 : 9, fs: FS[cell], mono: false, label: "", options: { orientation } });
const flat = (o) => (o.kids ? o.kids.flatMap(flat) : o.items ? o.items.flatMap(flat) : [o]);
const drawn = (f) => f.layers.flatMap(flat).filter((o) => o.on);
const texts = (f) => drawn(f).filter((o) => o.text !== undefined);
const status = (f) => (f.layers.at(-1).on ? f.layers.at(-1).text : undefined);
const lit = (f) => texts(f).filter((o) => o.paint.fill === "lamp-on").map((o) => o.text);
const centre = (p) => [p.x + p.w / 2, p.y + p.h / 2];
const area = (f, id) => f.press.find((p) => p.id === id);
const tilt = (f) => {
  const g = f.layers.find((o) => o.axis === "x");
  return [g.a.tilt, g.kids[0].a.tilt];
};

const mode = (id, m) => ({ modes: { [id]: { freshness: "fresh", ...m } } });
const op = (m) => mode("operator_mode", m);
// A toggle as the service sends it to files: a mode of two positions, on and off.
const power = (id, on) => mode(id, { position: on ? "on" : "off" });

const FILES = {
  "nav-scm-rocker": { sends: { nav: { state: "master_mode", position: "nav" }, scm: { state: "master_mode", position: "scm" } } },
  "nav-scm-rocker-3": { sends: { nav: { state: "master_mode", position: "nav" }, scm: { state: "master_mode", position: "scm" } }, emptyCentre: "nav" },
  "rocker-qtm-flt": { sends: { qtm: { state: "operator_mode", position: "qtm" }, flt: { state: "operator_mode", position: "flt" } } },
  "rocker-gun-msl": { sends: { gun: { state: "operator_mode", position: "gun" } }, readOnlyAfter: "gun" },
  "rocker-qtm-scan-flt": { sends: { qtm: { state: "operator_mode", position: "qtm" }, scan: { state: "operator_mode", position: "scan" }, flt: { state: "operator_mode", position: "flt" } } },
  "rocker-gun-centre-msl": { sends: { gun: { state: "operator_mode", position: "gun" } }, emptyCentre: "gun", readOnlyAfter: "gun" },
  "rocker-thrusters": { sends: { on: { state: "power.thrusters", position: "on" }, off: { state: "power.thrusters", position: "off" } } },
  "rocker-shields": { sends: { on: { state: "power.shields", position: "on" }, off: { state: "power.shields", position: "off" } } },
};
const SIZES = [[2, 3, 72], [2, 2, 72], [3, 2, 72], [2, 3, 48], [3, 3, 48]];

for (const [name, want] of Object.entries(FILES)) {
  test(`${name}: compiles, offers orientation, and each side sends only its own set action`, () => {
    const w = load(name);
    assert.ok(w.options.orientation, "orientation is a player option");
    const vals = name.includes("thrusters") ? power("power.thrusters", true) : name.includes("shields") ? power("power.shields", true) : name.startsWith("nav") ? mode("master_mode", { position: "nav", spooled: true }) : op({ raw: "MINING" });
    for (const [cw, ch, cell] of SIZES) for (const o of ["vertical", "horizontal"]) {
      const inst = E.instance(w);
      const f = E.frame(inst, { vals, layout: layout(cw, ch, cell, o), t: 10 });
      assert.deepEqual(f.press.map((p) => p.id).sort(), Object.keys(want.sends).sort());
      for (const p of f.press) {
        assert.ok(p.on && p.w > 0 && p.h > 0, `${name} ${p.id} has an area`);
        const sent = E.press(E.instance(w), f, ...centre(p), 10);
        assert.deepEqual(sent, { id: p.id, send: want.sends[p.id] });
        if (sent.send.action) assert.doesNotMatch(sent.send.action, /toggle|cycle/);
      }
      if (want.readOnlyAfter) {
        // MSL: the side past GUN (and past the centre) has no area, so a press there sends nothing.
        const g = area(f, want.readOnlyAfter);
        const at = o === "vertical" ? [g.x + g.w / 2, g.y + g.h * 1.9] : [g.x + g.w * 1.9, g.y + g.h / 2];
        assert.equal(E.press(E.instance(w), f, ...at, 10), null, `${name} ${o}: MSL sends nothing`);
      }
      if (want.emptyCentre) {
        const g = area(f, want.emptyCentre);
        const at = o === "vertical" ? [g.x + g.w / 2, g.y + g.h + 4] : [g.x + g.w + 4, g.y + g.h / 2];
        assert.equal(E.press(E.instance(w), f, ...at, 10), null, `${name} ${o}: the empty centre sends nothing`);
      }
      for (const t of texts(f)) assert.ok(t.a.size >= 10, `${name}: no text under 10 px`);
    }
  });
}

test("orientation: upright stacks the sides and tilts about x; sideways sets them side by side and tilts about y", () => {
  const w = load("rocker-qtm-flt");
  const up = E.frame(E.instance(w), { vals: op({ position: "qtm" }), layout: layout(2, 3, 72, "vertical"), t: 1 });
  const side = E.frame(E.instance(w), { vals: op({ position: "qtm" }), layout: layout(2, 3, 72, "horizontal"), t: 1 });
  assert.ok(area(up, "flt").y >= area(up, "qtm").y + area(up, "qtm").h - 0.01);
  assert.equal(area(up, "flt").x, area(up, "qtm").x);
  assert.ok(area(side, "flt").x >= area(side, "qtm").x + area(side, "qtm").w - 0.01);
  assert.equal(area(side, "flt").y, area(side, "qtm").y);
  assert.deepEqual(tilt(up), [12, 0]);
  assert.deepEqual(tilt(side), [0, 11]);
  const flt = E.frame(E.instance(w), { vals: op({ position: "flt" }), layout: layout(2, 3, 72, "vertical"), t: 1 });
  assert.deepEqual(tilt(flt), [-12, 0]);
  const def = E.frame(E.instance(w), { vals: op({ position: "qtm" }), layout: { ...layout(2, 3, 72), options: {} }, t: 1 });
  assert.deepEqual(tilt(def), [12, 0], "upright by default");
});

test("the reported side is lit; waiting levels the paddle until the game reports, then shows the game", () => {
  const w = load("nav-scm-rocker");
  const inst = E.instance(w);
  const lay = layout(2, 3, 72, "vertical");
  const nav = mode("master_mode", { position: "nav", spooled: true }), scm = mode("master_mode", { position: "scm", spooled: true });
  let f = E.frame(inst, { vals: nav, layout: lay, t: 10 });
  assert.equal(f.state, "");
  assert.deepEqual(lit(f), ["NAV"]);
  assert.equal(status(f), "Game: NAV");
  assert.deepEqual(E.press(inst, f, ...centre(area(f, "scm")), 10), { id: "scm", send: { state: "master_mode", position: "scm" } });
  f = E.frame(inst, { vals: nav, layout: lay, t: 10.4 });
  assert.equal(f.state, "arm");
  assert.equal(status(f), "To SCM, waiting");
  assert.ok(Math.abs(tilt(E.frame(inst, { vals: nav, layout: lay, t: 11.6 }))[0]) < 0.01, "level while waiting (eased)");
  assert.deepEqual(lit(f), ["SCM"], "the target word lights and pulses");
  const outline = drawn(f).filter((o) => o.paint && o.paint.dashes && o.paint.stroke === "lamp-on");
  assert.equal(outline.length, 1, "one dashed outline, on the target half");
  f = E.frame(inst, { vals: scm, layout: lay, t: 11.7 });
  f = E.frame(inst, { vals: scm, layout: lay, t: 11.8 });
  assert.equal(f.state, "");
  assert.equal(status(f), "Game: SCM");
  assert.deepEqual(lit(f), ["SCM"]);
  E.press(inst, f, ...centre(area(f, "nav")), 12);
  assert.equal(E.frame(inst, { vals: scm, layout: lay, t: 13.9 }).state, "arm");
  f = E.frame(inst, { vals: scm, layout: lay, t: 14.1 });
  assert.equal(f.state, "", "after 2 s it goes back to what the game reports");
  assert.equal(status(f), "Game: SCM");
  const small = E.frame(E.instance(w), { vals: nav, layout: layout(2, 2, 48, "vertical"), t: 1 });
  assert.equal(status(small), "Game NAV", "48 px cells use the short form");
  const si = E.instance(w);
  const sf = E.frame(si, { vals: nav, layout: layout(2, 2, 48, "vertical"), t: 1 });
  E.press(si, sf, ...centre(area(sf, "scm")), 1);
  assert.equal(status(E.frame(si, { vals: nav, layout: layout(2, 2, 48, "vertical"), t: 1.2 })), "To SCM");
});

test("neither: another operator mode levels the paddle, lights nothing and names the mode", () => {
  for (const name of ["rocker-qtm-flt", "rocker-gun-msl", "rocker-qtm-scan-flt"]) {
    const f = E.frame(E.instance(load(name)), { vals: op({ raw: "MINING" }), layout: layout(2, 3, 72, "vertical"), t: 1 });
    assert.equal(f.state, "");
    assert.deepEqual(lit(f), []);
    assert.deepEqual(tilt(f), [0, 0]);
    assert.equal(status(f), "Game: MINING");
  }
  const g3 = E.frame(E.instance(load("rocker-gun-centre-msl")), { vals: op({ raw: "SCANNING" }), layout: layout(2, 3, 72, "vertical"), t: 1 });
  assert.equal(status(g3), "Game: SCAN");
  assert.ok(texts(g3).some((o) => o.text === "SCAN"), "the empty centre names the reported mode");
  const flt = E.frame(E.instance(load("rocker-gun-msl")), { vals: op({ position: "flt" }), layout: layout(2, 3, 72, "vertical"), t: 1 });
  assert.equal(status(flt), "Game: FLT");
});

test("read only MSL lights from the game's missile mode; the scan centre lights from scan", () => {
  for (const name of ["rocker-gun-msl", "rocker-gun-centre-msl"]) {
    const f = E.frame(E.instance(load(name)), { vals: op({ raw: "MISSILE" }), layout: layout(2, 3, 72, "vertical"), t: 1 });
    assert.deepEqual(lit(f), ["MSL"]);
    assert.equal(status(f), "Game: MSL");
    assert.deepEqual(tilt(f), [-12, 0]);
  }
  const w = load("rocker-qtm-scan-flt");
  for (const m of [{ position: "scan" }, { raw: "SCANNING" }]) {
    const f = E.frame(E.instance(w), { vals: op(m), layout: layout(2, 3, 72, "vertical"), t: 1 });
    assert.deepEqual(lit(f), ["SCAN"]);
    assert.equal(status(f), "Game: SCAN");
    assert.deepEqual(tilt(f), [0, 0], "the centre lit: the paddle sits level");
  }
});

test("on/off: the lens lights while on, each side waits for the game", () => {
  const w = load("rocker-thrusters");
  const lay = layout(2, 2, 72, "vertical");
  const lens = (f) => drawn(f).some((o) => o.paint && o.paint.filter === "glow" && o.paint.fill === "lamp-on");
  let f = E.frame(E.instance(w), { vals: power("power.thrusters", true), layout: lay, t: 1 });
  assert.equal(status(f), "Game: ON");
  assert.ok(lens(f));
  assert.deepEqual(tilt(f), [12, 0]);
  f = E.frame(E.instance(w), { vals: power("power.thrusters", false), layout: lay, t: 1 });
  assert.equal(status(f), "Game: OFF");
  assert.ok(!lens(f));
  assert.deepEqual(tilt(f), [-12, 0]);
  const inst = E.instance(w);
  f = E.frame(inst, { vals: power("power.thrusters", false), layout: lay, t: 5 });
  assert.deepEqual(E.press(inst, f, ...centre(area(f, "off")), 5).send, { state: "power.thrusters", position: "off" });
  assert.equal(inst.pending, null, "pressing the side the game reports waits for nothing");
  E.press(inst, f, ...centre(area(f, "on")), 5);
  f = E.frame(inst, { vals: power("power.thrusters", false), layout: lay, t: 5.3 });
  assert.equal(f.state, "arm");
  assert.equal(status(f), "To ON, waiting");
  f = E.frame(inst, { vals: power("power.thrusters", true), layout: lay, t: 5.6 });
  assert.equal(status(E.frame(inst, { vals: power("power.thrusters", true), layout: lay, t: 5.7 })), "Game: ON");
});

test("no data: the app's NO DATA, dim words, nothing lit", () => {
  for (const name of Object.keys(FILES)) {
    const f = E.frame(E.instance(load(name)), { vals: {}, layout: layout(2, 3, 72, "vertical"), t: 1 });
    assert.equal(f.state, "nd", name);
    assert.deepEqual(lit(f), [], name);
    assert.equal(status(f), undefined, `${name}: the app's NO DATA strip takes the status line's place`);
    assert.deepEqual(tilt(f), [0, 0]);
  }
  const stale = E.frame(E.instance(load("rocker-qtm-flt")), { vals: { modes: { operator_mode: { freshness: "stale", position: "qtm" } } }, layout: layout(2, 3, 72, "vertical"), t: 1 });
  assert.equal(stale.state, "nd");
});
