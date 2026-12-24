"use strict";
// pages/gauges.js with the catalog's scales, as the service sends them in the widgets model
// (format2::scales): each value's scale from the shipped actions.json, the [min, max] form as min
// and max, with the unit its dial shows (a percentage's is %).
const CATALOG = require("./shipped-catalog.js");
const G = require("../../pages/gauges.js");

function catalogScales() {
  const out = {};
  for (const v of CATALOG.values) {
    if (!v.scale) continue;
    const s = Array.isArray(v.scale) ? { min: v.scale[0], max: v.scale[1] } : { ...v.scale };
    const unit = v.unit || (v.kind === "percent" || v.fractionAsPercent ? "%" : undefined);
    if (unit) s.unit = unit;
    out[v.id] = s;
  }
  return out;
}

G.setScales(catalogScales());
module.exports = G;
