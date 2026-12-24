// Writes the rocker widget files from one description each, so every rocker shares one look, and
// the shared format 2 rocker (looks-rocker.json), which reads its sides from the slot's positions
// and has a centre when its `centre` option is set.
// Rerun from the repo root after a change: node tools/widget-gen/rocker.js
const fs = require("node:fs");
const path = require("node:path");
const OUT = process.argv[2] || path.join(__dirname, "../../pages/widgets");

const MODE = (state, position) => ({ state, position });
const OP_SHORT = { QUANTUM: "QTM", QUANTUM_NAVIGATION: "QTM", FLIGHT: "FLT", COMBAT: "GUN", MISSILE: "MSL", SCANNING: "SCAN" };

// The shared rocker: side a is the first position shown, side b the second.
const SLOT_ROCKER = {
  id: "rocker", slot: true, name: "Rocker", size: [2, 2], orientation: "horizontal",
  tip: "Two positions as the game reports them; each side sets its own. Set a centre and it names any other position the game reports; the centre sets nothing.",
  a: { word: "wA", pos: "aN" }, c: { empty: true }, b: { word: "wB", pos: "bN" },
};
const FILES = [
  {
    id: "rocker-qtm-flt", name: "QTM/FLT rocker", title: "Operator", size: [2, 3], orientation: "vertical",
    tip: "Operator mode, quantum or flight. Each side sets its own mode. In any other mode the paddle sits level and the status names it.",
    mode: "operator_mode", names: { qtm: "QTM", flt: "FLT", gun: "GUN" }, short: OP_SHORT,
    a: { word: "QTM", pos: "qtm" }, b: { word: "FLT", pos: "flt" },
  },
  {
    id: "rocker-gun-msl", name: "GUN/MSL rocker", title: "Weapons", size: [2, 3], orientation: "vertical",
    tip: "Guns or missiles. GUN sets guns mode. MSL is read only: it lights when the game reports missile mode, and the game has no set action for it.",
    mode: "operator_mode", names: { qtm: "QTM", flt: "FLT", gun: "GUN" }, short: OP_SHORT,
    a: { word: "GUN", pos: "gun" }, b: { word: "MSL", raw: "MISSILE", readOnly: true },
  },
  {
    id: "rocker-qtm-scan-flt", name: "QTM/SCAN/FLT rocker", title: "Operator", size: [2, 3], orientation: "vertical",
    tip: "Operator mode in three positions: quantum, scan in the centre, flight. Each sets its own mode. In any other mode the paddle sits level and the status names it.",
    mode: "operator_mode", names: { qtm: "QTM", flt: "FLT", gun: "GUN", scan: "SCAN" }, short: OP_SHORT,
    a: { word: "QTM", pos: "qtm" }, c: { word: "SCAN", pos: "scan", raw: "SCANNING" }, b: { word: "FLT", pos: "flt" },
  },
  {
    id: "rocker-gun-centre-msl", name: "GUN/centre/MSL rocker", title: "Weapons", size: [2, 3], orientation: "vertical",
    tip: "Guns or missiles with an empty centre that names any other mode the game reports. GUN sets guns mode; MSL is read only; the centre sets nothing.",
    mode: "operator_mode", names: { qtm: "QTM", flt: "FLT", gun: "GUN" }, short: OP_SHORT,
    a: { word: "GUN", pos: "gun" }, c: { empty: true }, b: { word: "MSL", raw: "MISSILE", readOnly: true },
  },
  {
    id: "rocker-thrusters", name: "Thrusters rocker", title: "Thrusters", size: [2, 2], orientation: "vertical",
    tip: "Thruster power. The window lights while the game reports on. Press the window side for on, the icon side for off.",
    onoff: { mode: "power.thrusters", icon: "power" },
  },
  {
    id: "rocker-shields", name: "Shields rocker", title: "Shields", size: [2, 2], orientation: "vertical",
    tip: "Shield power. The window lights while the game reports on. Press the window side for on, the icon side for off.",
    onoff: { mode: "power.shields", icon: "shields" },
  },
];

const q = (s) => `'${s}'`;

function build(f) {
  const slot = Boolean(f.slot);
  const three = Boolean(f.c);
  const word = (sd) => (slot ? sd.word : q(sd.word));
  const onoff = Boolean(f.onoff);
  const sides = three ? ["a", "c", "b"] : ["a", "b"];
  const words = sides.map((s) => (f[s] && f[s].word) || "");
  const chars = onoff ? 0 : slot ? 4 : Math.max(...words.map((w) => w.length));
  const roB = !onoff && f.b.readOnly;
  const n = three ? 3 : 2;
  const press = {};
  if (onoff) { press.a = "on"; press.b = "off"; }
  else for (const s of sides) if (f[s].pos && !f[s].readOnly) press[s] = f[s].pos;

  const binds = {};
  const tables = {
    proud: [[0, 0.3], [0.6, 0.14], [1, -0.76]],
    proudb: [[0, -0.76], [0.4, 0.14], [1, 0.3]],
    level: [[0, 0.14], [1, -0.76]],
    lit: [[0, 0.26], [1, 0.117]],
    litb: [[0, 0.117], [1, 0.26]],
  };
  const lets = {};
  if (onoff) {
    // A toggle as a mode of two positions: the service owns its set actions and whether the ship has it.
    binds.pos = { mode: f.onoff.mode, as: "position" };
    lets.on = "known(pos) ? pos == 'on' : missing";
    tables.press = [[0, -0.76], [1, -0.88]];
    tables.pressb = [[0, -0.88], [1, -0.76]];
    Object.assign(lets, {
      side: "known(on) ? (on ? 'a' : 'b') : ''",
      wt: "waiting == 'on' ? 'a' : waiting == 'off' ? 'b' : ''",
      ls: "not known(on) ? 'nd' : wt != '' ? 'w' + wt : side",
      status: "ls == 'nd' ? 'No data' : wt != '' ? 'To ' + (wt == 'a' ? 'ON' : 'OFF') + (sm ? '' : ', waiting') : (sm ? 'Game ' : 'Game: ') + (on ? 'ON' : 'OFF')",
    });
  } else if (slot) {
    // What a fixed rocker knows from its file, the shared one reads from the slot's positions.
    Object.assign(lets, {
      three: "centre != ''",
      aN: "at(slot.positions, 0, 'name')",
      bN: "at(slot.positions, 1, 'name')",
      wA: "upper(at(slot.positions, 0, 'label'))",
      wB: "upper(at(slot.positions, 1, 'label'))",
      aSet: "at(slot.positions, 0, 'settable') == true",
      bSet: "at(slot.positions, 1, 'settable') == true",
      p: "known(slot.value) ? slot.value : ''",
      r: "known(slot.raw) ? slot.raw : ''",
      // A press type (plan 1e) always has a state to show, the null state included.
      rep: "known(slot.press) or known(slot.value) or known(slot.raw)",
      side: "p != '' and p == aN ? 'a' : p != '' and p == bN ? 'b' : ''",
      wt: "waiting != '' and waiting == 'p_' + aN ? 'a' : waiting != '' and waiting == 'p_' + bN ? 'b' : ''",
      spooling: "known(slot.spooled) and not slot.spooled",
      ls: "not rep ? 'nd' : wt != '' ? 'w' + wt : spooling and side != '' ? 'w' + side : side != '' ? side : 'n'",
      game: "known(slot.press) ? (side == 'a' ? wA : side == 'b' ? wB : r) : p != '' ? upper(p) : r",
      toName: "wt == 'a' ? wA : wt == 'b' ? wB : ''",
      status: "ls == 'nd' ? 'No data' : wt != '' ? 'To ' + toName + (sm ? '' : ', waiting') : (sm ? 'Game ' : 'Game: ') + game",
    });
  } else {
    binds.pos = { mode: f.mode, as: "position" };
    binds.raw = { mode: f.mode, as: "raw" };
    if (f.spooled) binds.spooled = { mode: f.mode, as: "spooled" };
    tables.names = f.names;
    if (f.short) tables.short = f.short;
    const sideOf = sides.filter((s) => f[s].pos || f[s].raw).map((s) => {
      const c = [f[s].pos && !f[s].readOnly ? `p == ${q(f[s].pos)}` : "", f[s].raw ? `r == ${q(f[s].raw)}` : ""].filter(Boolean).join(" or ");
      return `${c} ? ${q(s)} : `;
    }).join("");
    const waitOf = Object.entries(press).map(([s, id]) => `waiting == ${q(id)} ? ${q(s)} : `).join("");
    const toOf = Object.keys(press).map((s) => `wt == ${q(s)} ? ${q(f[s].word)} : `).join("");
    Object.assign(lets, {
      p: "known(pos) ? pos : ''",
      r: "known(raw) ? raw : ''",
      rep: "known(pos) or known(raw)",
      side: `${sideOf}''`,
      wt: `${waitOf}''`,
      spooling: f.spooled ? "known(spooled) and not spooled" : "false",
      ls: "not rep ? 'nd' : wt != '' ? 'w' + wt : spooling and side != '' ? 'w' + side : side != '' ? side : 'n'",
      game: f.short ? "p != '' ? pick(names, p, p) : pick(short, r, r)" : "p != '' ? pick(names, p, p) : r",
      toName: `${toOf}''`,
      status: "ls == 'nd' ? 'No data' : wt != '' ? 'To ' + toName + (sm ? '' : ', waiting') : (sm ? 'Game ' : 'Game: ') + game",
    });
  }
  Object.assign(lets, {
    iw: "W",
    ih: "H",
    sm: "textStep == 48",
    hz: "not vertical",
    ttlH: "fsLabel * 1.45 + 1",
    fsSt: "max(10, cell * 0.15)",
    bdW: "iw - 2 * pad",
    bdH: "ih - ttlH - fsSt - 2 - 3 * pad + 1",
    bdY: "2 * pad + ttlH",
    fsBase: slot ? "three ? (sm ? (hz ? 10 : 12) : (hz ? 14 : 16)) : (sm ? (hz ? 11 : 12) : (hz ? 15 : 16))" : three ? "sm ? (hz ? 10 : 12) : (hz ? 14 : 16)" : "sm ? (hz ? 11 : 12) : (hz ? 15 : 16)",
    bw: `hz ? min(bdW, bdH * ${slot ? "(three ? 3 : 2.1)" : three ? 3 : 2.1}) : min(bdW, max(bdH * 0.66, ${chars} * fsBase * 0.7 + 18${roB ? " + 2 * (sm ? 9 : 12)" : ""}))`,
    bh: "hz ? min(bdH, bw / 1.6) : bdH",
    bx: "(iw - bw) / 2",
    by: "bdY + (ih - 4 * pad - ttlH - fsSt + (sm ? 2 : 0) - bh) / 2",
    bzp: "sm ? 3 : 4",
    lampL: "sm ? 10 : 14",
    cellW: `(hz ? bw / ${slot ? "(three ? 3 : 2)" : n} : bw) - 2 * bzp - 6`,
    cellH: `(hz ? bh : bh / ${slot ? "(three ? 3 : 2)" : n}) - 2 * bzp - 2`,
    fs0: chars ? `min(fsBase, cellW / ${chars * 0.7})` : "fsBase",
    showLamp: chars ? "cellH >= fs0 * 1.05 + lampL * 0.45 + 3" : "true",
    fsW: "floor(max(8, showLamp ? fs0 : min(fs0, cellH / 1.1)))",
    lens: "round(min(hz ? bw / 2 : bw, hz ? bh : bh / 2) * 0.42)",
    pw: "bw - 2 * bzp - 6",
    ph: "bh - 2 * bzp - 6",
    pcx: "bx + bw / 2",
    pcy: "by + bh / 2",
    len: "hz ? pw : ph",
    unit: `len / ${slot ? "(three ? 2.75 : 2)" : three ? 2.75 : 2}`,
    hA: "-len / 2 + unit",
    hC: slot ? "three ? hA + 0.75 * unit : hA" : three ? "hA + 0.75 * unit" : "hA",
    pls: "0.65 + 0.35 * cos(phase(1.11) * 360)",
    tl: "smooth(ls == 'a' ? 1 : ls == 'b' ? -1 : 0, 0.2)",
    kA: onoff ? "ls == 'a' ? 'o' : ls == 'b' ? 'q' : 'v'" : "ls == 'a' ? 'l' : ls == 'c' ? 'p' : ls == 'b' ? 'q' : 'v'",
    kB: onoff ? "ls == 'a' ? 'p' : ls == 'b' ? 'r' : 'v'" : "ls == 'a' ? 'p' : ls == 'c' ? 'q' : ls == 'b' ? 'm' : 'v'",
    kC: "ls == 'a' ? 'p' : ls == 'c' ? 'l' : ls == 'b' ? 'q' : 'v'",
  });
  if (!three) delete lets.kC;
  for (const s of sides) {
    const X = s.toUpperCase(), [a, b] = { a: ["-len / 2", "hA"], c: ["hA", "hC"], b: ["hC", "len / 2"] }[s];
    lets[`n${X}`] = `max(6, round((${b} - (${a})) / 2))`;
    lets[`st${X}`] = `(${b} - (${a})) / n${X}`;
  }
  // Each side's span along the paddle, from its centre.
  const span = { a: ["-len / 2", "hA"], c: ["hA", "hC"], b: ["hC", "len / 2"] };

  const layers = [];
  layers.push({
    type: "text", role: "'title'", size: "fsLabel", x: "pad", y: "pad + fsLabel",
    fit: { width: "iw - 2 * pad" }, text: `titlePre + (label != '' ? label : ${slot ? "slot.label" : q(f.title)})`,
  });
  layers.push({ type: "rect", fill: "'bg'", opacity: "ls == 'nd' ? 0.5 : 1", x: "bx + 1", y: "by + 1", w: "bw - 2", h: "bh - 2", rx: "8 * radius / 6" });

  const halfLayers = (s) => {
    const [a, b] = span[s];
    const k = `k${s.toUpperCase()}`;
    const out = [];
    const box = { x: `hz ? ${a} : -pw / 2`, y: `hz ? -ph / 2 : ${a}`, w: `hz ? ${b} - (${a}) : pw`, h: `hz ? ph : ${b} - (${a})` };
    out.push({
      type: "rect", ...box,
      fill: `${k} == 'l' ? (hz ? 'bg' : 'lit') : ${k} == 'm' ? (hz ? 'bg' : 'lit-b') : 'panel-2'`,
    });
    const bandKinds = ["p", "q", "v", "l", "m", ...(onoff ? ["o", "r"] : [])];
    const tableOf = { p: "proud", q: "proudb", v: "level", l: "lit", m: "litb", o: "press", r: "pressb" };
    const bv = bandKinds.slice(0, -1).map((x) => `${k} == ${q(x)} ? curve(${tableOf[x]}, u) : `).join("") + `curve(${tableOf[bandKinds.at(-1)]}, u)`;
    out.push({
      type: "rect",
      show: `not (vertical and (${k} == 'l' or ${k} == 'm'))`,
      repeat: { as: "i", from: 0, to: `n${s.toUpperCase()} - 1`, step: 1 },
    });
    const band = out[1];
    band.let = { u: `(i + 0.5) / n${s.toUpperCase()}`, bv };
    Object.assign(band, {
      x: `hz ? ${a} + i * st${s.toUpperCase()} : -pw / 2`, y: `hz ? -ph / 2 : ${a} + i * st${s.toUpperCase()}`,
      w: `hz ? st${s.toUpperCase()} : pw`, h: `hz ? ph : st${s.toUpperCase()}`,
      fill: `${k} == 'l' or ${k} == 'm' ? 'lamp-on' : bv >= 0 ? 'fg' : 'bg'`,
      opacity: "abs(bv)",
    });
    return out;
  };

  const content = (s) => {
    const [a, b] = span[s];
    const mid = `(${a} + ${b}) / 2`;
    const lit = onoff ? null : `ls == ${q(s)} or ls == ${q("w" + s)}`;
    const out = [];
    const sd = f[s] || {};
    const across = three && s === "c";
    if (onoff && s === "a") {
      const lx = `(hz ? ${mid} : 0) - lens / 2`, ly = `(hz ? 0 : ${mid}) - lens / 2`;
      out.push({ type: "rect", fill: "'lamp-off'", stroke: "'bg'", strokeWidth: 1, x: lx, y: ly, w: "lens", h: "lens", rx: "3 * radius / 6" });
      out.push({ type: "rect", show: "ls != 'a' and ls != 'wb'", fill: "'lens'", opacity: 0.1, x: lx, y: ly, w: "lens", h: "lens", rx: "3 * radius / 6" });
      out.push({
        type: "rect", show: "ls == 'a' or ls == 'wa' or ls == 'wb'", fill: "'lamp-on'", stroke: "'bg'", strokeWidth: 1,
        filter: "ls == 'a' ? 'glow' : ''", opacity: "ls == 'wa' ? 0.55 * pls : ls == 'wb' ? pls : 1", x: lx, y: ly, w: "lens", h: "lens", rx: "3 * radius / 6",
      });
      out.push({ type: "rect", show: "ls == 'a' or ls == 'wb'", fill: "'lens'", opacity: "ls == 'wb' ? 0.35 * pls : 0.35", x: lx, y: ly, w: "lens", h: "lens", rx: "3 * radius / 6" });
      out.push({ type: "rect", show: "ls == 'wa'", fill: "'none'", stroke: "'lamp-on'", strokeWidth: 1.5, dashes: "'dashed'", x: `${lx} - 2.75`, y: `${ly} - 2.75`, w: "lens + 5.5", h: "lens + 5.5", rx: "4 * radius / 6" });
      return out;
    }
    if (onoff && s === "b") {
      const ico = "round(lens * 0.9)";
      out.push({ type: "icon", name: f.onoff.icon, tone: "ls == 'nd' ? 'unknown' : ''", opacity: "ls == 'nd' ? 1 : 0.8", size: ico, x: `(hz ? ${mid} : 0) - ${ico} / 2`, y: `(hz ? 0 : ${mid}) - ${ico} / 2` });
      return out;
    }
    if (sd.empty) {
      out.push({ type: "text", show: "ls == 'n'", fill: "'fg'", size: "fsW * 0.78", anchor: "'middle'", x: `hz ? ${mid} : 0`, y: `(hz ? 0 : ${mid}) + fsW * 0.78 * 0.36`, fit: { width: "hz ? unit * 0.75 - 6 : pw - 8" }, text: "game" });
      return out;
    }
    const fill = `${lit} ? 'lamp-on' : ls == 'nd' ? 'faint' : ls == 'n' ? 'dim' : 'fg'`;
    const op = `ls == ${q("w" + s)} ? pls : ${lit} or ls == 'nd' or ls == 'n' ? 1 : 0.8`;
    const lampFill = `${lit} ? 'lamp-on' : 'lamp-off'`;
    if (across) {
      // The centre of an upright 3 position paddle: word and lamp side by side.
      out.push({
        type: "group", let: { tw: `textw(${q(sd.word)}, fsW) * 1.2`, tot: "tw + (showLamp ? 0.3 * fsW + lampL * 0.45 : 0)", hc: "fsW + (showLamp ? 0.3 * fsW + lampL * 0.45 : 0)" },
        layers: [
          { type: "text", fill, opacity: op, size: "fsW", anchor: "hz ? 'middle' : 'start'", x: `hz ? ${mid} : -tot / 2`, y: `hz ? -hc / 2 + fsW * 0.86 : ${mid} + fsW * 0.36`, text: q(sd.word) },
          {
            type: "rect", show: "showLamp", fill: lampFill, stroke: "'bg'", strokeWidth: 1, filter: `ls == ${q(s)} ? 'glow' : ''`, opacity: `ls == ${q("w" + s)} ? pls : 1`, rx: "2 * radius / 6",
            x: `hz ? ${mid} - lampL / 2 : -tot / 2 + tw + 0.3 * fsW`, y: `hz ? -hc / 2 + fsW * 1.3 : ${mid} - lampL / 2`,
            w: "hz ? lampL : lampL * 0.45", h: "hz ? lampL * 0.45 : lampL",
          },
        ],
      });
    } else {
      const hc = "(fsW + (showLamp ? 0.3 * fsW + lampL * 0.45 : 0))";
      const cx = `hz ? ${mid} : 0`, top = `(hz ? 0 : ${mid}) - ${hc} / 2`;
      const t = { type: "text", fill, opacity: op, size: "fsW", anchor: "'middle'", x: cx, y: `${top} + fsW * 0.86`, text: word(sd) };
      if (slot) t.fit = { width: "cellW" };
      out.push(t);
      out.push({ type: "rect", show: "showLamp", fill: lampFill, stroke: "'bg'", strokeWidth: 1, filter: `ls == ${q(s)} ? 'glow' : ''`, opacity: `ls == ${q("w" + s)} ? pls : 1`, rx: "2 * radius / 6", x: `(${cx}) - lampL / 2`, y: `${top} + fsW * 1.3`, w: "lampL", h: "lampL * 0.45" });
    }
    if (sd.readOnly || slot) {
      const sz = "max(9, fsW * 0.7)";
      out.push({ type: "icon", ...(slot ? { show: `not ${s}Set` } : {}), name: "lock", opacity: "ls == 'nd' ? 0.4 : 0.6", size: sz, x: `(hz ? ${b} : pw / 2) - 3 - ${sz}`, y: `(hz ? ph / 2 : ${b}) - 3 - ${sz}` });
    }
    return out;
  };

  const outline = (s) => {
    const [a, b] = span[s];
    return {
      type: "rect", show: `ls == ${q("w" + s)}`, fill: "'none'", stroke: "'lamp-on'", strokeWidth: 1.5, dashes: "'dashed'",
      x: `(hz ? ${a} : -pw / 2) + 3.75`, y: `(hz ? -ph / 2 : ${a}) + 3.75`, w: `(hz ? ${b} - (${a}) : pw) - 7.5`, h: `(hz ? ph : ${b} - (${a})) - 7.5`,
    };
  };

  const paddle = [];
  // The shared rocker's centre is drawn only when its option names one.
  const centreOnly = (s, list) => (slot && s === "c" ? [{ type: "group", show: "three", x: 0, y: 0, layers: list }] : list);
  for (const s of sides) paddle.push(...centreOnly(s, halfLayers(s)));
  for (const s of sides.slice(1)) {
    const at = span[s][0];
    paddle.push({ type: "line", stroke: "'bg'", strokeWidth: 1, opacity: 0.7, x1: `hz ? ${at} : -pw / 2`, x2: `hz ? ${at} : pw / 2`, y1: `hz ? -ph / 2 : ${at}`, y2: `hz ? ph / 2 : ${at}` });
  }
  for (const s of sides) paddle.push(...centreOnly(s, content(s)));
  for (const s of sides) if (!(onoff && s === "a") && !(slot && s === "c")) paddle.push(outline(s));
  paddle.push({ type: "rect", fill: "'none'", stroke: "'bg'", strokeWidth: 1, opacity: 0.85, x: "-pw / 2 + 0.5", y: "-ph / 2 + 0.5", w: "pw - 1", h: "ph - 1", rx: "5.5 * radius / 6" });
  // Square bands stop at the paddle's rounded outline: the well's colour covers the corners.
  paddle.push({ type: "rect", fill: "'none'", stroke: "'bg'", strokeWidth: 6, x: "-pw / 2 - 3", y: "-ph / 2 - 3", w: "pw + 6", h: "ph + 6", rx: "9 * radius / 6" });

  layers.push({
    type: "group", x: "pcx", y: "pcy", opacity: "ls == 'nd' ? 0.3 : 1", tilt: "vertical ? tl * 12 : 0", axis: "x",
    layers: [{ type: "group", tilt: "vertical ? 0 : tl * 11", axis: "y", layers: paddle }],
  });
  layers.push({ type: "rect", fill: "'none'", stroke: "'metal'", strokeWidth: "bzp + 1", opacity: "ls == 'nd' ? 0.5 : 1", x: "bx + (bzp + 1) / 2", y: "by + (bzp + 1) / 2", w: "bw - bzp - 1", h: "bh - bzp - 1", rx: "7.9 * radius / 6" });
  layers.push({ type: "rect", fill: "'none'", stroke: "ls == 'nd' ? 'faint' : 'bg'", strokeWidth: 1, dashes: "ls == 'nd' ? 'dashed' : ''", opacity: "ls == 'nd' ? 0.6 : 1", x: "bx + 0.5", y: "by + 0.5", w: "bw - 1", h: "bh - 1", rx: "9.8 * radius / 6" });
  layers.push({ type: "rect", fill: "'none'", stroke: "'bg'", strokeWidth: 1, opacity: "ls == 'nd' ? 0.45 : 0.9", x: "bx + bzp + 1.5", y: "by + bzp + 1.5", w: "bw - 2 * bzp - 3", h: "bh - 2 * bzp - 3", rx: "6 * radius / 6" });
  layers.push({
    type: "text", role: "'label'", show: "ls != 'nd'", fill: "ls == 'n' ? 'fg' : 'dim'", size: "max(fsSt, fsLabel)", anchor: "'middle'", x: "iw / 2", y: "ih - pad - fsSt * 0.12",
    fit: { width: "iw - 2 * pad" }, text: "status",
  });

  const pressAreas = Object.entries(press).map(([s, id]) => {
    const [a, b] = span[s];
    const from = s === "a" ? "-(hz ? bw : bh) / 2" : a, to = s === "b" ? "(hz ? bw : bh) / 2" : b;
    const P = {
      id, x: `hz ? pcx + ${from} : bx`, y: `hz ? by : pcy + ${from}`, w: `hz ? ${to} - (${from}) : bw`, h: `hz ? bh : ${to} - (${from})`,
    };
    if (onoff) {
      P.send = MODE(f.onoff.mode, id);
      P.until = id === "on" ? "known(on) and on" : "known(on) and not on";
      P.tip = id === "on" ? "Window side: power on" : "Icon side: power off";
    } else {
      P.send = MODE(f.mode, id);
      P.until = f[s].raw ? `p == ${q(id)} or r == ${q(f[s].raw)}` : `p == ${q(id)}`;
      P.tip = `${s === "a" ? "First side" : s === "b" ? "Second side" : "Centre"}: set ${f[s].word}`;
    }
    P.wait = 2;
    return P;
  });

  if (slot) {
    const end = "(hz ? bw : bh) / 2";
    const from = `(i == 0 ? -${end} : hC)`, to = `(i == 0 ? hA : ${end})`;
    return {
      name: f.name, tip: f.tip, fits: ["switch", "mode"], needs: { settable: 2, reported: true }, size: f.size,
      options: {
        orientation: f.orientation,
        positions: { kind: "positions", default: "settable", label: "Positions" },
        centre: { kind: "text", default: "", label: "Centre" },
      },
      tables,
      state: "rep ? (wt != '' or spooling ? 'arm' : '') : 'nd'",
      let: lets, layers,
      pressEach: {
        each: "slot.positions", as: "p", index: "i", show: "p.settable and i < 2",
        x: `hz ? pcx + ${from} : bx`, y: `hz ? by : pcy + ${from}`, w: `hz ? ${to} - ${from} : bw`, h: `hz ? bh : ${to} - ${from}`,
        send: { set: "p.name" }, until: "slot.value == p.name", wait: 2,
      },
    };
  }
  const def = {
    format: 1, id: f.id, version: "2.0.0", name: f.name, tip: f.tip, size: { w: f.size[0], h: f.size[1] },
    options: { orientation: f.orientation }, binds, tables,
    state: onoff ? "known(on) ? (wt != '' ? 'arm' : '') : 'nd'" : "rep ? (wt != '' or spooling ? 'arm' : '') : 'nd'",
    let: lets, layers, press: pressAreas,
  };
  return def;
}

for (const f of FILES) {
  const def = build(f);
  fs.writeFileSync(path.join(OUT, `${f.id}.json`), JSON.stringify(def, null, 2) + "\n");
}
const rocker = { format: 2, definitions: { looks: { rocker: build(SLOT_ROCKER) } } };
fs.writeFileSync(path.join(OUT, "looks-rocker.json"), JSON.stringify(rocker, null, 2) + "\n");
console.log(FILES.map((f) => f.id).join(" "));
