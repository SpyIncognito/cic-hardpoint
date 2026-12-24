// The built-in body x-ray widget file: states per health band and life, no data, sizes, its masks.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
global.HP_GAUGES = require("./catalog-scales.js");
const E = require("../../pages/widget-engine.js");

const FILE = require("./widget-file.js").widgetFile("body-xray");
const RAW = JSON.parse(fs.readFileSync(FILE, "utf8"));
const FS = { 72: { label: 12, small: 14, value: 20, big: 32 }, 48: { label: 11, small: 12, value: 15, big: 22 } };
const layout = (w, h, cell = 72) => ({ W: w * cell - 8, H: h * cell - 8, cell, pad: cell === 48 ? 6 : 9, fs: FS[cell], mono: false, label: "" });

const vals = (hp, bpm, temp, life) => {
  const v = {};
  if (hp !== undefined) v["actor.health"] = { text: `${hp} %`, tone: "ok", fraction: hp / 100 };
  if (bpm !== undefined) v["actor.heart_rate"] = { text: `${bpm} bpm`, tone: "ok" };
  if (temp !== undefined) v["actor.body_temperature"] = { text: `${temp} °C`, tone: "ok" };
  if (life !== undefined) v["actor.life"] = { text: life, tone: "ok" };
  return { values: v };
};

function draw(v, lay = layout(4, 4), t = 10) {
  const c = E.compile(JSON.parse(JSON.stringify(RAW)));
  assert.equal(c.errors, undefined);
  return E.frame(E.instance(c.widget), { vals: v, layout: lay, t });
}

/** Pairs each file layer with its frame output, depth first. */
function pairs(raw, out, list = []) {
  raw.forEach((L, i) => {
    const o = out[i];
    list.push([L, o]);
    if (L.layers && o && o.kids) pairs(L.layers, o.kids, list);
  });
  return list;
}
const find = (f, test) => pairs(RAW.layers, f.layers).filter(([L]) => test(L)).map(([, o]) => o);
const one = (f, test) => { const all = find(f, test); assert.equal(all.length, 1); return all[0]; };
const drawn = (o) => Boolean(o && o.on);
const texts = (f) => pairs(RAW.layers, f.layers).filter(([L, o]) => L.type === "text" && drawn(o)).map(([, o]) => o.text);

const skinFill = (f) => one(f, (L) => L.type === "group" && L.mask && L.mask.image === "skin").kids[0].paint.fill;
const caution = (f) => one(f, (L) => L.type === "group" && /band == 'warn'/.test(L.show || "") && L.layers[0].type === "path");
const bar = (f) => one(f, (L) => L.type === "rect" && L.show === "known(hpFrac)");
const tag = (f) => one(f, (L) => L.type === "group" && L.show === "out");
const heart = (f) => find(f, (L) => L.type === "group" && L.show === "beatOn");

test("body: compiles, and its masks name the right pictures", () => {
  assert.equal(RAW.id, "body-xray");
  assert.deepEqual(RAW.images, { skin: "body-skin.webp", bones: "body-bones.webp", "skin-small": "body-skin-small.webp", "bones-small": "body-bones-small.webp" });
  for (const file of Object.values(RAW.images)) assert.ok(fs.existsSync(path.join(__dirname, "../../pages/widgets/images", file)), file);
  const walk = (ls) => ls.flatMap((L) => [L, ...(L.layers ? walk(L.layers) : [])]);
  const masks = walk(RAW.layers).filter((L) => L.mask).map((L) => L.mask.image).sort();
  assert.deepEqual(masks, ["bones", "bones-small", "skin", "skin-small"]);
  assert.equal(draw(vals(100, 72, 36.8, "UP")).state, "");
});

test("body: healthy is the theme's on colour, a solid bar, no caution mark", () => {
  const f = draw(vals(100, 72, 36.8, "UP"));
  assert.equal(skinFill(f), "lamp-on");
  assert.equal(bar(f).paint.fill, "lamp-on");
  assert.equal(drawn(caution(f)), false);
  assert.equal(drawn(tag(f)), false);
  assert.ok(texts(f).includes("100 %") && texts(f).includes("72 BPM") && texts(f).includes("36.8 °C"));
  assert.equal(skinFill(draw(vals(50, 72, 36.8, "UP"))), "lamp-on");
});

test("body: low (25 to 50) is the low colour, an outline caution mark and a hatched bar", () => {
  for (const hp of [38, 25]) {
    const f = draw(vals(hp, 124, 37.9, "UP"));
    assert.equal(skinFill(f), "low");
    assert.equal(bar(f).paint.fill, "hatch:low");
    const c = caution(f);
    assert.ok(drawn(c));
    assert.equal(c.kids[0].paint.fill, "none");
  }
});

test("body: critical (under 25) is red, a solid caution mark, a hatched bar, the figure dimming", () => {
  const f = draw(vals(14, 158, 39.3, "UP"));
  assert.equal(skinFill(f), "bad");
  assert.equal(bar(f).paint.fill, "hatch:bad");
  const c = caution(f);
  assert.equal(c.kids[0].paint.fill, "bad");
  assert.equal(c.kids[1].paint.stroke, "bg");
  const c2 = E.compile(JSON.parse(JSON.stringify(RAW)));
  const inst = E.instance(c2.widget);
  const fig = (t) => one(E.frame(inst, { vals: vals(14, 158, 39.3, "UP"), layout: layout(4, 4), t }), (L) => L.opacity === "figOp").a.opacity;
  const seen = [0, 0.3, 0.6, 0.9].map((dt) => fig(10 + dt));
  assert.ok(Math.max(...seen) - Math.min(...seen) > 0.2, seen.join());
  assert.ok(Math.min(...seen) >= 0.6);
});

test("body: DOWNED and DEAD come from actor.life, with a tag, no beat, health as reported", () => {
  for (const [life, word] of [["DOWNED", "DOWNED"], ["DEAD", "DEAD"]]) {
    const f = draw(vals(6, 41, 35.2, life));
    assert.equal(skinFill(f), "bad");
    assert.ok(drawn(tag(f)));
    assert.equal(tag(f).kids[1].text, word);
    assert.equal(drawn(caution(f)), false);
    assert.ok(heart(f).every((o) => !drawn(o)));
    assert.ok(texts(f).includes("6 %"));
    assert.equal(bar(f).paint.fill, "hatch:bad");
  }
  assert.equal(drawn(tag(draw(vals(100, 72, 36.8, "RESPAWNED")))), false);
});

test("body: no data when every bind is missing; a missing rate only stops the beat", () => {
  assert.equal(draw({ values: {} }).state, "nd");
  assert.equal(draw(undefined).state, "nd");
  const f = draw(vals(80, undefined, 36.8, "UP"));
  assert.equal(f.state, "");
  assert.deepEqual(f.missing.sort(), ["bpm", "hrTone"]);
  assert.ok(heart(f).every((o) => !drawn(o)));
  assert.ok(texts(f).includes("--"));
});

test("body: the heart beats faster at a higher rate", () => {
  const c = E.compile(JSON.parse(JSON.stringify(RAW)));
  const peaks = (bpm) => {
    const inst = E.instance(c.widget);
    let n = 0, prev = 0, rising = false;
    for (let k = 0; k <= 600; k++) {
      const h = heart(E.frame(inst, { vals: vals(100, bpm, 36.8, "UP"), layout: layout(4, 4), t: k / 60 })).find(drawn);
      const r = h.kids[0].a.r;
      if (rising && r < prev) n++;
      rising = r > prev;
      prev = r;
    }
    return n;
  };
  const slow = peaks(60), fast = peaks(150);
  assert.ok(slow >= 9 && slow <= 11, `60 bpm over 10 s: ${slow}`);
  assert.ok(fast >= 24 && fast <= 26, `150 bpm over 10 s: ${fast}`);
});

test("body: sizes; 2x3 shows the figure and HP only; small figures use the small pictures", () => {
  const big = (f) => one(f, (L) => L.show === "not smallImg");
  const small = (f) => one(f, (L) => L.show === "smallImg");
  const rows = (f) => one(f, (L) => L.show === "not small");
  for (const cell of [72, 48]) {
    const f68 = draw(vals(100, 72, 36.8, "UP"), layout(6, 8, cell));
    assert.ok(drawn(rows(f68)) && drawn(big(f68)) && !drawn(small(f68)), `6x8 at ${cell}`);
    const f44 = draw(vals(100, 72, 36.8, "UP"), layout(4, 4, cell));
    assert.ok(drawn(rows(f44)), `4x4 at ${cell}`);
    assert.equal(texts(f44).filter((t) => /%|BPM|°C/.test(t)).length, 3);
    const f23 = draw(vals(100, 72, 36.8, "UP"), layout(2, 3, cell));
    assert.equal(drawn(rows(f23)), false);
    assert.ok(drawn(small(f23)) && !drawn(big(f23)), `2x3 at ${cell}`);
    assert.deepEqual(texts(f23).filter((t) => /%|BPM|°C/.test(t)), ["100 %"]);
  }
  assert.ok(drawn(small(draw(vals(100, 72, 36.8, "UP"), layout(4, 4, 48)))));
});
