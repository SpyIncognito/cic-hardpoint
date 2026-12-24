// Writes pages/widgets/push-*.json from one template, so every push file draws the same way: the
// action's own pushes as format 1 files, and the shared push looks (any action, its word from the
// slot) as format 2 looks in looks-push.json, beside the ATC widget's own square key.
// Rerun from the repo root after a change: node tools/widget-gen/push.js
const fs = require("fs");
const path = require("path");
const OUT = path.join(__dirname, "../../pages/widgets");

const SHAPES = {
  round: { w: 2, h: 2, name: "round cap", fsCap: "sm ? 13 : 19" },
  square: { w: 2, h: 2, name: "square key", fsCap: "sm ? 14 : 21" },
  wide: { w: 3, h: 2, name: "wide bar", fsCap: "sm ? 13 : 18" },
};
// place: "centre" (words on the cap) or "icon" (a mark on the cap, words under it).
const LOOKS = [
  { shape: "round", place: "centre", what: "Sends the widget's action" },
  { shape: "square", place: "centre", what: "Sends the widget's action" },
  { shape: "wide", place: "centre", what: "Sends the widget's action" },
];
// The ATC widget's own square key, with ATC's icons: it lives in widgets/atc-request.json.
const ATC_KEY = {
  shape: "square", suffix: "atc", place: "icon", k: 0.5, what: "Requests landing or launch from ATC",
  icons: [["atc", "st != 'pressed' and st != 'refused'"], ["atc-loading", "st == 'pressed'"], ["lock", "st == 'refused'"]],
};
const FILES = [
  { shape: "round", suffix: "lock", place: "icon", icon: "lock", k: 0.5, words: "LOCK ALL", action: "v_lock_all_doors", what: "Locks all doors" },
  { shape: "square", suffix: "lock", place: "icon", icon: "lock", k: 0.5, words: "LOCK ALL", action: "v_lock_all_doors", what: "Locks all doors" },
  { shape: "wide", suffix: "lock", place: "icon", icon: "lock", k: 0.58, words: "LOCK DOORS", action: "v_lock_all_doors", what: "Locks all doors" },
  { shape: "round", suffix: "ping", place: "icon", icon: "radar", k: 0.42, words: "PING", action: "v_invoke_ping", what: "Sends a radar ping" },
  { shape: "square", suffix: "ping", place: "icon", icon: "radar", k: 0.42, words: "PING", action: "v_invoke_ping", what: "Sends a radar ping" },
  { shape: "wide", suffix: "ping", place: "icon", icon: "radar", k: 0.5, words: "RADAR PING", action: "v_invoke_ping", what: "Sends a radar ping" },
];

function build(f, v2) {
  const S = SHAPES[f.shape];
  const round = f.shape === "round";
  const legend = f.place !== "centre";
  const id = `push-${f.shape}${f.suffix ? `-${f.suffix}` : ""}`;
  const text = (s) => (v2 ? "slot.word" : `label != '' ? label : '${s}'`);

  const lets = {
    sm: "textStep == 48",
    p: "sm ? 4 : 6",
    e7: "sm ? 5 : 7",
    fsLeg: "sm ? 10.5 : 13",
    edgeW: "sm ? 1.6 : 2",
    gap: "sm ? 3 : 4",
    plW: "W - 2 * p",
    plH: "H - 2 * p",
    top: "p + e7",
    ax: "p + (sm ? 6 : 8)",
    aw: "plW - 2 * (sm ? 6 : 8)",
    ah: `p + plH - e7 - ${legend ? "(fsLeg + e7)" : "0"} - top`,
  };
  if (round) Object.assign(lets, {
    R: "min(aw, ah) / 2", cx: "ax + aw / 2", cy: "top + ah / 2", wellTop: "cy - R",
    er: "R - gap", crr: "er - edgeW - 1", capW: "2 * crr", capH: "capW",
  });
  else Object.assign(lets, {
    ww: f.shape === "square" ? "min(aw, ah)" : "aw", hh: f.shape === "square" ? "min(aw, ah)" : "ah",
    wx: "ax + (aw - ww) / 2", wy: "top + (ah - hh) / 2", cx: "wx + ww / 2", cy: "wy + hh / 2", wellTop: "wy",
    ci: "gap + edgeW + 1", capW: "ww - 2 * ci", capH: "hh - 2 * ci",
  });
  Object.assign(lets, {
    nd: v2 ? "not (known(live) and live)" : "not (known(link) and link)",
    legendNd: "fsLabel * 1.1 + 9 + fsLeg * 0.75 <= p + 2 * e7 + fsLeg",
    st: "nd ? 'nd' : step == 'pressed' or step == 'sent' or step == 'refused' ? step : ''",
    // Decision G: on a switch the push latches, down while the switch is on. With a press type
    // (plan 1e) the service says which image is shown.
    ...(v2 ? { latched: "not nd and (known(slot.image) ? slot.image == 'cap-down' : known(slot.on) and slot.on)" } : {}),
    down: v2 ? "st == 'pressed' or latched" : "st == 'pressed'",
    lit: "down or st == 'sent'",
    flood: "smooth(down ? 1 : st == 'sent' ? 0.28 : 0, 0.15)",
    run: "smooth(lit ? 1 : 0, 0.08)",
    glow: "smooth(down ? 1 : st == 'sent' ? 0.7 : 0, 0.2)",
    sink: "smooth(down ? 0.96 : 1, 0.04)",
    fsCap: S.fsCap,
  });

  const shape = (inset, extra) => (round
    ? { type: "circle", cx: "cx", cy: "cy", r: inset, ...extra }
    : { type: "rect", x: `wx + ${inset}`, y: `wy + ${inset}`, w: `ww - 2 * ${inset}`, h: `hh - 2 * ${inset}`, ...extra });
  const well = round ? shape("R", { fill: "'well'" }) : shape("0", { rx: "radius * 1.4", fill: "'well'" });
  const edgeKeys = { fill: "'none'", rx: round ? undefined : "radius * 1.1" };
  if (round) delete edgeKeys.rx;
  const edge = shape(round ? "er" : "gap", {
    ...edgeKeys,
    stroke: "st == 'refused' ? 'bad' : nd ? 'faint' : 'lamp-on'",
    strokeWidth: "edgeW",
    opacity: "lit or st == 'refused' or nd ? 1 : 0.55",
    dashes: "nd ? 'dashed' : ''",
  });
  // Round: an arc from the top, as the engine's dash does not wrap past the outline's start.
  const lightKeys = { show: "glow > 0.01 and run > 0.01", fill: "'none'", stroke: "'lamp-on'", strokeWidth: "edgeW + 1", opacity: "glow" };
  const edgeFill = round
    ? { type: "arc", cx: "cx", cy: "cy", r: "er", from: -90, to: "-90 + 359.9 * run", ...lightKeys }
    : shape("gap", { rx: "radius * 1.1", ...lightKeys, dash: "run", dashOffset: 0 });
  const capRx = round ? {} : { rx: "radius * 0.8" };
  const capInset = round ? "crr" : "ci";
  const cap = [
    shape(capInset, { ...capRx, fill: "'panel-2'" }),
    shape(capInset, { ...capRx, fill: "'proud'", opacity: 0.3 }),
    shape(capInset, { ...capRx, fill: "'lamp-on'", show: "flood > 0.01", opacity: "flood * 0.75" }),
    shape(capInset, { ...capRx, fill: "'flood'", show: "flood > 0.01", opacity: "flood" }),
    round
      ? { type: "circle", cx: "cx", cy: "cy", r: "crr - 1", fill: "'none'", stroke: "'fg'", strokeWidth: 1, opacity: 0.14, dash: 0.25, dashOffset: 0.56 }
      : { type: "line", x1: "wx + ci + 3", y1: "wy + ci + 1.5", x2: "wx + ww - ci - 3", y2: "wy + ci + 1.5", stroke: "'fg'", strokeWidth: 1, opacity: 0.16 },
  ];
  if (f.place === "centre") {
    cap.push({
      type: "text", role: "'value'", text: text(f.words), x: "cx", y: "cy + fsCap * 0.36", size: "fsCap", anchor: "'middle'",
      fill: "down ? 'bg' : nd ? 'faint' : 'fg'", fit: { width: "capW - 6" },
    });
  } else {
    const icons = f.icons || [[f.icon, null]];
    for (const [name, show] of icons) {
      const L = { type: "icon", name, let: { is: `min(capW, capH) * ${f.k}` }, x: "cx - is / 2", y: "cy - is / 2", size: "is", tone: "nd ? 'unknown' : down ? 'bg' : ''" };
      if (show) L.show = show;
      cap.push(L);
    }
  }

  const layers = [
    { type: "rect", x: "p", y: "p", w: "plW", h: "plH", rx: "radius * 0.8", fill: "'metal'", stroke: "'bg'", strokeWidth: 1, opacity: "nd ? 0.55 : 1" },
    {
      type: "circle", show: "not sm", repeat: { as: "i", from: 0, to: 3, step: 1 },
      cx: "mod(i, 2) == 0 ? p + 4 : p + plW - 4", cy: "i < 2 ? p + 4 : p + plH - 4", r: 1.6, fill: "'proud'", stroke: "'bg'", strokeWidth: 0.8,
    },
    well,
    edge,
    edgeFill,
    { type: "group", x: "cx * (1 - sink)", y: "cy * (1 - sink) + (down ? 1.5 : 0)", scale: "sink", opacity: "nd ? 0.55 : 1", layers: cap },
  ];
  if (legend) {
    layers.push({
      type: "text", role: "'label'", show: "not nd or legendNd", text: text(f.words), x: "p + plW / 2", y: "nd ? H - fsLabel * 1.1 - 9 : p + plH - e7", size: "fsLeg", anchor: "'middle'",
      fill: "lit ? 'lamp-on' : nd ? 'faint' : 'fg'", fit: { width: "plW - 8" },
    });
  }
  // REFUSED is the app's own plate (top centre); the file shows the red edge only.

  const steps = { pressed: 520, sent: 1000, refused: 2200 };
  if (v2) {
    return {
      name: `Push, ${S.name}`,
      tip: `${f.what}. Push button, ${S.name}${f.place === "centre" ? ", its word on the cap" : ", its word under"}. The edge lights when pressed; red when the game refuses.`,
      fits: ["action", "switch", "mode"],
      size: [S.w, S.h],
      state: "nd ? 'nd' : ''",
      let: lets,
      layers,
      press: [{ id: "push", x: 0, y: 0, w: "W", h: "H", show: "not nd", send: { slot: "action" }, steps, tip: f.what }],
    };
  }
  const capName = f.place === "centre" ? `${f.words} on the cap` : f.icons ? `${f.words}, own icon per state` : `${f.words} under`;
  return {
    format: 1,
    id,
    version: "1.0.0",
    name: `Push, ${S.name}: ${f.words}`.slice(0, 40),
    tip: `${f.what}. Push button, ${S.name}, ${capName}. The widget's name on the board replaces the words. The edge lights when pressed; red when the game refuses.`.slice(0, 200),
    size: { w: S.w, h: S.h },
    binds: { link: { value: "app.link", as: "on" } },
    state: "nd ? 'nd' : ''",
    let: lets,
    layers,
    press: [{
      id: "push", x: 0, y: 0, w: "W", h: "H", show: "not nd",
      send: { action: f.action }, steps, tip: f.what,
    }],
  };
}

/** The Request ATC widget, with its own square key (ATC's icons) beside the shared looks. */
function atcWidget() {
  const key = build(ATC_KEY, true);
  key.name = "Push, ATC key";
  key.fits = ["action"];
  return {
    format: 2,
    widget: {
      id: "v_atc_request", name: "Request ATC", group: "Flight",
      tip: "Requests landing or launch from ATC. The game does not report the answer.",
      type: "action", data: { action: "v_atc_request" },
      default: "atc-framed",
      looks: {
        "action-button": { use: "action-button" },
        "atc-framed": { use: "atc-framed" },
        "atc-teal": { use: "atc-teal" },
        "atc-line": { use: "atc-line" },
        "push-round": { use: "push-round", press: "single" },
        "push-square": { use: "push-square", press: "single" },
        "push-square-atc": { type: "single", ...key },
        "push-wide": { use: "push-wide", press: "single" },
        "*": {},
      },
    },
  };
}

if (require.main === module) {
  for (const f of FILES) {
    const def = build(f);
    fs.writeFileSync(`${OUT}/${def.id}.json`, `${JSON.stringify(def, null, 2)}\n`);
    console.log(def.id, def.press[0].send.action);
  }

  const looks = {};
  for (const f of LOOKS) looks[`push-${f.shape}`] = build(f, true);
  fs.writeFileSync(`${OUT}/looks-push.json`, `${JSON.stringify({ format: 2, definitions: { looks } }, null, 2)}\n`);
  fs.writeFileSync(`${OUT}/widget-atc-request.json`, `${JSON.stringify(atcWidget(), null, 2)}\n`);
  console.log("looks-push", Object.keys(looks).join(" "), "and widget-atc-request");
}
