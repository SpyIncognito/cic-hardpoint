// Writes pages/widgets/body-xray.json.
// Rerun from the repo root after a change: node tools/widget-gen/body.js
const fs = require("fs");
const path = require("path");
const OUT = path.join(__dirname, "../../pages/widgets/body-xray.json");

const figure = (small) => {
  const sfx = small ? "-small" : "";
  const box = { x: "fx", y: "fy", w: "fw", h: "fh" };
  return {
    type: "group", show: small ? "smallImg" : "not smallImg",
    layers: [
      { type: "group", mask: { image: `skin${sfx}`, ...box }, layers: [
        { type: "rect", ...box, fill: "fig" },
        { type: "rect", show: "scanOn", repeat: { as: "i", from: 0, to: 5, step: 1 },
          x: "fx", y: "scanY + i * scanH / 6", w: "fw", h: "scanH / 6 + 0.5", fill: "fig",
          opacity: "curve(scanFade, (i + 0.5) / 6)" },
      ] },
      { type: "group", opacity: "bonesOp", mask: { image: `bones${sfx}`, ...box }, layers: [
        { type: "rect", ...box, fill: "'fg'" },
        { type: "rect", ...box, fill: "fig", opacity: 0.22 },
      ] },
      { type: "group", show: "beatOn", layers: [
        { type: "circle", cx: "hx", cy: "hy", r: "hr0 * 4 * beatR", fill: "fig", opacity: "0.22 * beatO" },
        { type: "circle", cx: "hx", cy: "hy", r: "hr0 * 2.4 * beatR", fill: "fig", opacity: "0.45 * beatO" },
        { type: "circle", cx: "hx", cy: "hy", r: "hr0 * 1.3 * beatR", fill: "fig", opacity: "0.95 * beatO", filter: "'glow'" },
      ] },
    ],
  };
};

const toneFill = (t) => `known(${t}) ? (${t} == 'bad' ? 'bad' : ${t} == 'warn' ? 'low' : 'value') : 'faint'`;
const row = (i, icon, label, text, tone) => [
  { type: "icon", name: icon, x: "rx0", y: `rowY${i}`, size: "iconS", opacity: 0.6 },
  { type: "text", role: "'label'", text: `'${label}'`, x: "rx0 + iconS + 5", y: `rowY${i} + iconS * 0.72`, size: "fsL" },
  { type: "text", role: "'value'", text, fill: toneFill(tone),
    x: "rx0", y: `rowY${i} + iconS + 6 + fsV * 0.8`, size: "fsV", fit: { width: "W - pad - rx0" } },
];

const w = {
  format: 1,
  id: "body-xray",
  version: "1.0.0",
  name: "Body x-ray",
  tip: "Overall health on an x-ray figure, with heart rate and body temperature. The figure takes the health colour; the heart point beats at the reported rate.",
  size: { w: 6, h: 8 },
  images: { skin: "body-skin.webp", bones: "body-bones.webp", "skin-small": "body-skin-small.webp", "bones-small": "body-bones-small.webp" },
  binds: {
    hpFrac: { value: "actor.health", as: "fraction" },
    hpTone: { value: "actor.health", as: "tone" },
    hp: { value: "actor.health" },
    bpm: { value: "actor.heart_rate" },
    hrTone: { value: "actor.heart_rate", as: "tone" },
    tTone: { value: "actor.body_temperature", as: "tone" },
    temp: { value: "actor.body_temperature" },
    life: { value: "actor.life", as: "text" },
  },
  tables: { scanFade: [[0, 0], [0.85, 1], [1, 0]] },
  let: {
    big: "textStep == 72",
    small: "W < 3 * cell",
    downed: "known(life) and life == 'DOWNED'",
    dead: "known(life) and life == 'DEAD'",
    out: "downed or dead",
    band: "out ? 'out' : not known(hpTone) ? 'nd' : hpTone",
    fig: "out or band == 'bad' ? 'bad' : band == 'warn' ? 'low' : band == 'nd' ? 'faint' : 'lamp-on'",
    fsL: "big ? 12 : 10",
    fsV: "W >= 6 * cell - 16 ? (big ? 26 : 19) : W >= 4 * cell - 16 ? (big ? 20 : 14) : (big ? 18 : 13)",
    top: "pad + fsLabel * 1.45 + 6",
    bottom: "H - pad",
    rowsW: "small ? 0 : max(fsV * 4.2, 60)",
    pw: "W - 2 * pad - rowsW - (small ? 0 : 8)",
    ph: "bottom - top - (small ? fsV + 6 : 0)",
    barH: "big ? 4 : 3",
    barGap: "big ? 6 : 4",
    roomH: "ph - barH - 2 * barGap - 4",
    fh: "min(roomH, (pw - 6) * 1000 / 580)",
    fw: "fh * 0.58",
    fcx: "pad + pw / 2",
    fx: "fcx - fw / 2",
    fy: "top + 3 + (roomH - fh) / 2",
    smallImg: "fh < 160",
    live: "not out and band != 'nd'",
    figOp: "dead ? 0.32 : downed ? 0.5 : band == 'nd' ? 0.55 : band == 'bad' ? 0.81 + 0.19 * cos(phase(1 / 1.2) * 360) : 1",
    bonesOp: "band == 'nd' ? 0.3 : 1",
    scanOn: "live",
    scanH: "max(8, fh * 0.06)",
    scanY: "fy - 12 + (fh + 12) * phase(1 / 3.6)",
    beatOn: "live and known(bpm) and bpm > 0",
    beatP: "phase(clamp(bpm, 20, 240) / 60)",
    beatK: "beatP < 0.12 ? beatP / 0.12 : beatP < 0.7 ? 1 - (beatP - 0.12) / 0.58 : 0",
    beatR: "1 + 0.5 * beatK",
    beatO: "0.55 + 0.45 * beatK",
    hx: "fx + fw * 0.536",
    hy: "fy + fh * 0.274",
    hr0: "max(1.4, fh * 0.009)",
    bx: "pad + barGap",
    bw: "pw - 2 * barGap",
    by: "top + ph - barGap - barH",
    hatched: "band == 'warn' or band == 'bad' or out",
    cs: "big ? 16 : 12",
    tagW: "fsL * 6.8",
    tagY: "top + ph * 0.42",
    rx0: "W - pad - rowsW + 4",
    rh: "(bottom - top) / 3",
    iconS: "big ? 18 : 13",
    rowOff: "max(0, rh - fsL - fsV - iconS - 14) / 2",
    rowY0: "top + rowOff",
    rowY1: "top + rh + rowOff",
    rowY2: "top + 2 * rh + rowOff",
    anyData: "known(hpTone) or known(bpm) or known(temp) or known(life)",
  },
  layers: [
    { type: "text", role: "'title'", text: "titlePre + (label != '' ? label : 'Body')", x: "pad + 7", y: "pad + fsLabel * 0.82", size: "fsLabel", fit: { width: "W - 2 * pad - 7" } },
    { type: "line", x1: "pad", x2: "W - pad", y1: "pad + fsLabel * 1.45", y2: "pad + fsLabel * 1.45", stroke: "'lamp-on'", strokeWidth: 1, opacity: 0.22 },
    { type: "rect", x: "pad", y: "top", w: "pw", h: "ph", rx: "big ? 3.6 : 2.4", fill: "'none'", stroke: "fig", strokeWidth: 1, opacity: 0.22 },
    { type: "line", repeat: { as: "j", from: 0, to: "floor((ph - 3) / 6)", step: 1 }, x1: "pad + 1.5", x2: "pad + pw - 1", y1: "top + 3 + j * 6", y2: "top + 3 + j * 6",
      stroke: "fig", strokeWidth: 1.4, dashes: "'dashed'", opacity: 0.15 },
    { type: "circle", repeat: { as: "k", from: 1, to: 8, step: 1 }, cx: "fcx", cy: "fy + fh * 0.47", r: "fh * 0.55 * k / 8", fill: "fig", opacity: 0.022 },
    { type: "group", x: "fcx", y: "fy + fh * 0.985", scale: "fw * 0.32 / 100", layers: [
      { type: "path", d: "M-100 0A100 8.6 0 1 0 100 0A100 8.6 0 1 0 -100 0Z", fill: "'none'", stroke: "fig", strokeWidth: "100 / (fw * 0.32)", opacity: 0.45 },
    ] },
    { type: "group", opacity: "figOp", layers: [figure(false), figure(true)] },
    { type: "rect", show: "band != 'nd'", x: "bx", y: "by", w: "bw", h: "barH", fill: "fig", opacity: 0.16 },
    { type: "rect", show: "known(hpFrac)", x: "bx", y: "by", w: "bw * clamp(hpFrac, 0.02, 1)", h: "barH", fill: "hatched ? 'hatch:' + fig : fig" },
    { type: "group", show: "not out and (band == 'warn' or band == 'bad')", x: "pad + pw - cs - 4", y: "top + 4", scale: "cs / 24", layers: [
      { type: "path", d: "M12 3L22 21H2Z", fill: "band == 'bad' ? fig : 'none'", stroke: "fig", strokeWidth: 2.2 },
      { type: "path", d: "M12 10V15", stroke: "band == 'bad' ? 'bg' : fig", strokeWidth: 2.2 },
      { type: "circle", cx: 12, cy: 18, r: 1.1, fill: "band == 'bad' ? 'bg' : fig" },
    ] },
    { type: "group", show: "out", layers: [
      { type: "rect", x: "fcx - tagW / 2", y: "tagY - fsL", w: "tagW", h: "fsL * 1.7", rx: 2, fill: "'bg'", stroke: "fig", strokeWidth: 1 },
      { type: "text", role: "'label'", text: "dead ? 'DEAD' : 'DOWNED'", x: "fcx", y: "tagY + fsL * 0.45", anchor: "'middle'", size: "fsL", fill: "fig" },
    ] },
    { type: "text", show: "small and anyData", role: "'value'", text: "known(hp) ? fmt(hp, 0) + ' %' : '--'", x: "W / 2", y: "bottom - 2", anchor: "'middle'", size: "fsV",
      fill: toneFill("hpTone") },
    { type: "group", show: "not small", layers: [
      ...row(0, "health", "HP", "known(hp) ? fmt(hp, 0) + ' %' : '--'", "hpTone"),
      ...row(1, "heart-rate", "HR", "known(bpm) ? fmt(bpm, 0) + ' BPM' : '--'", "hrTone"),
      ...row(2, "body-temp", "Body T", "known(temp) ? fmt(temp, 1) + ' °C' : '--'", "tTone"),
      { type: "line", x1: "rx0", x2: "W - pad", y1: "top + rh - 3", y2: "top + rh - 3", stroke: "'line'", strokeWidth: 1, opacity: 0.6 },
      { type: "line", x1: "rx0", x2: "W - pad", y1: "top + 2 * rh - 3", y2: "top + 2 * rh - 3", stroke: "'line'", strokeWidth: 1, opacity: 0.6 },
    ] },
  ],
};
fs.writeFileSync(OUT, JSON.stringify(w, null, 2) + "\n");
console.log("wrote", OUT);
