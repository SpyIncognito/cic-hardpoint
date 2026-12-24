// The four format 3 layers the engine tests draw: the samples, the player samples, and, for data
// the samples do not carry, the shipped actions.json's entries.
const fs = require("node:fs");
const path = require("node:path");
const E = require("../../pages/widget-engine.js");

const ROOT = path.join(__dirname, "../..");
const SAMPLES = path.join(ROOT, "tests/fixtures/format3-samples");
const read = (f) => JSON.parse(fs.readFileSync(f, "utf8"));

function widgetsIn(dir) {
  const out = {};
  if (!fs.existsSync(dir)) return out;
  for (const f of fs.readdirSync(dir).filter((n) => n.endsWith(".json")).sort()) Object.assign(out, read(path.join(dir, f)).widgets);
  return out;
}

/** The shipped catalog's entries, for ids the samples lack. */
function catalogLayer() {
  const file = read(path.join(ROOT, "pages/format3/actions.json"));
  return { actions: file.actions, data: file.data };
}

function sampleLayers() {
  const cat = catalogLayer();
  const shipped = {
    themes: { fonts: {}, themes: {} },
    actions: (() => { const a = read(path.join(SAMPLES, "actions.json")); return { actions: { ...cat.actions, ...a.actions }, data: { ...cat.data, ...a.data } }; })(),
    types: read(path.join(SAMPLES, "types.json")),
    widgets: widgetsIn(path.join(SAMPLES, "widgets")),
  };
  const player = {
    themes: read(path.join(SAMPLES, "player/themes.json")),
    actions: read(path.join(SAMPLES, "player/actions.json")),
    types: read(path.join(SAMPLES, "player/types.json")),
    widgets: widgetsIn(path.join(SAMPLES, "player/widgets")),
  };
  return { shipped, player, ...E.mergeLayers(shipped, player) };
}

module.exports = { sampleLayers, catalogLayer, widgetsIn, SAMPLES, read };
