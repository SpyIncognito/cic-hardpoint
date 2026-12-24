"use strict";
// Rerun from the repo root after a change: node tools/widget-gen/pips.js
// Writes pages/widgets/pip-stack.json: the power columns, each system's key lit while it is on.
// The game sends each system on or off, never its pips, so the pips stay empty, as in the library look.
const fs = require("fs");
const path = require("path");
const OUT = path.join(__dirname, "../../pages/widgets/pip-stack.json");

// [name, value id, toggle id where the game can set it]
const POWER = [["PLNT", "power.powerplants"], ["THR", "power.engines", "power.thrusters"], ["WPN", "power.weapons", "power.weapons"],
  ["COOL", "power.coolers"], ["LIFE", "power.life_support"], ["GRAV", "power.gravity_generators"], ["RADR", "power.sensors"],
  ["SHLD", "power.shield_generators", "power.shields"], ["EMIT", "power.shield_emitters"]];
const PIPS = 4;
const n = POWER.length;

const binds = {};
const lets = {
  gap: "cell <= 48 ? 3 : 6",
  top: "pad + fsLabel + 6 + 2",
  cw: `floor((W - 2 * pad - gap * ${n - 1}) / ${n})`,
  nameH: "fsLabel + 4",
  keyH: "cell <= 48 ? 30 : 38",
  foot: "state == 'nd' ? fsLabel + 6 : 0",
  adjH: "max(14, min(keyH * 0.6, 24))",
  colTop: "top + nameH + adjH + 6",
  colBottom: "H - pad - foot - keyH - 6 - adjH - 6",
  ph: `(colBottom - colTop) / ${PIPS}`,
  keyY: "H - pad - foot - keyH",
};
const known = [];
const layers = [
  { type: "text", role: "'title'", x: "pad", y: "pad + fsLabel", size: "fsLabel", text: "titlePre + (label != '' ? label : 'Power')", fit: { width: "W / 2" } },
  { type: "text", role: "'label'", anchor: "'end'", x: "W - pad - 2", y: "pad - 2 + fsLabel", line: 1.15, size: "fsLabel", text: "'OUTPUT -- · PIPS NOT SENT'" },
];
const press = [];

POWER.forEach(([name, valueId, toggleId], i) => {
  binds[`v${i}`] = { value: valueId, as: "on" };
  if (toggleId) binds[`t${i}`] = { mode: toggleId, as: "position" };
  // The toggle's position where the game sends it, else the value, as the library look reads them.
  lets[`on${i}`] = toggleId ? `known(t${i}) ? t${i} == 'on' : known(v${i}) ? v${i} : missing` : `known(v${i}) ? v${i} : missing`;
  lets[`left${i}`] = `pad + ${i} * (cw + gap)`;
  known.push(`known(on${i})`);
  const left = `left${i}`;
  const m = `known(on${i}) ? (on${i} ? 'on' : 'off') : missing`;
  const key = (extra) => ({ type: "key", x: left, y: "keyY", w: "cw", h: "keyH", meaning: m, icon: "power", wordsWhenSmall: "hide", ...extra });
  const keys = [];
  if (toggleId) {
    const isOn = `known(on${i}) and on${i}`;
    keys.push(key({ show: `not (${isOn})`, press: `on${i}` }), key({ show: isOn, press: `off${i}` }));
    for (const [id, position, show] of [[`on${i}`, "on", `not (${isOn})`], [`off${i}`, "off", isOn]]) {
      press.push({ id, show, x: left, y: "keyY", w: "cw", h: "keyH", send: { state: toggleId, position },
        until: position === "on" ? `known(t${i}) and t${i} == 'on'` : `known(t${i}) and t${i} == 'off'`, wait: 3 });
    }
  } else {
    keys.push(key({}));
  }
  layers.push({
    type: "group",
    layers: [
      { type: "text", role: "'label'", anchor: "'middle'", x: `${left} + cw / 2`, y: "top + fsLabel", size: "fsLabel", text: `'${name}'` },
      { type: "rect", x: `${left} + 2`, y: "top + nameH + 2", w: "cw - 4", h: "adjH", rx: "radius", fill: "'none'", stroke: "'line'", strokeWidth: 1 },
      { type: "rect", x: `${left} + 2`, y: "colBottom + 6", w: "cw - 4", h: "adjH", rx: "radius", fill: "'none'", stroke: "'line'", strokeWidth: 1 },
      { type: "text", role: "'label'", fill: "'faint'", anchor: "'middle'", x: `${left} + cw / 2`, y: "top + nameH + 2 + adjH / 2 + fsLabel * 0.36", size: "fsLabel", text: "'+'" },
      { type: "text", role: "'label'", fill: "'faint'", anchor: "'middle'", x: `${left} + cw / 2`, y: "colBottom + 6 + adjH / 2 + fsLabel * 0.36", size: "fsLabel", text: "'-'" },
      { type: "rect", repeat: { as: "j", from: 0, to: PIPS - 1, step: 1 }, x: `${left} + cw * 0.2`, y: "colBottom - (j + 1) * ph + 2", w: "cw * 0.6", h: "ph - 4",
        fill: "'none'", stroke: "'line'", strokeWidth: 1 },
      ...keys,
    ],
  });
});

const def = {
  format: 1,
  id: "pip-stack",
  version: "1.0.0",
  name: "Power",
  tip: "Each power system's key, lit while it is on; thrusters, weapons and shields switch on or off from their keys. The game does not send pips or output.",
  size: { w: 9, h: 5 },
  binds,
  state: `${known.join(" or ")} ? '' : 'nd'`,
  let: lets,
  layers,
  press,
};
fs.writeFileSync(OUT, `${JSON.stringify(def, null, 2)}\n`);
