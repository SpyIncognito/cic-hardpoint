// Text boxes in a format 2 look (plan 2a): checked at load, placed in the look's own pixels at
// 48 px cells and scaled to the drawn box, the player's choices held to the box's `edit`.
const test = require("node:test");
const assert = require("node:assert/strict");
const E = require("../../pages/widget-engine.js");

const NUMBER = { of: "actor.heart_rate", type: "number", label: "Heart rate", short: "HR", unit: "bpm" };
const EJECT = { of: "v_eject", type: "action", label: "Eject", short: "EJECT", word: "EJECT", confirm: true };
const LOOK = {
  fits: ["number", "action"], size: [3, 2], layers: [],
  textBoxes: [
    { id: "title", name: "Title", hint: "Over the number", left: 72, top: 12, size: 11, value: "slot.label", edit: { text: true, size: [8, 16], move: 12 } },
    { id: "value", left: 6, top: 55, align: "left", size: 30, value: "known(slot.text) ? slot.text : '--'", role: "value", tone: "slot.tone" },
    { id: "tag", left: 138, top: 84, align: "right", size: 10, text: "BPM" },
  ],
};
const BINDS = { "slot.value": 72, "slot.text": "72", "slot.tone": "ok", live: true };
const layout = (W, H, cell) => ({ W, H, cell, pad: cell / 8 });
function boxes(look, slot, chosen, lay) {
  const r = E.compileLook(look, slot, {}, chosen);
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const f = E.frame(E.instance(r.widget), { binds: BINDS, layout: lay || layout(144, 96, 48), t: 0 });
  return Object.fromEntries(f.layers.filter((o) => o.box).map((o) => [o.box, o]));
}
const errorOf = (box) => {
  const r = E.compileLook({ ...LOOK, textBoxes: [{ id: "a", left: 10, top: 10, size: 12, value: "slot.label", ...box }] }, NUMBER, {});
  return r.errors ? r.errors[0].key : "";
};

test("a box is checked at load: its pixels within the reference box, its size and edit range", () => {
  assert.equal(errorOf({}), "");
  assert.equal(errorOf({ left: 145 }), "textBoxes[0].left");
  assert.equal(errorOf({ top: -1 }), "textBoxes[0].top");
  assert.equal(errorOf({ size: 2 }), "textBoxes[0].size");
  assert.equal(errorOf({ align: "middle" }), "textBoxes[0].align");
  assert.equal(errorOf({ value: "nope(" }), "textBoxes[0].value");
  assert.equal(errorOf({ value: "slot.nothing" }), "textBoxes[0].value");
  assert.equal(errorOf({ text: "HI" }), "textBoxes[0]", "text or value, not both");
  assert.equal(errorOf({ font: "Comic Sans" }), "textBoxes[0].font");
  assert.equal(errorOf({ title: "yes" }), "textBoxes[0].title");
  const layered = (b) => {
    const r = E.compileLook({ ...LOOK, textBoxes: [{ id: "a", value: "slot.label", ...b }] }, NUMBER, {});
    return r.errors ? r.errors[0].key : "";
  };
  assert.equal(layered({}), "");
  assert.equal(layered({ size: 12 }), "textBoxes[0].size", "a box the layers place has no size of its own");
  assert.equal(layered({ edit: { move: 4 } }), "textBoxes[0].edit", "nor a nudge");
  assert.equal(errorOf({ edit: { size: [14, 20] } }), "textBoxes[0].edit.size");
  assert.equal(errorOf({ edit: { move: -1 } }), "textBoxes[0].edit.move");
  assert.equal(errorOf({ edit: { colour: true } }), "textBoxes[0].edit.colour");
  assert.equal(errorOf({ tone: "nope(" }), "textBoxes[0].tone");
  const twice = E.compileLook({ ...LOOK, textBoxes: [LOOK.textBoxes[0], LOOK.textBoxes[0]] }, NUMBER, {});
  assert.equal(twice.errors[0].key, "textBoxes[1].id");
});

test("align anchors the text at the box's left and top: centre, left and right", () => {
  const b = boxes(LOOK, NUMBER);
  assert.deepEqual([b.title.a.x, b.title.a.anchor, b.title.text], [72, "middle", "Heart rate"]);
  assert.deepEqual([b.value.a.x, b.value.a.anchor, b.value.text, b.value.cls], [6, "start", "72", "r-value t-ok"]);
  assert.deepEqual([b.tag.a.x, b.tag.a.anchor, b.tag.text], [138, "end", "BPM"]);
  // Vertically centred on top: the baseline half a capital below it.
  assert.ok(Math.abs(b.value.a.y - (55 + 0.36 * 30)) < 1e-9);
});

test("the same look at 48 and 96 px cells and at double width places its boxes at the same relative points", () => {
  const at48 = boxes(LOOK, NUMBER, null, layout(144, 96, 48));
  const at96 = boxes(LOOK, NUMBER, null, layout(288, 192, 96));
  const wide = boxes(LOOK, NUMBER, null, layout(288, 96, 48));
  for (const id of ["title", "value", "tag"]) {
    assert.equal(at96[id].a.x / 288, at48[id].a.x / 144, id);
    assert.equal((at96[id].a.y - 0.36 * at96[id].a.size) / 192, (at48[id].a.y - 0.36 * at48[id].a.size) / 96, id);
    assert.equal(wide[id].a.x / 288, at48[id].a.x / 144, id);
    assert.equal(wide[id].a.y, at48[id].a.y, id);
  }
  assert.equal(at96.value.a.size, 60);
  assert.equal(wide.value.a.size, 30, "the font scales with the narrower side");
});

test("the player's choices are held to the box's edit: text, size within range, offset within move", () => {
  const b = boxes(LOOK, NUMBER, { title: { text: "Pulse", size: 99, offset: [50, -3] }, value: { text: "x", size: 40, offset: [5, 5] } });
  assert.deepEqual([b.title.text, b.title.a.size, b.title.a.x], ["Pulse", 16, 84]);
  assert.ok(Math.abs(b.title.a.y - (9 + 0.36 * 16)) < 1e-9);
  assert.deepEqual([b.value.text, b.value.a.size, b.value.a.x], ["72", 30, 6], "a box with no edit takes no choice");
  assert.equal(boxes(LOOK, NUMBER, { title: { size: 2 } }).title.a.size, 12, "a label keeps the app's floor, the label size");
});

test("a box showing a confirm-group action's name offers a text field and shows the player's text", () => {
  const [title] = E.textBoxControls(LOOK, EJECT);
  assert.deepEqual([title.id, title.text, title.size, title.move], ["title", true, [8, 16], 12]);
  assert.equal(E.textBoxControls(LOOK, NUMBER)[0].text, true);
  assert.equal(boxes(LOOK, EJECT, { title: { text: "Party" } }).title.text, "Party");
  assert.deepEqual(E.textBoxControls(LOOK, NUMBER).map((c) => c.id), ["title"], "a box without edit has no controls");
});

test("a text too wide drops its letter spacing, then breaks, then ends in a clean ellipsis with the whole text on hover", () => {
  const one = (text, W) => boxes({ ...LOOK, textBoxes: [{ id: "t", left: 72, top: 40, size: 12, text, role: "label" }] }, NUMBER, null, layout(W, 96, 48)).t;
  assert.equal(one("Heart rate", 144).cls, "r-label");
  const tight = one("Heart rate", 80);
  assert.deepEqual([tight.text, tight.cls], ["Heart rate", "r-label tb-tight"]);
  const broken = one("Heart rate", 60);
  assert.deepEqual([broken.text, broken.text2], ["Heart", "rate"]);
  const nearTop = boxes({ ...LOOK, textBoxes: [{ id: "t", left: 30, top: 8, size: 12, text: "Heart rate", role: "label" }] }, NUMBER, null, layout(60, 96, 48)).t;
  assert.ok(nearTop.text2 === undefined && nearTop.text.endsWith("…"), "no break that would leave the tile");
  const cut = one("Cardiovascular", 60);
  assert.ok(cut.text.endsWith("…") && !cut.text.endsWith(" …"), cut.text);
  assert.equal(cut.full, "Cardiovascular");
});

const fs = require("node:fs");
const path = require("node:path");
const WIDGETS = path.join(__dirname, "../../pages/widgets");
/** Every text a frame draws, at any depth (a key's words too). */
function textsOf(look, slot, chosen, lay) {
  const r = E.compileLook(look, slot, {}, chosen);
  assert.equal(r.errors, undefined, JSON.stringify(r.errors));
  const f = E.frame(E.instance(r.widget), { binds: BINDS, vals: { link: { live: true } }, layout: lay || { ...layout(144, 144, 48), label: "" }, t: 0 });
  const out = [];
  (function walk(v) {
    if (typeof v === "string") out.push(v);
    else if (Array.isArray(v)) v.forEach(walk);
    else if (v && typeof v === "object") Object.values(v).forEach(walk);
  })(f.layers);
  return out.join(" | ");
}

test("a player's look with three named text boxes offers three fields, and each edit shows in its own place", () => {
  const look = {
    fits: ["action"], size: [3, 3],
    layers: [{ type: "text", role: "'label'", x: "W / 2", y: "H - pad", size: "fsLabel", text: "box.footer" }],
    textBoxes: [
      { id: "title", name: "Title", hint: "The tile's title", title: true, left: 72, top: 12, size: 11, value: "slot.label", edit: { text: true } },
      { id: "callsign", name: "Call sign", hint: "Under the title", left: 72, top: 70, size: 16, text: "ALPHA", font: "value", edit: { text: true, size: [10, 24] } },
      { id: "footer", name: "Footer", hint: "Along the bottom edge", value: "upper(slot.short)", edit: { text: true } },
    ],
  };
  const fields = E.textBoxControls(look, EJECT);
  assert.deepEqual(fields.map((c) => [c.id, c.name, c.hint, c.placeholder]), [
    ["title", "Title", "The tile's title", "Eject"],
    ["callsign", "Call sign", "Under the title", "ALPHA"],
    ["footer", "Footer", "Along the bottom edge", ""],
  ]);
  const plain = boxes(look, EJECT);
  assert.deepEqual([plain.title.text, plain.callsign.text, plain.callsign.font], ["Eject", "ALPHA", "value"]);
  assert.match(textsOf(look, EJECT), /EJECT/, "the layers draw the footer's default");
  const chosen = { title: { text: "Bail" }, callsign: { text: "BRAVO" }, footer: { text: "Pull hard" } };
  const b = boxes(look, EJECT, chosen);
  assert.deepEqual([b.title.text, b.title.a.x, b.callsign.text, b.callsign.a.x], ["Bail", 72, "BRAVO", 72]);
  assert.ok(b.callsign.a.y > b.title.a.y, "each in its own place");
  assert.match(textsOf(look, EJECT, chosen), /Pull hard/);
  assert.doesNotMatch(textsOf(look, EJECT, chosen), /EJECT/);
  assert.equal(E.titleBox(look), "title");
});

test("a title box shows the page's own title where it gives one, a crewmate's card it reads", () => {
  const look = { fits: ["number"], size: [3, 2], layers: [], textBoxes: [{ id: "title", title: true, left: 72, top: 12, size: 11, value: "slot.label", edit: { text: true } }] };
  assert.equal(boxes(look, NUMBER, { title: { text: "Pulse" } }).title.text, "Pulse");
  assert.equal(boxes(look, NUMBER, { title: { text: "Pulse" } }, { ...layout(144, 96, 48), label: "Kai: Heart rate" }).title.text, "Kai: Heart rate");
  const two = E.compileLook({ ...look, textBoxes: [look.textBoxes[0], { ...look.textBoxes[0], id: "b" }] }, NUMBER, {});
  assert.equal(two.errors[0].key, "textBoxes[1].title", "one title box a look");
});

test("a box's value may read another box, never itself", () => {
  const look = { fits: ["action"], size: [3, 2], layers: [], textBoxes: [
    { id: "big", left: 72, top: 60, size: 20, value: "box.small", edit: { text: true } },
    { id: "small", left: 72, top: 12, size: 10, value: "slot.word", edit: { text: true } },
  ] };
  assert.deepEqual(Object.values(boxes(look, EJECT)).map((o) => o.text), ["EJECT", "EJECT"]);
  assert.deepEqual(Object.values(boxes(look, EJECT, { small: { text: "OUT" } })).map((o) => o.text), ["OUT", "OUT"]);
  assert.equal(E.textBoxControls(look, EJECT)[0].placeholder, "EJECT");
  const loop = E.compileLook({ ...look, textBoxes: [{ ...look.textBoxes[0], value: "box.big" }] }, EJECT, {});
  assert.match(loop.errors[0].reason, /needs itself/);
});

test("a widget's look child gives a look's text box defaults (text, font, size) without a copy of the look", () => {
  const over = E.withBoxDefaults(LOOK, { title: { text: "Pulse", font: "value", size: 14 }, tag: { value: "slot.unit" } });
  const b = boxes(over, NUMBER);
  assert.deepEqual([b.title.text, b.title.font, b.title.a.size, b.tag.text], ["Pulse", "value", 14, "bpm"]);
  assert.equal(LOOK.textBoxes[0].value, "slot.label", "the look itself is untouched");
  assert.equal(E.textBoxControls(over, NUMBER)[0].placeholder, "Pulse");
  assert.throws(() => E.withBoxDefaults(LOOK, { nope: { text: "x" } }), /no text box of that id/);
  assert.throws(() => E.withBoxDefaults(LOOK, { title: { left: 3 } }), /not a key/);
  assert.equal(E.compileLook(E.withBoxDefaults(LOOK, { title: { size: 30 } }), NUMBER, {}).errors[0].key, "textBoxes[0].edit.size", "a size outside the box's range");
});

const ACTION = { of: "v_atc_request", type: "action", label: "Request ATC", short: "ATC", word: "ATC" };
const CONFIRM = { of: "v_eject", type: "action", label: "Eject", short: "EJECT", word: "EJECT", confirm: true, hold: true };
/** Every shipped look an action can take: a shared look that fits an action, an action widget's own looks, and a push or key child that presses a switch's or mode's action. */
function actionLooks() {
  const files = fs.readdirSync(WIDGETS).filter((f) => f.endsWith(".json")).map((f) => [f, JSON.parse(fs.readFileSync(path.join(WIDGETS, f), "utf8"))]).filter(([, j]) => j.format === 2);
  const shared = Object.assign({}, ...files.map(([, j]) => (j.definitions && j.definitions.looks) || {}));
  const out = [];
  for (const [id, look] of Object.entries(shared)) if ((look.fits || []).includes("action")) out.push([id, look]);
  for (const [f, j] of files) {
    for (const w of j.widget ? [j.widget] : j.widgets || []) {
      for (const [name, c] of Object.entries(w.looks || {})) {
        if (name === "*" || !(w.type === "action" || c.type === "action")) continue;
        const { type, fill, ...inline } = c;
        const look = c.use ? shared[c.use] : inline;
        if (look) out.push([`${f} ${w.id} ${name}`, c.use ? E.withBoxDefaults(look, c.textBoxes) : look]);
      }
    }
  }
  return out;
}

test("on every look an action can take, each text field the pane shows changes the drawn text, on a confirm-group action and a plain one", () => {
  const looks = actionLooks();
  assert.ok(looks.length >= 20, `${looks.length} looks`);
  let fields = 0;
  for (const [id, look] of looks) {
    for (const slot of [ACTION, CONFIRM]) {
      for (const c of E.textBoxControls(look, slot).filter((x) => x.text)) {
        fields++;
        const marker = "QZX";
        assert.doesNotMatch(textsOf(look, slot), /QZX/, id);
        assert.match(textsOf(look, slot, { [c.id]: { text: marker } }), /QZX/, `${id}: ${c.id} on ${slot.of}`);
      }
    }
  }
  assert.ok(fields >= 40, `${fields} fields`);
});

test("no shipped look reads the board's label or word outside a text box", () => {
  for (const f of fs.readdirSync(WIDGETS).filter((n) => n.endsWith(".json"))) {
    const j = JSON.parse(fs.readFileSync(path.join(WIDGETS, f), "utf8"));
    if (j.format !== 2) continue;
    const text = JSON.stringify(j, (k, v) => (k === "tip" || k === "name" || k === "hint" ? undefined : v));
    assert.doesNotMatch(text, /label != ''/, f);
    assert.doesNotMatch(text.replace(/"value":"slot\.word"/g, ""), /slot\.word/, f);
  }
});

const GAUGE = { of: "ship.g_force", type: "number", label: "G-force", short: "G", unit: "g", decimals: 1, scale: [{ from: 0, to: 10, step: 2, unit: "g", tone: "" }, { from: 6, to: 10, tone: "warn" }] };
const PERCENT = { of: "ship.fuel", type: "number", label: "Fuel", short: "FUEL", unit: "%", decimals: 0, percent: true, scale: [{ from: 0, to: 100, tone: "" }] };
const LISTS = require("./shipped-catalog.js").lists;
const listSlot = (id) => {
  const l = LISTS.find((x) => x.id === id);
  return { type: "list", of: l.id, label: l.label, short: l.short, fields: Object.keys(l.fields) };
};
const SHIELDS = {
  type: "panel:shields", of: "panel:shields", label: "Shields", short: "SHLD",
  slots: {
    total: { type: "number", of: "ship.shields", label: "Shields", short: "SHLD", scale: [0, 100] },
    faces: listSlot("shields.faces"),
    countermeasures: { ...listSlot("countermeasures"), optional: true },
  },
};
const SWITCH = { of: "gear", type: "switch", label: "Landing gear", short: "GEAR", word: "GEAR", positions: [{ name: "on", label: "Deploy", settable: true }, { name: "off", label: "Retract", settable: true }] };
/** The shared gauges and shields looks, the gauges' widget children, and every child a widget inherits from definitions. */
function sharedLooks() {
  const files = fs.readdirSync(WIDGETS).filter((f) => f.endsWith(".json")).map((f) => [f, JSON.parse(fs.readFileSync(path.join(WIDGETS, f), "utf8"))]).filter(([, j]) => j.format === 2);
  const shared = Object.assign({}, ...files.map(([, j]) => (j.definitions && j.definitions.looks) || {}));
  const slotFor = (look) => (look.fits.includes("panel:shields") ? [SHIELDS] : look.needs && look.needs.percent ? [PERCENT] : [GAUGE]);
  const out = [];
  for (const [f, j] of files) {
    if (f !== "looks-gauges.json" && f !== "looks-shields.json") continue;
    for (const [id, look] of Object.entries(j.definitions.looks)) out.push([id, look, slotFor(look)]);
  }
  for (const [f, j] of files) {
    for (const w of j.widget ? [j.widget] : j.widgets || []) {
      for (const [name, c] of Object.entries(w.looks || {})) {
        if (!c.use || !/^gauge-/.test(c.use)) continue;
        out.push([`${f} ${w.id} ${name}`, E.withBoxDefaults(shared[c.use], c.textBoxes), slotFor(shared[c.use])]);
      }
    }
    for (const [name, c] of Object.entries((j.definitions && j.definitions.children) || {})) {
      out.push([`${f} children ${name}`, E.withBoxDefaults(shared[c.use], c.textBoxes), c.type === "action" ? [ACTION, CONFIRM] : [SWITCH]]);
    }
  }
  return out;
}

test("on the shared gauges, the shields looks and every inherited child, the title is a box and each text field changes the drawn text", () => {
  const looks = sharedLooks();
  assert.ok(looks.length >= 16, `${looks.length} looks`);
  let fields = 0;
  for (const [id, look, slots] of looks) {
    assert.ok(look.textBoxes.length > 0, `${id} has text boxes`);
    for (const slot of slots) {
      for (const c of E.textBoxControls(look, slot).filter((x) => x.text)) {
        fields++;
        assert.doesNotMatch(textsOf(look, slot), /QZX/, id);
        assert.match(textsOf(look, slot, { [c.id]: { text: "QZX" } }), /QZX/, `${id}: ${c.id} on ${slot.of}`);
      }
    }
  }
  assert.ok(fields >= 20, `${fields} fields`);
  const dial = looks.find(([id]) => id === "widget-g-force.json ship.g_force dial" || / dial$/.test(id) && id.startsWith("widget-g-force"));
  assert.ok(dial, "g-force's dial is the shared gauge-dial");
  assert.equal(E.textBoxControls(dial[1], GAUGE)[0].placeholder, "G-force");
});
