// Plan 1e: a press type's state image is drawn, a layer group by name or one of the look's own
// pictures, never only a word the look's formulas compare.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const E = require("../../pages/widget-engine.js");

const WIDGETS = path.join(__dirname, "../../pages/widgets");
const read = (file) => JSON.parse(fs.readFileSync(path.join(WIDGETS, file), "utf8"));
const LIVE = { "app.link": { text: "LIVE", tone: "ok", on: true } };
const LAYOUT = { W: 136, H: 136, cell: 72, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 }, mono: false, label: "" };
const ACTION = { of: "v_invoke_ping", type: "action", label: "Ping", short: "PING", word: "PING" };

/** As the page gives the engine a press type's images (dash.html pressImages). */
const imagesOf = (type) => [...new Set([...Object.values(type.states).map((s) => s.image), type.nullImage].filter(Boolean))];

/** The names of the named groups a frame draws, in order. */
function shownGroups(layers, outs) {
  const names = [];
  layers.forEach((L, i) => {
    const out = outs[i];
    if (!out || !out.on) return;
    if (L.name !== undefined) names.push(L.name);
    if (L.layers) names.push(...shownGroups(L.layers, out.kids));
  });
  return names;
}

function draw(look, slot, presses) {
  const r = E.compileLook(look, slot, {});
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const f = E.frame(E.instance(r.widget), { vals: { values: LIVE, modes: {}, presses }, layout: LAYOUT, t: 1, reduced: true });
  return { widget: r.widget, f, groups: shownGroups(r.widget.layers, f.layers) };
}

// A player's dropped file: a two-state type with an image per state, and a look that draws each.
const square = (fill) => ({ viewBox: [0, 0, 24, 24], shapes: [{ t: "rect", x: 2, y: 2, width: 20, height: 20, fill }] });
const PLAYER_FILE = {
  format: 2,
  definitions: {
    types: {
      "my-lamp": {
        kind: "press",
        states: {
          dark: { image: "lamp-dark", press: { fire: "on", then: "lit" } },
          lit: { image: "lamp-lit", press: { fire: "off", then: "dark" } },
        },
        default: "dark",
      },
    },
    looks: {
      "lamp-groups": {
        fits: ["action"], size: [2, 2],
        layers: [
          { type: "group", name: "lamp-dark", layers: [{ type: "rect", x: 0, y: 0, w: "W", h: "H", fill: "'lamp-off'" }] },
          { type: "group", name: "lamp-lit", layers: [{ type: "rect", x: 0, y: 0, w: "W", h: "H", fill: "'lamp-on'" }] },
        ],
        press: [{ id: "push", x: 0, y: 0, w: "W", h: "H", send: { slot: "action" } }],
      },
      // The service has read each picture's SVG file into geometry, as it does a look's icons.
      "lamp-pictures": {
        fits: ["action"], size: [2, 2],
        images: { "lamp-dark": square("#202020"), "lamp-lit": square("#ffcc00") },
        layers: [{ type: "text", text: "slot.word", x: "W / 2", y: "H - pad", anchor: "'middle'" }],
        press: [{ id: "push", x: 0, y: 0, w: "W", h: "H", send: { slot: "action" } }],
      },
    },
  },
};
const TYPE = PLAYER_FILE.definitions.types["my-lamp"];
const lampSlot = (look) => ({ ...ACTION, press: `my-ping|${look}`, sided: false, pressImages: imagesOf(TYPE) });
const shown = (look, state) => ({ [`my-ping|${look}`]: { state, image: TYPE.states[state].image } });

test("a player's two-state type draws the layer group named by the shown state's image", () => {
  const look = PLAYER_FILE.definitions.looks["lamp-groups"];
  const dark = draw(look, lampSlot("lamp-groups"), shown("lamp-groups", "dark"));
  const lit = draw(look, lampSlot("lamp-groups"), shown("lamp-groups", "lit"));
  assert.deepEqual(dark.groups, ["lamp-dark"]);
  assert.deepEqual(lit.groups, ["lamp-lit"]);
  const fills = (d) => d.f.layers.filter((o) => o.on).map((o) => o.kids[0].paint.fill);
  assert.deepEqual(fills(dark), ["lamp-off"]);
  assert.deepEqual(fills(lit), ["lamp-on"]);
});

test("a player's two-state type draws the look's own picture for the shown state", () => {
  const look = PLAYER_FILE.definitions.looks["lamp-pictures"];
  for (const state of ["dark", "lit"]) {
    const d = draw(look, lampSlot("lamp-pictures"), shown("lamp-pictures", state));
    const picture = d.f.layers[0];
    assert.equal(picture.picture, TYPE.states[state].image, state);
    assert.deepEqual(picture.a, { w: LAYOUT.W, h: LAYOUT.H }, "it covers the look");
    assert.ok(d.f.layers[1].text, "the look's own layers draw over it");
  }
});

test("a state image that names neither a group nor a picture of the look is refused", () => {
  const look = PLAYER_FILE.definitions.looks["lamp-groups"];
  const r = E.compileLook(look, { ...lampSlot("lamp-groups"), pressImages: ["lamp-dark", "lamp-gone"] }, {});
  assert.deepEqual(r.errors, [{ key: "image", reason: "the press type draws 'lamp-gone', which is neither a layer group's name nor one of the look's images" }]);
  const bad = E.compileLook({ size: [2, 2], images: { "lamp-lit": "lamp-lit.svg" }, layers: [] }, ACTION, {});
  assert.equal(bad.errors[0].key, "images.lamp-lit", "a picture the service has not read is refused");
});

test("the shipped rocker draws rock-left, rock-right, rock-centre and rock-level as its own groups", () => {
  const rocker = read("looks-rocker.json").definitions.looks.rocker;
  const types = read("press-types.json").definitions.types;
  const slot = (type) => ({
    of: "master_mode", type: "mode", label: "NAV / SCM", short: "MODE",
    positions: [{ name: "left", label: "NAV", settable: true }, { name: "right", label: "SCM", settable: true }],
    press: "master_mode|rocker", sided: true, pressImages: imagesOf(types[type]),
  });
  const at = (state, image) => draw(rocker, slot("rocker-2"), { "master_mode|rocker": { state, image } });
  assert.deepEqual(at("left", "rock-left").groups, ["rock-left"]);
  assert.deepEqual(at("right", "rock-right").groups, ["rock-right"]);
  assert.deepEqual(at(null, "rock-centre").groups, ["rock-centre"]);
  // A type that draws left with the right image: the right side goes down.
  const swapped = at("left", "rock-right");
  assert.deepEqual(swapped.groups, ["rock-right"]);
  const tilt = (d) => d.f.layers.find((o, i) => o.on && d.widget.layers[i].name).kids[0].kids[0].a.tilt;
  assert.equal(tilt(swapped), tilt(at("right", "rock-right")));
  assert.notEqual(tilt(swapped), tilt(at("left", "rock-left")));
  const three = E.compileLook(rocker, { ...slot("rocker-3"), positions: [...slot("rocker-3").positions, { name: "centre", label: "", settable: false }] }, { centre: "other modes" });
  assert.equal(three.errors, undefined, JSON.stringify(three.errors));
});

test("the rocker draws a different tilted group per side, and tilts into it over 0.2 s", () => {
  const rocker = read("looks-rocker.json").definitions.looks.rocker;
  const types = read("press-types.json").definitions.types;
  const slot = {
    of: "master_mode", type: "mode", label: "NAV / SCM", short: "MODE",
    positions: [{ name: "left", label: "NAV", settable: true }, { name: "right", label: "SCM", settable: true }],
    press: "master_mode|rocker", sided: true, pressImages: imagesOf(types["rocker-2"]),
  };
  const r = E.compileLook(rocker, slot, { orientation: "horizontal" });
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const inst = E.instance(r.widget);
  const at = (state, image, t) => {
    const f = E.frame(inst, { vals: { values: LIVE, modes: {}, presses: { "master_mode|rocker": { state, image } } }, layout: LAYOUT, t });
    const i = f.layers.findIndex((o, k) => o.on && r.widget.layers[k].name);
    // The paddle's two tilts: about x when upright, about y when sideways.
    const paddle = f.layers[i].kids[0];
    return { group: r.widget.layers[i].name, tilt: paddle.a.tilt || paddle.kids[0].a.tilt || 0 };
  };
  const left = at("left", "rock-left", 1);
  assert.equal(left.group, "rock-left");
  assert.ok(left.tilt > 10, `left tilts its way: ${left.tilt}`);
  const moving = at("right", "rock-right", 1.05);
  assert.equal(moving.group, "rock-right", "the right side's own group, at once");
  assert.ok(moving.tilt > -10 && moving.tilt < left.tilt, `on its way over: ${moving.tilt}`);
  const right = at("right", "rock-right", 2);
  assert.ok(right.tilt < -10, `right tilts the other way: ${right.tilt}`);
  const level = at(null, "rock-centre", 3);
  assert.equal(level.group, "rock-centre");
  assert.ok(Math.abs(level.tilt) < 0.01, "the null state sits level");
});

test("every shipped look with a press type has a group or picture for each image its type draws", () => {
  const types = read("press-types.json").definitions.types;
  const looks = Object.assign({}, read("looks-push.json").definitions.looks, read("looks-rocker.json").definitions.looks);
  let n = 0;
  for (const file of fs.readdirSync(WIDGETS).filter((f) => f.startsWith("widget-"))) {
    const w = read(file).widget;
    for (const [as, child] of Object.entries(w.looks)) {
      // Decision G: a push child of a switch is a latch.
      const type = typeof child.press === "string" ? child.press : (types[child.type] ? child.type : child.type === "action" && w.type === "switch" ? "latch" : null);
      if (!type) continue;
      const look = child.use ? looks[child.use] : (({ type: _t, fill: _f, ...own }) => own)(child);
      const r = E.compileLook(look, { ...ACTION, press: `${w.id}|${as}`, sided: false, pressImages: imagesOf(types[type]) }, child.options || {});
      assert.equal(r.errors, undefined, `${file} ${as}: ${JSON.stringify(r.errors)}`);
      n++;
    }
  }
  assert.ok(n >= 7, `only ${n}`);
});
