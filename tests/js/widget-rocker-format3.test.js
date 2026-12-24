// The shipped format 3 rocker drawings (pages/format3/types.json): a moving switch draws the
// waiting look toward the side it moves to, never no data; the side the game reports is drawn
// pressed in and lit, the other side raised.
const test = require("node:test");
const assert = require("node:assert/strict");
const path = require("node:path");
const E = require("../../pages/widget-engine.js");
const { widgetsIn, read } = require("./format3-layers.js");

const DIR = path.join(__dirname, "../../pages/format3");
const shipped = { themes: read(path.join(DIR, "themes.json")), actions: read(path.join(DIR, "actions.json")), types: read(path.join(DIR, "types.json")), widgets: widgetsIn(path.join(DIR, "widgets")) };
const { layers } = E.mergeLayers(shipped, null);
const LIVE = { "app.link": { on: true, text: "ON" } };

function draw(widgetId, choice, mode) {
  const r = E.resolveWidget(layers, widgetId, choice);
  assert.equal(r.errors, undefined, `${widgetId} as ${choice}: ${JSON.stringify(r.errors)}`);
  const c = E.compileType(r.model, {});
  assert.equal(c.errors, undefined, `${widgetId} as ${choice}: ${JSON.stringify(c.errors)}`);
  const w = c.widget;
  const data = layers.widgets[widgetId].data || widgetId;
  const out = E.frame(E.instance(w), { vals: { values: LIVE, modes: { [data]: mode } }, layout: { W: w.size.w * 72, H: w.size.h * 72, cell: 72 }, t: 1 });
  assert.equal(out.failed, undefined, `${widgetId} as ${choice}: ${out.failed}`);
  return out;
}
const texts = (out) => [...JSON.stringify(out.layers).matchAll(/"text":"((?:[^"\\]|\\.)*)"/g)].map((m) => JSON.parse(`"${m[1]}"`));

/** The paddle shown: the visible group tilted on the y axis, its parts in order along the paddle. */
function paddle(out) {
  const found = [];
  const walk = (nodes) => {
    for (const n of nodes || []) {
      if (!n || !n.on) continue;
      if (n.axis === "y") found.push(n.kids);
      else walk(n.kids);
    }
  };
  walk(out.layers);
  assert.equal(found.length, 1, "one paddle shown");
  return found[0];
}

/**
 * Each side along the paddle, A first: lit or not, and its brightness at its start and end
 * (light positive, shadow negative), from its bands or its lit paint.
 */
function sides(out) {
  const flat = [];
  for (const k of paddle(out)) {
    if (k && k.on && !k.axis && (k.kids || []).some((x) => x && x.items)) flat.push(...k.kids);
    else flat.push(k);
  }
  const found = [];
  for (let i = 0; i < flat.length - 1; i++) {
    const base = flat[i], bands = flat[i + 1];
    if (!(base && base.on && base.paint && base.paint.fill && bands && bands.items)) continue;
    const shown = bands.items.filter((b) => b.on);
    const fill = base.paint.fill;
    found.push({
      lit: fill === "lit" || fill === "lit-b" || shown.some((b) => b.paint.fill === "lamp-on"),
      ends: shown.length ? [shown[0], shown[shown.length - 1]].map((b) => (b.paint.fill === "bg" ? -1 : 1) * b.a.opacity)
        : fill === "lit" ? [1, 0] : fill === "lit-b" ? [0, 1] : [0, 0],
    });
  }
  return found;
}
// Pressed in: lighter at the pivot than at the outer end. A's pivot is its end, B's its start.
const pressedIn = (s, first) => (first ? s.ends[1] > s.ends[0] : s.ends[0] > s.ends[1]);
const raised = (s, first) => (first ? s.ends[0] > s.ends[1] : s.ends[1] > s.ends[0]);

/** The dashed waiting outlines on the paddle: true for one on side A (before the pivot). */
const waitingOn = (out) => paddle(out).filter((k) => k && k.on && k.paint && k.paint.stroke === "lamp-on" && k.paint.dashes).map((k) => k.a.x + k.a.w / 2 + k.a.y + k.a.h / 2 < 0);

const SWITCHES = [
  ["vtol", "rocker-vertical"],
  ["vtol", "rocker"],
  ["gear", "rocker-3"],
  ["power.shields", "rocker-window"],
  ["power.thrusters", "rocker-window"],
];
const WINDOW = (id, choice) => choice === "rocker-window";

for (const [id, choice] of SWITCHES) {
  test(`${id} as ${choice}: moving draws the target side waiting and "Moving to" its word, never no data`, () => {
    for (const [to, first] of [["on", true], ["off", false]]) {
      const out = draw(id, choice, { movingTo: to });
      const t = texts(out);
      assert.ok(!t.includes("No data"), `${to}: ${JSON.stringify(t)}`);
      assert.notEqual(out.state, "nd", `${to}: the drawing's state`);
      const word = WINDOW(id, choice) ? to.toUpperCase() : (first ? texts({ layers: paddle(out) })[0] : texts({ layers: paddle(out) }).at(-1));
      assert.ok(t.includes(`Moving to ${word}`), `${to}: Moving to ${word} in ${JSON.stringify(t)}`);
      assert.deepEqual(waitingOn(out), [first], `${to}: one waiting outline, on the target side`);
    }
  });

  test(`${id} as ${choice}: settled values still read the game, with no waiting look`, () => {
    for (const pos of ["on", "off"]) {
      const out = draw(id, choice, { position: pos });
      const t = texts(out);
      assert.ok(t.some((x) => /^Game:? /.test(x)), `${pos}: ${JSON.stringify(t)}`);
      assert.ok(!t.some((x) => x.startsWith("Moving to")), pos);
      assert.equal(out.state, "", pos);
      assert.deepEqual(waitingOn(out), [], pos);
    }
    assert.equal(draw(id, choice, {}).state, "nd", "no value is still no data");
  });
}

// Each rocker drawing, with the game's value for its first side and for its last.
const DEPTH = [
  ["vtol", "rocker", { position: "on" }, { position: "off" }],
  ["vtol", "rocker-vertical", { position: "on" }, { position: "off" }],
  ["gear", "rocker-3", { position: "on" }, { position: "off" }],
  ["master_mode", "rocker-3-vertical", { position: "nav" }, { position: "scm" }],
  ["operator_mode", "rocker-qtm-scan-flt", { position: "qtm" }, { position: "flt" }],
  ["operator_mode", "rocker-gun-msl", { position: "gun" }, { raw: "MISSILE" }],
  ["operator_mode", "rocker-gun-centre-msl", { position: "gun" }, { raw: "MISSILE" }],
  ["power.shields", "rocker-window", { position: "on" }, { position: "off" }],
  ["power.thrusters", "rocker-window", { position: "on" }, { position: "off" }],
];

for (const [id, choice, first, last] of DEPTH) {
  test(`${id} as ${choice}: the side the game reports is pressed in and lit, the other raised`, () => {
    for (const [mode, isFirst] of [[first, true], [last, false]]) {
      const s = sides(draw(id, choice, mode));
      assert.ok(s.length >= 2, `${JSON.stringify(mode)}: the paddle's sides`);
      const [active, other] = isFirst ? [s[0], s[s.length - 1]] : [s[s.length - 1], s[0]];
      assert.ok(pressedIn(active, isFirst), `${JSON.stringify(mode)}: active side pressed in, ends ${active.ends}`);
      assert.ok(raised(other, !isFirst), `${JSON.stringify(mode)}: other side raised, ends ${other.ends}`);
      // A window rocker lights its lens, not its paddle.
      if (!WINDOW(id, choice)) {
        assert.ok(active.lit, `${JSON.stringify(mode)}: active side lit`);
        assert.ok(!other.lit, `${JSON.stringify(mode)}: other side unlit`);
      }
    }
  });
}
