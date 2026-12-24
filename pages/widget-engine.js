// Widgets from files (docs/widget-format-v3.md; format 1 and 2 drawings are its drawing keys): our own formula parser and evaluator, and a
// renderer that builds a widget's SVG once and then changes only attributes and text. dash.html
// mounts the widgets; node --test loads the parser, the evaluator and the frame logic.
(function (root, factory) {
  const need = (file) => (typeof require === "function" ? require(file) : undefined);
  // The key tile is its own module (widget-key.js), loaded on first use so either script may come first.
  let key;
  const keyModule = () => {
    if (globalThis.HP_KEY) return globalThis.HP_KEY;
    try {
      return key || (key = need("./widget-key.js"));
    } catch (e) {
      if (e && e.code === "MODULE_NOT_FOUND" && String(e.message).includes("widget-key.js")) return undefined;
      throw e;
    }
  };
  const api = factory(root.HP_GAUGES || need("./gauges.js"), keyModule);
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.HP_WIDGETS = api;
})(typeof self !== "undefined" ? self : this, function (G, keyModule) {
  "use strict";

  const FORMAT = 1;
  const CAPS = {
    formulaChars: 400, formulaNodes: 200, formulaDepth: 30, text: 200, number: 1e9, pathChars: 2000, strokeWidth: 40,
    lets: 64, layers: 400, layerDepth: 8, repeat: 200, steps: 20000, press: 8, tables: 16, tableEntries: 200, binds: 32,
    // Drawing, not only formulas: shapes a widget draws in one frame, and trace samples kept by
    // every widget on the board together (a 4 s pulse keeps 800).
    elements: 2000, boardSamples: 60000,
    // Held peak samples per widget, every peak() call and repeat item together.
    peakSamples: 20000,
    // The service caps a converted icon at 5,000 path commands; this only stops a runaway string.
  };
  // The trace samples at a fixed rate between frames, so a 30 ms spike is never missed.
  const SAMPLE_DT = 1 / 200;
  // Past this, a trace leaves a gap rather than catch up (a hidden tab, a stalled frame).
  const MAX_CATCH_UP = 0.25;
  const MIN_TEXT = 10;
  // Texts the page keeps measured per widget.
  const MEASURES_KEPT = 512;
  const ATTR_LIMIT = 1e6;

  const isNum = (x) => typeof x === "number" && Number.isFinite(x);
  const own = (o, k) => o !== null && typeof o === "object" && Object.prototype.hasOwnProperty.call(o, k);
  const BAD_KEYS = new Set(["__proto__", "constructor", "prototype"]);
  const RESERVED = new Set(["and", "or", "not", "true", "false", "missing", ...BAD_KEYS]);
  const NAME = /^[A-Za-z_][A-Za-z0-9_]{0,31}$/;
  // Kept for names Hardpoint may add later, so a new layout name never breaks a file in use.
  const KEPT_FOR_APP = /^(app_|_)/;
  // A panel slot's field, as the engine declares it for a format 2 look.
  const PANEL_FIELD = /^slot\.[a-z][a-z0-9_]{0,31}\.[A-Za-z_][A-Za-z0-9_]{0,31}$/;
  const ID = /^[a-z0-9-]{1,40}$/;
  // The names the engine gives a format 3 type: its states', its controls' and its text boxes'.
  const F3_NAME = /^(?:state\.[A-Za-z0-9_]{1,32}\.(?:on|waiting|can|label|hold)|control\.[A-Za-z0-9_]{1,32}\.(?:lit|can|step|label|shown|last|pend|seat|sent|state\.[A-Za-z0-9_]{1,32}\.(?:on|waiting|can|label|hold))|text\.\d{1,3})$/;

  // What a layer is, in the app's words; the app styles each one (never the page's own classes).
  const ROLES = new Set(["label", "value", "mark", "tick", "track", "rule", "title"]);
  const TONES = new Set(["ok", "warn", "bad", "unknown", "info", "off", "bg"]);
  const STATES = new Set(["", "nd", "warn", "bad", "arm"]);
  const ANCHORS = new Set(["start", "middle", "end"]);
  const COLOURS = {
    fg: "var(--fg)", dim: "var(--dim)", faint: "var(--faint)", value: "var(--value)", accent: "var(--accent)", ok: "var(--ok)", warn: "var(--warn)", bad: "var(--bad)",
    bg: "var(--bg)", panel: "var(--panel)", "panel-2": "var(--panel-2)", line: "var(--line)", "lamp-on": "var(--lamp-on-fg)", "lamp-off": "var(--lamp-off-bg)", none: "none",
    low: "var(--wff-low)", bar: "var(--bar)", "bar-off": "color-mix(in srgb, var(--line) 45%, var(--lamp-off-bg))",
  };
  const METAL = { hi: "color-mix(in srgb, var(--fg) 30%, var(--panel-2))", mid: "color-mix(in srgb, var(--fg) 14%, var(--panel-2))", lo: "color-mix(in srgb, var(--bg) 55%, var(--panel))" };
  const LIT_DIM = "color-mix(in srgb, var(--lamp-on-bg) 45%, var(--bg))";
  // The app's paints: [kind, stops as [offset, colour, opacity?], direction]. Never from a file.
  const PAINTS = {
    metal: ["linear", [[0, METAL.hi], [0.45, METAL.mid], [1, METAL.lo]], [0, 0, 1, 1]],
    well: ["linear", [[0, "var(--bg)"], [1, "color-mix(in srgb, var(--bg) 70%, var(--panel))"]], [0, 0, 0, 1]],
    flood: ["radial", [[0, "var(--lamp-on-fg)", 0.85], [1, "var(--lamp-on-fg)", 0.35]]],
    lit: ["linear", [[0, "var(--lamp-on-bg)"], [1, LIT_DIM]], [0, 0, 0, 1]],
    "lit-b": ["linear", [[0, LIT_DIM], [1, "var(--lamp-on-bg)"]], [0, 0, 0, 1]],
    proud: ["linear", [[0, METAL.hi], [0.6, METAL.mid], [1, METAL.lo]], [0, 0, 0, 1]],
    "proud-b": ["linear", [[0, METAL.lo], [0.4, METAL.mid], [1, METAL.hi]], [0, 0, 0, 1]],
    volume: ["linear", [[0, "var(--fg)", 0.5], [0.3, "var(--fg)", 0.08], [0.7, "var(--fg)", 0.08], [1, "var(--fg)", 0.5]], [0, 0, 1, 0]],
    lens: ["radial", [[0, "var(--lamp-on-fg)"], [0.55, "color-mix(in srgb, var(--lamp-on-fg) 72%, var(--lamp-on-bg))"], [0.56, "var(--lamp-on-bg)"], [1, "var(--lamp-on-fg)"]]],
  };
  const FILTERS = new Set(["glow", "xray"]);
  const LAYOUT = ["W", "H", "cell", "pad", "fsLabel", "fsSmall", "fsValue", "fsBig", "mono", "label", "pi", "vertical", "fileColours", "waiting", "step", "stepArea", "textStep", "bars", "radius", "titlePre"];
  const ICON_STATES = ["idle", "pressed", "on", "off", "changing", "refused", "nodata"];
  const OPTIONS = { orientation: ["horizontal", "vertical"], iconColours: ["theme", "file"] };
  const LIST_FIELDS = { shieldFaces: ["fraction"], countermeasures: ["type", "amount"], scale: ["tone", "from", "to", "step", "d", "unit"] };
  const VALUE_AS = new Set(["number", "text", "on", "fraction", "tone", "scaled", "scale", "lamp"]);
  const MODE_AS = new Set(["position", "raw", "spooled", "movingTo"]);
  const LAMPS = new Set(["nominal", "off", "minor", "minor-flash", "major", "major-flash", "on"]);
  const STEPS = ["pressed", "sent", "refused"];
  // Toggles are modes too, under their toggle ids, some with a dot (power.shields).
  const MODE_ID = /^[a-z0-9_]{1,40}(\.[a-z0-9_]{1,40})?$/;

  class FileError extends Error {
    constructor(key, reason) { super(`${key}: ${reason}`); this.key = key; this.reason = reason; }
  }
  // Raised while drawing: the widget stops and says why.
  class Stop extends Error {}

  // ------------------------------------------------------------ tokens and parsing

  const OPS = ["<=", ">=", "==", "!=", "<", ">", "+", "-", "*", "/", "(", ")", ",", "?", ":"];
  const KEYWORDS = new Set(["and", "or", "not", "true", "false", "missing"]);

  function tokenize(src) {
    const out = [];
    let i = 0;
    while (i < src.length) {
      const c = src[i];
      if (c === " " || c === "\t" || c === "\n" || c === "\r") { i++; continue; }
      const rest = src.slice(i);
      let m;
      if ((m = /^(\d+(\.\d+)?|\.\d+)/.exec(rest))) {
        const v = Number(m[0]);
        if (!(v <= CAPS.number)) throw new Error(`the number ${m[0].slice(0, 20)} is past ${CAPS.number}`);
        out.push({ t: "num", v, at: i });
        i += m[0].length;
      } else if (c === "'" || c === '"') {
        const end = src.indexOf(c, i + 1);
        if (end < 0) throw new Error(`the text at ${i} has no closing quote`);
        out.push({ t: "str", v: src.slice(i + 1, end), at: i });
        i = end + 1;
      // A panel's slot fields have two dots: slot.health.value. Format 3 adds a type's live
      // fields (state.left.on, control.decoy.state.fire.hold) and its text boxes (text.1).
      } else if ((m = /^(?:state|control)\.[A-Za-z0-9_]+(?:\.state\.[A-Za-z0-9_]+)?\.[A-Za-z_]+|^text\.\d+|^slot\.[a-z][a-z0-9_]*\.[A-Za-z_][A-Za-z0-9_]*|^[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)?/.exec(rest))) {
        out.push(KEYWORDS.has(m[0]) ? { t: "op", v: m[0], at: i } : { t: "name", v: m[0], at: i });
        i += m[0].length;
      } else {
        const op = OPS.find((o) => rest.startsWith(o));
        if (!op) throw new Error(`unexpected '${c}' at ${i}`);
        out.push({ t: "op", v: op, at: i });
        i += op.length;
      }
    }
    return out;
  }

  /** name: [least args, most args, what the first arg must name] */
  const FUNCS = {
    min: [1, 16], max: [1, 16], clamp: [3, 3], abs: [1, 1], round: [1, 1], floor: [1, 1], ceil: [1, 1], mod: [2, 2],
    sin: [1, 1], cos: [1, 1], asin: [1, 1], pad: [2, 2], fmt: [2, 2], textw: [2, 3], textw2: [2, 3],
    pick: [3, 3, "table"], curve: [2, 2, "points"], count: [1, 1, "list"], at: [3, 3, "list"], find: [3, 3, "list"],
    known: [1, 1], phase: [1, 1], smooth: [2, 2], peak: [2, 2], upper: [1, 1], words: [1, 1], titlebottom: [0, 0],
  };
  const PREC = { "?": 1, or: 2, and: 3, "==": 4, "!=": 4, "<": 5, "<=": 5, ">": 5, ">=": 5, "+": 6, "-": 6, "*": 7, "/": 7 };

  /** A formula's text to a tree; throws with the reason. */
  function parse(src) {
    if (typeof src !== "string") throw new Error("a formula must be text, a number or true/false");
    if (src.length > CAPS.formulaChars) throw new Error(`longer than ${CAPS.formulaChars} characters`);
    const toks = tokenize(src);
    let i = 0, depth = 0, nodes = 0;
    const isOp = (v) => toks[i] && toks[i].t === "op" && toks[i].v === v;
    const node = (n) => {
      if (++nodes > CAPS.formulaNodes) throw new Error(`more than ${CAPS.formulaNodes} parts`);
      return n;
    };
    const expect = (v) => {
      if (!isOp(v)) throw new Error(`expected '${v}' ${toks[i] ? `at ${toks[i].at}` : "at the end"}`);
      i++;
    };
    function unary() {
      if (++depth > CAPS.formulaDepth) throw new Error(`nested deeper than ${CAPS.formulaDepth}`);
      const t = toks[i++];
      if (!t) throw new Error("ends too early");
      let n;
      if (t.t === "num" || t.t === "str") n = node({ k: "lit", v: t.v });
      else if (t.t === "op" && (t.v === "true" || t.v === "false")) n = node({ k: "lit", v: t.v === "true" });
      else if (t.t === "op" && t.v === "missing") n = node({ k: "lit", v: undefined });
      else if (t.t === "op" && t.v === "-") n = node({ k: "neg", a: unary() });
      else if (t.t === "op" && t.v === "not") n = node({ k: "not", a: expr(4) });
      else if (t.t === "op" && t.v === "(") { n = expr(1); expect(")"); }
      else if (t.t === "name" && isOp("(")) {
        if (!own(FUNCS, t.v)) throw new Error(`no function '${t.v}'`);
        i++;
        const args = [];
        if (!isOp(")")) {
          args.push(expr(1));
          while (isOp(",")) { i++; args.push(expr(1)); }
        }
        expect(")");
        const [lo, hi] = FUNCS[t.v];
        if (args.length < lo || args.length > hi) throw new Error(`${t.v} takes ${lo === hi ? lo : `${lo} to ${hi}`} values, not ${args.length}`);
        n = node({ k: "call", f: t.v, args });
      } else if (t.t === "name") {
        if (t.v.split(".").some((p) => RESERVED.has(p))) throw new Error(`'${t.v}' cannot be a name`);
        n = node({ k: "name", n: t.v });
      } else throw new Error(`unexpected '${t.v}' at ${t.at}`);
      depth--;
      return n;
    }
    function expr(min) {
      let left = unary();
      for (;;) {
        const t = toks[i];
        const p = t && t.t === "op" ? PREC[t.v] : undefined;
        if (!p || p < min) break;
        i++;
        if (t.v === "?") {
          const a = expr(1);
          expect(":");
          left = node({ k: "if", c: left, a, b: expr(1) });
        } else if (t.v === "and" || t.v === "or") left = node({ k: t.v, a: left, b: expr(p + 1) });
        else left = node({ k: "bin", op: t.v, a: left, b: expr(p + 1) });
      }
      return left;
    }
    if (!toks.length) throw new Error("is empty");
    const tree = expr(1);
    if (i < toks.length) throw new Error(`unexpected '${toks[i].v}' at ${toks[i].at}`);
    return tree;
  }

  function namesIn(n, out = new Set()) {
    if (n.k === "name") out.add(n.n);
    for (const c of [n.a, n.b, n.c, ...(n.args || [])]) if (c) namesIn(c, out);
    return out;
  }

  // ------------------------------------------------------------ evaluating

  const rad = (d) => (d * Math.PI) / 180;
  const fin = (x) => (isNum(x) ? x : undefined);
  const mod = (a, b) => ((a % b) + b) % b;
  const textw = (s, size, mono) => String(s).length * size * (mono ? 0.6 : 0.5);
  // A label carries letter spacing: measured as the library looks measure their labels.
  const isLabel = (cls) => /(^| )r-(label|mark|title)( |$)/.test(cls);
  // "tight": a title at 48 px cells in Drake, whose tracking the page narrows to .06em (.ttl).
  const perChar = (size, mono, label) => size * ((mono ? 0.6 : 0.5) + (label === "tight" && mono ? 0.06 : label ? (mono ? 0.16 : 0.07) : 0));
  const labelOf = (cls, ctx) => (/(^| )r-title( |$)/.test(cls || "") && ctx.mono && ctx.cell <= 48 ? "tight" : isLabel(cls));
  const measure = (s, size, mono, label) => String(s).length * perChar(size, mono, label);
  const cut = (s) => (s.length > CAPS.text ? s.slice(0, CAPS.text) : s);
  const asText = (x) => (typeof x === "string" ? x : isNum(x) || typeof x === "boolean" ? String(x) : undefined);

  function curveAt(p, x) {
    if (!p.length) return undefined;
    if (x <= p[0][0]) return p[0][1];
    for (let i = 1; i < p.length; i++) {
      if (x <= p[i][0]) return p[i - 1][1] + (p[i][1] - p[i - 1][1]) * ((x - p[i - 1][0]) / (p[i][0] - p[i - 1][0] || 1));
    }
    return p[p.length - 1][1];
  }

  /** The app's clock for one call: seconds into the current cycle, kept across rate changes. */
  function phaseAt(m, rate, ctx) {
    if (!isNum(rate) || rate <= 0) { m.since = undefined; return undefined; }
    const gap = 1 / rate;
    if (m.since === undefined) m.since = mod(ctx.t, gap);
    else if (!ctx.reduced && ctx.t > m.t) m.since += ctx.t - m.t;
    m.t = ctx.t;
    if (m.since >= gap) m.since -= Math.floor(m.since / gap) * gap;
    if (!ctx.reduced) ctx.moving = true;
    return m.since * rate;
  }
  function smoothAt(m, x, s, ctx) {
    if (!isNum(x)) { m.v = undefined; return undefined; }
    if (m.v === undefined || ctx.reduced || !isNum(s) || s <= 0) m.v = x;
    else if (ctx.t > m.t) m.v += (x - m.v) * (1 - Math.exp(-(ctx.t - m.t) / s));
    m.t = ctx.t;
    if (Math.abs(x - m.v) > 0.01) ctx.moving = true;
    else m.v = x;
    return m.v;
  }

  // Kept samples per peak() call: one per this share of its window, so a falling input called at
  // 200 a second (a trace's sample) cannot grow the list with time.
  const PEAK_KEEP = 256;
  /**
   * The largest x over the last s seconds (up to 30), as a window maximum: each sample drops the
   * smaller ones before it, so the list stays short. While a held peak is above x the widget keeps
   * drawing, so the peak comes down on time even when nothing else changes. A sample smaller than
   * one kept less than s / 256 ago is not kept, so a peak may come down that much early.
   */
  function peakAt(m, x, s, ctx) {
    const q0 = m.q ? m.q.length : 0;
    const out = peakStep(m, x, s, ctx);
    const grew = (m.q ? m.q.length : 0) - q0;
    if (grew) {
      ctx.inst.peaks = (ctx.inst.peaks || 0) + grew;
      if (ctx.inst.peaks > CAPS.peakSamples) throw new Stop(`over ${CAPS.peakSamples} peak samples`);
    }
    return out;
  }
  function peakStep(m, x, s, ctx) {
    if (!isNum(x) || !isNum(s) || s <= 0) { m.q = undefined; return undefined; }
    const q = m.q || (m.q = []);
    const span = Math.min(30, s);
    while (q.length && q[q.length - 1][1] <= x) q.pop();
    if (!q.length || ctx.t - q[q.length - 1][0] >= span / PEAK_KEEP) q.push([ctx.t, x]);
    while (q.length > 1 && q[0][0] < ctx.t - span) q.shift();
    if (q.length > 1) ctx.moving = true;
    return q[0][1];
  }

  function call(n, scope, ctx) {
    const f = n.f;
    if (f === "known") return run(n.args[0], scope, ctx) !== undefined;
    if (f === "pick") {
      const table = scope[n.args[0].n];
      const key = asText(run(n.args[1], scope, ctx));
      const other = run(n.args[2], scope, ctx);
      if (key === undefined) return undefined;
      return own(table, key) ? table[key] : other;
    }
    if (f === "curve") {
      const x = run(n.args[1], scope, ctx);
      return isNum(x) ? curveAt(scope[n.args[0].n], x) : undefined;
    }
    if (f === "count" || f === "at" || f === "find") {
      const list = scope[n.args[0].n];
      if (!Array.isArray(list)) return undefined;
      if (f === "count") return list.length;
      const a = run(n.args[1], scope, ctx), b = run(n.args[2], scope, ctx);
      if (f === "at") return Number.isInteger(a) && a >= 0 && a < list.length && typeof b === "string" && own(list[a], b) ? list[a][b] : undefined;
      if (typeof a !== "string" || b === undefined) return undefined;
      const i = list.findIndex((item) => own(item, a) && item[a] === b);
      return i < 0 ? undefined : i;
    }
    // Under the title an earlier layer drew, two lines when the fit rule broke it.
    if (f === "titlebottom") return isNum(ctx.titleBottom) ? ctx.titleBottom : ctx.pad + 1.5 * ctx.fsLabel;
    const args = n.args.map((x) => run(x, scope, ctx));
    if (args.some((x) => x === undefined)) return undefined;
    switch (f) {
      case "phase": return phaseAt(ctx.mem(n), args[0], ctx);
      case "smooth": return smoothAt(ctx.mem(n), args[0], args[1], ctx);
      case "peak": return peakAt(ctx.mem(n), args[0], args[1], ctx);
      case "pad": {
        const s = asText(args[0]);
        return s === undefined || !isNum(args[1]) ? undefined : s.padStart(Math.max(0, Math.min(8, Math.floor(args[1]))), "0");
      }
      case "textw": {
        const s = asText(args[0]);
        if (s === undefined || !isNum(args[1])) return undefined;
        // With a role, the page's own font for that role measures it, so a wide theme font is counted.
        if (args.length > 2 && ROLES.has(args[2]) && ctx.measureTitle) {
          const got = ctx.measureTitle(s, args[1], `r-${args[2]}`);
          if (isNum(got) && got > 0) return got;
        }
        return textw(s, args[1], ctx.mono);
      }
      case "textw2": {
        // The wider line when the text is broken in two at the space nearest its middle; one line if it has no space.
        const s = asText(args[0]);
        if (s === undefined || !isNum(args[1])) return undefined;
        const w = (t) => {
          const got = args.length > 2 && ROLES.has(args[2]) && ctx.measureTitle ? ctx.measureTitle(t, args[1], `r-${args[2]}`) : 0;
          return isNum(got) && got > 0 ? got : textw(t, args[1], ctx.mono);
        };
        const spaces = [...s.matchAll(/ /g)].map((x) => x.index);
        if (!spaces.length) return w(s);
        const i = spaces.reduce((a, b) => (Math.abs(b - s.length / 2) < Math.abs(a - s.length / 2) ? b : a));
        return Math.max(w(s.slice(0, i).trimEnd()), w(s.slice(i + 1).trimStart()));
      }
      case "upper": return asText(args[0]) === undefined ? undefined : asText(args[0]).toUpperCase();
      case "words": return asText(args[0]) === undefined ? undefined : asText(args[0]).replace(/_+/g, " ").trim();
    }
    if (!args.every(isNum)) return undefined;
    switch (f) {
      case "fmt": return args[0].toFixed(Math.max(0, Math.min(6, Math.floor(args[1]))));
      case "min": return Math.min(...args);
      case "max": return Math.max(...args);
      case "clamp": return Math.min(args[2], Math.max(args[1], args[0]));
      case "abs": return Math.abs(args[0]);
      case "round": return Math.round(args[0]);
      case "floor": return Math.floor(args[0]);
      case "ceil": return Math.ceil(args[0]);
      case "mod": return fin(mod(args[0], args[1]));
      case "sin": return Math.sin(rad(args[0]));
      case "cos": return Math.cos(rad(args[0]));
      case "asin": return fin((Math.asin(args[0]) * 180) / Math.PI);
    }
    return undefined;
  }

  /** Spends from the frame's step budget: every formula part, layer and repeat item costs one. */
  function charge(ctx, n = 1) {
    if ((ctx.steps -= n) < 0) throw new Stop("too slow");
  }
  // A text measured by the page costs this many steps, cached or not: it may be a layout.
  const MEASURE_COST = 10;
  /** One formula's value; undefined is missing. */
  function run(n, scope, ctx) {
    charge(ctx);
    switch (n.k) {
      case "lit": return n.v;
      case "name": return scope[n.n];
      case "neg": { const a = run(n.a, scope, ctx); return isNum(a) ? -a : undefined; }
      case "not": { const a = run(n.a, scope, ctx); return typeof a === "boolean" ? !a : undefined; }
      case "and": case "or": {
        const a = run(n.a, scope, ctx);
        if (typeof a !== "boolean") return undefined;
        if (n.k === "and" ? !a : a) return a;
        const b = run(n.b, scope, ctx);
        return typeof b === "boolean" ? b : undefined;
      }
      case "if": {
        const c = run(n.c, scope, ctx);
        if (typeof c !== "boolean") return undefined;
        return run(c ? n.a : n.b, scope, ctx);
      }
      case "call": return call(n, scope, ctx);
      case "bin": {
        const a = run(n.a, scope, ctx), b = run(n.b, scope, ctx);
        if (a === undefined || b === undefined) return undefined;
        switch (n.op) {
          case "==": return a === b;
          case "!=": return a !== b;
          case "+":
            if (typeof a === "string" || typeof b === "string") {
              const x = asText(a), y = asText(b);
              return x === undefined || y === undefined ? undefined : cut(x + y);
            }
            return isNum(a) && isNum(b) ? fin(a + b) : undefined;
          case "<": case "<=": case ">": case ">=":
            if (!((isNum(a) && isNum(b)) || (typeof a === "string" && typeof b === "string"))) return undefined;
            return n.op === "<" ? a < b : n.op === "<=" ? a <= b : n.op === ">" ? a > b : a >= b;
        }
        if (!isNum(a) || !isNum(b)) return undefined;
        return fin(n.op === "-" ? a - b : n.op === "*" ? a * b : a / b);
      }
    }
    return undefined;
  }

  // ------------------------------------------------------------ checking a file

  const COMMON = ["type", "show", "opacity", "role", "tone", "let", "repeat", "fill", "stroke", "strokeWidth", "filter", "dashes", "ends"];
  const DASHED = ["dash", "dashOffset"];
  const TYPES = {
    group: ["name", "x", "y", "scale", "tilt", "axis", "clip", "mask", "layers"],
    line: ["x1", "y1", "x2", "y2", ...DASHED],
    rect: ["x", "y", "w", "h", "rx", ...DASHED],
    circle: ["cx", "cy", "r", ...DASHED],
    arc: ["cx", "cy", "r", "from", "to", ...DASHED],
    path: ["d", "x", "y", ...DASHED],
    text: ["text", "x", "y", "size", "anchor", "scaleX", "fit", "overlap", "line"],
    row: ["x", "y", "width", "anchor", "gap", "items", "line"],
    trace: ["x0", "x1", "seconds", "y", "amp", "sample", "head", "sweep"],
    icon: ["name", "file", "state", "x", "y", "size"],
  };
  // Keys that hold something other than a formula.
  const NOT_FORMULA = new Set(["type", "let", "repeat", "layers", "d", "fit", "overlap", "line", "items", "gap", "name", "sample", "align", "shorten", "axis", "clip", "mask", "file", "sweep"]);
  const ROW_ITEM = ["type", "text", "size", "anchor", "scaleX", "fit", "overlap", "show", "opacity", "role", "tone", "align", "shorten", "fill"];
  const PRESS_KEYS = ["id", "x", "y", "w", "h", "show", "send", "until", "wait", "tip", "steps", "ring"];
  const TOP_KEYS = ["$schema", "format", "id", "version", "name", "tip", "copiedFrom", "size", "options", "icons", "images", "binds", "tables", "let", "state", "layers", "press", "keyWords"];

  const isObj = (x) => x !== null && typeof x === "object" && !Array.isArray(x);
  function keysOf(o, allowed, at) {
    if (!isObj(o)) throw new FileError(at, "must be an object");
    for (const k of Object.keys(o)) {
      if (BAD_KEYS.has(k)) throw new FileError(`${at}.${k}`, "this key is never allowed");
      if (!allowed.includes(k)) throw new FileError(`${at}.${k.slice(0, 40)}`, "not a key of format 1 here");
    }
  }
  const text = (x, max, at) => {
    if (typeof x !== "string" || x.length > max) throw new FileError(at, `must be text of at most ${max} characters`);
    return x;
  };
  const pathData = (d, at, max = CAPS.pathChars) => {
    if (typeof d !== "string" || d.length > max) throw new FileError(at, `must be path data of at most ${max} characters`);
    const why = pathError(d);
    if (why) throw new FileError(at, `is not plain path data: ${why}`);
    return d;
  };

  // How many numbers each path command takes; A's 4th and 5th are flags.
  const PATH_ARGS = { M: 2, L: 2, H: 1, V: 1, C: 6, S: 4, Q: 4, T: 2, A: 7, Z: 0 };
  /** Why d is not strict SVG path data, or "" when it is. */
  function pathError(d) {
    const toks = [];
    const re = /\s*(?:([MLHVCSQTAZmlhvcsqtaz])|([+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?))\s*,?/y;
    let i = 0;
    while (i < d.length) {
      re.lastIndex = i;
      const m = re.exec(d);
      if (!m || re.lastIndex === i) {
        if (/^\s*$/.test(d.slice(i))) break;
        return `unexpected '${d[i]}' at ${i}`;
      }
      toks.push(m[1] ? { c: m[1] } : { n: m[2] });
      i = re.lastIndex;
    }
    if (!toks.length) return "empty";
    if (!toks[0].c || toks[0].c.toUpperCase() !== "M") return "must start with M";
    let k = 0;
    while (k < toks.length) {
      const cmd = toks[k++].c;
      if (!cmd) return "a number with no command";
      const need = PATH_ARGS[cmd.toUpperCase()];
      if (need === 0) continue;
      let groups = 0;
      while (k < toks.length && toks[k].n !== undefined) {
        for (let j = 0; j < need; j++) {
          const t = toks[k++];
          if (!t || t.n === undefined) return `${cmd} needs ${need} numbers`;
          if (!(Math.abs(Number(t.n)) <= 1e5)) return `the number ${t.n.slice(0, 20)} is past 1e5`;
          if (cmd.toUpperCase() === "A" && (j === 3 || j === 4) && t.n !== "0" && t.n !== "1") return "an arc flag must be 0 or 1";
        }
        groups++;
      }
      if (!groups) return `${cmd} needs ${need} numbers`;
    }
    return "";
  }

  const SHAPE_KEYS = {
    path: ["d"], circle: ["cx", "cy", "r"], ellipse: ["cx", "cy", "rx", "ry"], rect: ["x", "y", "width", "height", "rx", "ry"],
    line: ["x1", "y1", "x2", "y2"], polyline: ["points"], polygon: ["points"], g: ["shapes"],
  };
  // Drawing keys any shape, and an icon state as a whole, may carry.
  const SHAPE_STYLE = ["fill", "stroke", "sw", "cap", "join", "rule", "opacity", "dash", "transform"];
  const CAPS_JOINS = { cap: ["butt", "round", "square"], join: ["miter", "round", "bevel"], rule: ["nonzero", "evenodd"] };
  const SHAPE_PAINT = /^(none|currentColor|#[0-9a-fA-F]{6})$/;
  const iconNum = (x, at) => {
    if (!(isNum(x) && Math.abs(x) <= 1e5)) throw new FileError(at, "must be a number within 1e5");
    return x;
  };
  /** A vector icon as the service sends it: plain geometry only, checked again here. */
  function compileShapes(list, at, depth, count) {
    if (depth > 8) throw new FileError(at, "nested deeper than 8");
    if (!Array.isArray(list)) throw new FileError(at, "must be a list of shapes");
    return list.map((sh, i) => {
      const sat = `${at}[${i}]`;
      if (++count.n > 500) throw new FileError(sat, "more than 500 shapes in one icon");
      if (!isObj(sh) || !own(SHAPE_KEYS, sh.t)) throw new FileError(`${sat}.t`, "must be path, circle, ellipse, rect, line, polyline, polygon or g");
      keysOf(sh, ["t", ...SHAPE_STYLE, ...SHAPE_KEYS[sh.t]], sat);
      const out = shapeStyle(sh, sat, { t: sh.t });
      for (const k of SHAPE_KEYS[sh.t]) {
        if (!own(sh, k)) continue;
        if (k === "d") out.d = pathData(sh.d, `${sat}.d`, Infinity);
        else if (k === "shapes") out.shapes = compileShapes(sh.shapes, `${sat}.shapes`, depth + 1, count);
        else if (k === "points") out.points = numList(sh.points, `${sat}.points`, (n) => n % 2 === 0 && n <= 2000, "must be pairs of numbers");
        else out[k] = iconNum(sh[k], `${sat}.${k}`);
      }
      return out;
    });
  }
  function numList(v, at, sizeOk, why) {
    if (!Array.isArray(v) || !sizeOk(v.length)) throw new FileError(at, why);
    return v.map((x, j) => iconNum(x, `${at}[${j}]`));
  }
  function shapeStyle(sh, at, out) {
    for (const k of ["fill", "stroke"]) {
      if (!own(sh, k)) continue;
      if (typeof sh[k] !== "string" || !SHAPE_PAINT.test(sh[k])) throw new FileError(`${at}.${k}`, "must be none, currentColor or #rrggbb");
      out[k] = sh[k];
    }
    for (const k of ["cap", "join", "rule"]) {
      if (!own(sh, k)) continue;
      if (!CAPS_JOINS[k].includes(sh[k])) throw new FileError(`${at}.${k}`, `must be ${CAPS_JOINS[k].join(", ")}`);
      out[k] = sh[k];
    }
    if (own(sh, "sw")) out.sw = iconNum(sh.sw, `${at}.sw`);
    if (own(sh, "opacity")) {
      if (!(isNum(sh.opacity) && sh.opacity >= 0 && sh.opacity <= 1)) throw new FileError(`${at}.opacity`, "must be 0 to 1");
      out.opacity = sh.opacity;
    }
    if (own(sh, "dash")) out.dash = numList(sh.dash, `${at}.dash`, (n) => n >= 1 && n <= 16, "must be 1 to 16 numbers");
    if (own(sh, "transform")) out.transform = numList(sh.transform, `${at}.transform`, (n) => n === 6, "must be [a, b, c, d, e, f]");
    return out;
  }
  /** The widget's own pictures, by name: a PNG or WebP file in its folder, drawn only as a mask. */
  function compileImages(images) {
    const out = Object.create(null);
    if (images === undefined) return out;
    if (!isObj(images)) throw new FileError("images", "must be an object");
    const names = Object.keys(images);
    if (names.length > 8) throw new FileError("images", "more than 8");
    for (const name of names) {
      const at = `images.${name}`;
      if (!ID.test(name)) throw new FileError(at, "an image name is lower-case letters, digits and dashes");
      if (typeof images[name] !== "string" || !/^[a-z0-9-]{1,60}\.(png|webp)$/.test(images[name])) throw new FileError(at, "must be a .png or .webp file name in the widget's folder");
      out[name] = images[name];
    }
    return out;
  }
  function compileIcons(icons) {
    const out = Object.create(null);
    if (icons === undefined) return out;
    if (!isObj(icons)) throw new FileError("icons", "must be an object");
    const names = Object.keys(icons);
    if (names.length > 16) throw new FileError("icons", "more than 16");
    for (const name of names) {
      const at = `icons.${name}`;
      if (!ID.test(name)) throw new FileError(at, "an icon name is lower-case letters, digits and dashes");
      keysOf(icons[name], ICON_STATES, at);
      if (!own(icons[name], "idle") && !own(icons[name], "off")) throw new FileError(`${at}.idle`, "an icon needs idle or off: every other state falls back to it");
      const states = Object.create(null);
      for (const st of Object.keys(icons[name])) {
        states[st] = iconGeometry(icons[name][st], `${at}.${st}`);
      }
      out[name] = states;
    }
    return out;
  }
  /** One SVG file as the service sends it: its view box, drawing keys and shapes. */
  function iconGeometry(g, at) {
    if (typeof g === "string") throw new FileError(at, "the service has not read this icon file; open the widget through Hardpoint");
    keysOf(g, ["viewBox", "shapes", "fill", "stroke", "sw", "cap", "join", "rule"], at);
    if (!Array.isArray(g.viewBox) || g.viewBox.length !== 4) throw new FileError(`${at}.viewBox`, "must be [x, y, width, height]");
    const viewBox = g.viewBox.map((x, j) => iconNum(x, `${at}.viewBox[${j}]`));
    if (!(viewBox[2] > 0 && viewBox[3] > 0)) throw new FileError(`${at}.viewBox`, "needs a width and height above 0");
    return { viewBox, style: shapeStyle(g, at, {}), shapes: compileShapes(g.shapes, `${at}.shapes`, 1, { n: 0 }) };
  }
  /**
   * A look's own pictures, by image name, drawn over the whole look while it is the image shown:
   * an SVG file as geometry, or a PNG or WebP file the service checked, `{ raster: file }`.
   */
  function compilePictures(images) {
    const out = Object.create(null);
    if (images === undefined) return out;
    if (!isObj(images)) throw new FileError("images", "must be an object");
    const names = Object.keys(images);
    if (names.length > 8) throw new FileError("images", "more than 8");
    for (const name of names) {
      if (!ID.test(name)) throw new FileError(`images.${name}`, "an image name is lower-case letters, digits and dashes");
      const p = images[name];
      if (isObj(p) && own(p, "raster")) {
        if (typeof p.raster !== "string" || !/^[a-z0-9-]{1,60}\.(png|webp)$/.test(p.raster)) throw new FileError(`images.${name}`, "must be a .png or .webp file name in the look's folder");
        out[name] = { raster: p.raster };
      } else out[name] = iconGeometry(p, `images.${name}`);
    }
    return out;
  }
  /**
   * The app's own icons, as the service sends them: { name: geometry }. Each is checked as a file's
   * icon is; one that fails is left out, by name, so a widget falls back to drawing none.
   */
  function appIcons(map) {
    const ok = Object.create(null), refused = [];
    if (!isObj(map)) return { icons: ok, refused };
    for (const name of Object.keys(map)) {
      try {
        ok[name] = compileIcons({ [name]: { idle: map[name] } })[name].idle;
      } catch (e) {
        if (!(e instanceof FileError)) throw e;
        refused.push(name);
      }
    }
    return { icons: ok, refused };
  }
  const BIND_MARKS = [
    ["no_such_field", "UNKNOWN FIELD", "No such field in Hardpoint"],
    ["not_in_game", "NOT IN GAME", "The game does not send this"],
    ["no_set_action", "READ ONLY", "Hardpoint cannot set this"],
  ];
  /** The state an icon draws: its own, else idle, else off. */
  const iconStateOf = (states, st) => (ICON_STATES.includes(st) && own(states, st) ? st : own(states, "idle") ? "idle" : "off");

  /**
   * Checks a widget file and compiles it; the error names its key and the reason.
   * Returns { widget } or { errors: [{ key, reason }] }.
   */
  function compile(def) {
    try {
      return { widget: compileFile(def) };
    } catch (e) {
      if (e instanceof FileError) return { errors: [{ key: e.key, reason: e.reason }] };
      throw e;
    }
  }

  function compileFile(def, env) {
    if (!isObj(def)) throw new FileError("file", "must be a JSON object");
    if (!own(def, "format")) throw new FileError("format", `is required; this Hardpoint reads format ${FORMAT}`);
    if (isNum(def.format) && def.format > FORMAT) throw new FileError("format", `made for a newer Hardpoint (format ${def.format}); this one reads format ${FORMAT}`);
    if (def.format !== FORMAT) throw new FileError("format", `must be ${FORMAT}`);
    keysOf(def, TOP_KEYS, "file");
    if (typeof def.id !== "string" || !ID.test(def.id)) throw new FileError("id", "must be 1 to 40 lower-case letters, digits or dashes");
    const w = {
      id: def.id, name: text(def.name, 40, "name"), tip: text(def.tip, 200, "tip"),
      version: own(def, "version") ? text(def.version, 20, "version") : "",
      size: { w: 4, h: 3 }, slots: 0, layerCount: 0, animated: false, pressCap: env && env.pressCap ? env.pressCap : CAPS.press,
    };
    if (own(def, "copiedFrom")) {
      keysOf(def.copiedFrom, ["id", "version"], "copiedFrom");
      if (typeof def.copiedFrom.id !== "string" || !ID.test(def.copiedFrom.id)) throw new FileError("copiedFrom.id", "must be a widget id");
      w.copiedFrom = { id: def.copiedFrom.id, version: text(def.copiedFrom.version, 20, "copiedFrom.version") };
    }
    if (own(def, "size")) {
      keysOf(def.size, ["w", "h"], "size");
      for (const k of ["w", "h"]) if (!Number.isInteger(def.size[k]) || def.size[k] < 1 || def.size[k] > 24) throw new FileError(`size.${k}`, "must be a whole number of cells, 1 to 24");
      w.size = { w: def.size.w, h: def.size.h };
    }
    w.options = { orientation: "horizontal", iconColours: "theme" };
    w.numbers = new Map();
    if (own(def, "options")) {
      if (!isObj(def.options)) throw new FileError("options", "must be an object");
      for (const k of Object.keys(def.options)) {
        if (isObj(def.options[k]) && !own(OPTIONS, k)) { w.numbers.set(k, numberOption(def.options[k], k)); continue; }
        if (!own(OPTIONS, k)) throw new FileError(`options.${k.slice(0, 40)}`, `not an option of format 1: ${Object.keys(OPTIONS).join(", ")}, or a number option`);
        if (!OPTIONS[k].includes(def.options[k])) throw new FileError(`options.${k}`, `must be ${OPTIONS[k].join(" or ")}`);
        // A file may suggest an orientation; only the player turns on the file's own colours.
        if (k !== "iconColours") w.options[k] = def.options[k];
      }
    }
    w.icons = compileIcons(def.icons);
    w.images = compileImages(def.images);
    const scope = new Map(LAYOUT.map((n) => [n, "value"]));
    for (const k of w.numbers.keys()) declare(scope, k, "value", `options.${k}`);
    w.binds = compileBinds(def.binds, scope);
    if (env) addSlot(w, env, scope);
    w.bindNames = new Set(w.binds.map((b) => b.name));
    w.tables = compileTables(def.tables, scope);
    if (own(def, "let") && !isObj(def.let)) throw new FileError("let", "must be an object");
    const top = Object.assign(Object.create(null), own(def, "let") ? def.let : {});
    if (own(def, "state")) {
      if (own(top, "state")) throw new FileError("let.state", "the state is the top-level key 'state'");
      top.state = def.state;
    }
    const slotLets = env ? compileLets(env.derived, scope, "slot", w) : [];
    // A format 3 type's live fields, made by the engine from its controls, so not held to a file's cap.
    if (env && env.f3) {
      for (const n of env.f3.runtime) declare(scope, n, "value", "controls");
      slotLets.push(...compileLets(env.f3.lets, scope, "controls", w, Infinity));
    }
    const boxLets = env && env.textBoxes ? compileBoxLets(env.textBoxes, scope, w) : [];
    w.lets = [...slotLets, ...boxLets, ...compileLets(top, scope, "let", w)];
    w.hasState = own(def, "state");
    if (!Array.isArray(def.layers)) throw new FileError("layers", "must be a list");
    w.keys = [];
    w.groupNames = new Set();
    w.pictures = compilePictures(env ? env.pictures : undefined);
    if (env && env.image !== undefined) w.imageF = formula(env.image, scope, "image", w);
    w.layers = def.layers.map((l, i) => compileLayer(l, scope, `layers[${i}]`, 1, w, []));
    // The shown state's picture lies under everything the look draws.
    if (Object.keys(w.pictures).length) w.layers.unshift({ type: "picture", at: "images", id: ++w.layerCount, f: {}, lets: [] });
    if (env && env.textBoxes) w.layers.push(...env.textBoxes.flatMap((B, i) => (B.placed ? [compileBox(B, scope, w, `textBoxes[${i}]`)] : [])));
    w.press = compilePress(def.press, scope, w);
    if (env && env.pressEach) w.press.push(...compilePressEach(env.pressEach, scope, w, env.positions));
    if (w.press.length > w.pressCap) throw new FileError("pressEach", `more than ${w.pressCap} press areas with one per position`);
    if (w.keys.length) keyModule().link(w.keys, new Set(w.press.map((P) => P.id)), (k, why) => { throw new FileError(k, why); });
    if (own(def, "keyWords")) {
      if (!w.keys.length) throw new FileError("keyWords", "is for a widget with keys");
      w.keyWords = keyModule().keyWords(def, (k, why) => { throw new FileError(k, why); });
    }
    const known = new Map();
    for (const [name, tree] of w.lets) known.set(name, readsOf([tree], known, w));
    w.layerReads = w.layers.map((L) => layerReads(L, known, w).binds);
    for (const [i, P] of w.press.entries()) {
      for (const k of ["x", "y", "w", "h", "show"]) {
        const tree = k === "show" ? P.show : P.f[k];
        if (tree && readsOf([tree], known, w).clock) throw new FileError(`press[${i}].${k}`, "a press area may not move or appear with the clock (phase, smooth, step, waiting), so what a press sends never changes under the finger");
      }
    }
    return w;
  }

  // ------------------------------------------------------------ what a formula depends on

  const CLOCK_NAMES = new Set(["step", "stepArea", "waiting"]);
  const CLOCK_FUNCTIONS = new Set(["phase", "smooth", "peak"]);
  /**
   * The binds some formulas read and whether they follow the clock, through every name they use:
   * `known` holds what each let (and a repeat's item names) depends on.
   */
  function readsOf(trees, known, w) {
    const binds = new Set();
    let clock = false;
    const walk = (n) => {
      if (n.k === "call" && CLOCK_FUNCTIONS.has(n.f)) clock = true;
      if (n.k === "name") {
        if (CLOCK_NAMES.has(n.n)) clock = true;
        if (w.bindNames.has(n.n)) binds.add(n.n);
        const via = known.get(n.n) || known.get(n.n.split(".")[0]);
        if (via) {
          for (const b of via.binds) binds.add(b);
          clock = clock || via.clock;
        }
      }
      for (const c of [n.a, n.b, n.c, ...(n.args || [])]) if (c) walk(c);
    };
    for (const t of trees) if (t) walk(t);
    return { binds, clock };
  }
  /** What a layer and everything inside it reads. */
  function layerReads(L, outer, w) {
    const known = new Map(outer);
    const trees = [];
    if (L.repeat) {
      if (L.repeat.each) known.set(L.repeat.as, { binds: new Set([L.repeat.each]), clock: false });
      else trees.push(L.repeat.from, L.repeat.to, L.repeat.step);
    }
    for (const [name, tree] of [...(L.lets || []), ...(L.sampleLets || [])]) known.set(name, readsOf([tree], known, w));
    if (L.type === "key") L.meaningBinds = L.f.meaning ? readsOf([L.f.meaning], known, w).binds : new Set();
    trees.push(...Object.values(L.f), L.sample, ...(L.mask ? Object.values(L.mask.f) : []));
    for (const I of L.items || []) trees.push(...Object.values(I.f));
    const reads = readsOf(trees, known, w);
    for (const K of L.layers || []) for (const b of layerReads(K, known, w).binds) reads.binds.add(b);
    return reads;
  }

  function declare(scope, name, kind, at) {
    if (typeof name !== "string" || !(NAME.test(name.replace(/\.[A-Za-z_][A-Za-z0-9_]*$/, "")) || PANEL_FIELD.test(name) || F3_NAME.test(name)) || RESERVED.has(name)) throw new FileError(at, `'${String(name).slice(0, 40)}' is not a plain name`);
    if (KEPT_FOR_APP.test(name)) throw new FileError(at, `names starting app_ or _ are kept for Hardpoint ('${name}')`);
    if (scope.has(name)) throw new FileError(at, `the name '${name}' is already used`);
    scope.set(name, kind);
  }

  /** A number the player sets on the board (draft): its default, range, step and label. */
  function numberOption(o, name) {
    const at = `options.${name}`;
    // The board keeps it under this name, and the service checks the same rule.
    if (!/^[A-Za-z][A-Za-z0-9_]{0,31}$/.test(name) || name.startsWith("app_") || RESERVED.has(name)) {
      throw new FileError(at, "a number option's name is a plain name starting with a letter, not app_");
    }
    keysOf(o, ["number", "min", "max", "step", "label"], at);
    const num = (k) => {
      if (typeof o[k] !== "number" || !(Math.abs(o[k]) <= 1e6)) throw new FileError(`${at}.${k}`, "must be a number, at most 1e6 either side");
      return o[k];
    };
    const min = num("min"), max = num("max"), dflt = num("number");
    if (!(min < max)) throw new FileError(`${at}.max`, "must be above min");
    if (dflt < min || dflt > max) throw new FileError(`${at}.number`, "the default must be between min and max");
    const step = own(o, "step") ? num("step") : undefined;
    if (step !== undefined && !(step > 0)) throw new FileError(`${at}.step`, "must be above 0");
    return { number: dflt, min, max, step, label: own(o, "label") ? text(o.label, 40, `${at}.label`) : name };
  }
  /** A number option as the board holds it, else the file's default. */
  const playerNumber = (opt, lay, k) => {
    const v = lay.options && own(lay.options, k) ? lay.options[k] : undefined;
    return isNum(v) && v >= opt.min && v <= opt.max ? v : opt.number;
  };

  function compileBinds(binds, scope) {
    const out = [];
    if (binds === undefined) return out;
    if (!isObj(binds)) throw new FileError("binds", "must be an object");
    const names = Object.keys(binds);
    if (names.length > CAPS.binds) throw new FileError("binds", `more than ${CAPS.binds}`);
    for (const name of names) {
      const at = `binds.${name}`;
      const b = binds[name];
      if (isObj(b) && own(b, "value")) {
        keysOf(b, ["value", "as"], at);
        if (typeof b.value !== "string" || !/^[a-z0-9_.]{1,64}$/.test(b.value)) throw new FileError(`${at}.value`, "must be a value id");
        const as = own(b, "as") ? b.as : "number";
        if (!VALUE_AS.has(as)) throw new FileError(`${at}.as`, `must be one of ${[...VALUE_AS].join(", ")}`);
        declare(scope, name, as === "scale" ? "list:scale" : "value", at);
        out.push({ name, value: b.value, as });
      } else if (isObj(b) && own(b, "mode")) {
        keysOf(b, ["mode", "as"], at);
        if (typeof b.mode !== "string" || !MODE_ID.test(b.mode)) throw new FileError(`${at}.mode`, "must be a mode or toggle id");
        if (!MODE_AS.has(b.as)) throw new FileError(`${at}.as`, `must be one of ${[...MODE_AS].join(", ")}`);
        declare(scope, name, "value", at);
        out.push({ name, mode: b.mode, as: b.as });
      } else if (isObj(b) && own(b, "list")) {
        keysOf(b, ["list"], at);
        if (!own(LIST_FIELDS, b.list)) throw new FileError(`${at}.list`, `must be one of ${Object.keys(LIST_FIELDS).join(", ")}`);
        declare(scope, name, `list:${b.list}`, at);
        out.push({ name, list: b.list });
      } else throw new FileError(at, "must be { value }, { mode, as } or { list }");
    }
    return out;
  }

  function scalar(x, at, numbersOnly) {
    if (typeof x === "string" && !numbersOnly) return text(x, CAPS.text, at);
    if (isNum(x) && Math.abs(x) <= CAPS.number) return x;
    throw new FileError(at, `must be ${numbersOnly ? "" : "text or "}a number within ${CAPS.number}`);
  }
  function compileTables(tables, scope) {
    const out = Object.create(null);
    if (tables === undefined) return out;
    if (!isObj(tables)) throw new FileError("tables", "must be an object");
    const names = Object.keys(tables);
    if (names.length > CAPS.tables) throw new FileError("tables", `more than ${CAPS.tables}`);
    for (const name of names) {
      const at = `tables.${name}`;
      const t = tables[name];
      if (!Array.isArray(t) && !isObj(t)) throw new FileError(at, "must be an object or a list");
      if ((Array.isArray(t) ? t.length : Object.keys(t).length) > CAPS.tableEntries) throw new FileError(at, `more than ${CAPS.tableEntries} entries`);
      if (Array.isArray(t) && t.length && Array.isArray(t[0])) {
        const pts = t.map((p, i) => {
          if (!Array.isArray(p) || p.length !== 2) throw new FileError(`${at}[${i}]`, "a point must be [x, y]");
          return [scalar(p[0], `${at}[${i}][0]`, true), scalar(p[1], `${at}[${i}][1]`, true)];
        });
        for (let i = 1; i < pts.length; i++) if (pts[i][0] < pts[i - 1][0]) throw new FileError(`${at}[${i}]`, "x must not go down");
        declare(scope, name, "points", at);
        out[name] = pts;
        continue;
      }
      const obj = Object.create(null);
      if (Array.isArray(t)) t.forEach((v, i) => { obj[String(i)] = scalar(v, `${at}[${i}]`); });
      else {
        for (const k of Object.keys(t)) {
          if (BAD_KEYS.has(k)) throw new FileError(`${at}.${k}`, "this key is never allowed");
          if (k.length > 40) throw new FileError(`${at}.${k.slice(0, 40)}`, "a key is at most 40 characters");
          obj[k] = scalar(t[k], `${at}.${k}`);
        }
      }
      declare(scope, name, "table", at);
      out[name] = obj;
    }
    return out;
  }

  /** A formula checked against the names in scope. */
  function formula(src, scope, at, w) {
    let tree;
    if (typeof src === "number") {
      if (!(Math.abs(src) <= CAPS.number)) throw new FileError(at, `must be a number within ${CAPS.number}`);
      tree = { k: "lit", v: src };
    } else if (typeof src === "boolean") tree = { k: "lit", v: src };
    else {
      try { tree = parse(src); } catch (e) { throw new FileError(at, e.message); }
    }
    checkNames(tree, scope, at, w);
    return tree;
  }
  function checkNames(n, scope, at, w) {
    if (n.k === "name") {
      const kind = scope.get(n.n);
      if (!kind) throw new FileError(at, `no name '${n.n}' here`);
      if (kind !== "value") throw new FileError(at, `'${n.n}' is a ${kind.split(":")[0]}; only a function that reads one can use it`);
      return;
    }
    if (n.k === "call") {
      const need = FUNCS[n.f][2];
      n.args.forEach((a, i) => {
        if (i === 0 && need) {
          const kind = a.k === "name" && scope.get(a.n);
          const ok = need === "list" ? Boolean(kind && kind.startsWith("list:")) : kind === need;
          if (!ok) throw new FileError(at, `${n.f} needs the name of a ${need === "points" ? "points table" : need} first`);
        } else checkNames(a, scope, at, w);
      });
      if (n.f === "phase" || n.f === "smooth" || n.f === "peak") { n.slot = w.slots++; w.animated = true; }
      return;
    }
    for (const c of [n.a, n.b, n.c]) if (c) checkNames(c, scope, at, w);
  }

  /** Named formulas, put in the order they need each other; a loop is refused. */
  function compileLets(lets, scope, at, w, cap = CAPS.lets) {
    if (lets === undefined) return [];
    if (!isObj(lets)) throw new FileError(at, "must be an object");
    const names = Object.keys(lets);
    if (names.length > cap) throw new FileError(at, `more than ${CAPS.lets} entries`);
    for (const name of names) declare(scope, name, "value", `${at}.${name}`);
    const trees = new Map(names.map((name) => [name, formula(lets[name], scope, `${at}.${name}`, w)]));
    const out = [];
    const seen = new Map();
    const visit = (name, chain) => {
      if (seen.get(name) === "done") return;
      if (seen.get(name) === "busy") throw new FileError(`${at}.${name}`, `needs itself (${[...chain, name].join(" -> ")})`);
      seen.set(name, "busy");
      for (const dep of namesIn(trees.get(name))) if (trees.has(dep)) visit(dep, [...chain, name]);
      seen.set(name, "done");
      out.push([name, trees.get(name)]);
    };
    for (const name of names) visit(name, []);
    return out;
  }

  /** `parents`: the raw groups this layer sits in, outermost first (a key refuses some of them). */
  function compileLayer(l, outer, at, depth, w, parents) {
    if (depth > CAPS.layerDepth) throw new FileError(at, `layers nested deeper than ${CAPS.layerDepth}`);
    if (++w.layerCount > CAPS.layers) throw new FileError(at, `more than ${CAPS.layers} layers`);
    if (!isObj(l)) throw new FileError(at, "a layer must be an object");
    if (l.type === "key") return compileKey(l, outer, at, w, parents);
    if (!own(TYPES, l.type)) throw new FileError(`${at}.type`, `'${String(l.type).slice(0, 40)}' is not a layer type of format 1`);
    keysOf(l, [...COMMON, ...TYPES[l.type]], at);
    if (l.type === "trace" && own(l, "repeat")) throw new FileError(`${at}.repeat`, "a trace cannot repeat");
    const scope = new Map(outer);
    const L = { type: l.type, at, id: w.layerCount, f: {} };
    if (own(l, "repeat")) L.repeat = compileRepeat(l.repeat, outer, scope, `${at}.repeat`, w);
    // A trace's own let is read per sample, the rest once per frame or item.
    if (l.type === "trace") {
      L.sampleLets = compileLets(l.let, scope, `${at}.let`, w);
      if (!own(l, "sample")) throw new FileError(`${at}.sample`, "is required");
      L.sample = formula(l.sample, scope, `${at}.sample`, w);
      if (own(l, "sweep") && typeof l.sweep !== "boolean") throw new FileError(`${at}.sweep`, "must be true or false");
      L.sweep = l.sweep === true;
      L.lets = [];
      w.animated = true;
    } else L.lets = compileLets(l.let, scope, `${at}.let`, w);
    if (own(l, "dash") && own(l, "dashes")) throw new FileError(`${at}.dashes`, "a layer has a lit length (dash) or a dash pattern (dashes), not both");
    for (const k of Object.keys(l)) if (!NOT_FORMULA.has(k)) L.f[k] = formula(l[k], scope, `${at}.${k}`, w);
    if (l.type === "group") {
      if (!Array.isArray(l.layers)) throw new FileError(`${at}.layers`, "must be a list");
      if (own(l, "name")) {
        if (typeof l.name !== "string" || !IMAGE_NAME.test(l.name)) throw new FileError(`${at}.name`, "a group's name is 1 to 40 letters, digits, dashes or underscores");
        L.name = l.name;
        w.groupNames.add(l.name);
      }
      if (own(l, "axis") && l.axis !== "x" && l.axis !== "y") throw new FileError(`${at}.axis`, "must be \"x\" or \"y\"");
      if (own(l, "tilt") && !own(l, "axis")) throw new FileError(`${at}.axis`, "a tilt needs its axis");
      L.axis = l.axis;
      if (own(l, "clip")) L.clip = pathData(l.clip, `${at}.clip`);
      if (own(l, "mask")) {
        keysOf(l.mask, ["image", "x", "y", "w", "h"], `${at}.mask`);
        if (!own(w.images, l.mask.image)) throw new FileError(`${at}.mask.image`, "must be one of the widget's images");
        L.mask = { image: l.mask.image, f: {} };
        for (const k of ["x", "y", "w", "h"]) {
          if (!own(l.mask, k)) throw new FileError(`${at}.mask.${k}`, "is required");
          L.mask.f[k] = formula(l.mask[k], scope, `${at}.mask.${k}`, w);
        }
      }
      L.layers = l.layers.map((c, i) => compileLayer(c, scope, `${at}.layers[${i}]`, depth + 1, w, [...parents, l]));
    }
    if (l.type === "path") L.d = pathData(l.d, `${at}.d`);
    // A widget's own icon is named by file, the app's by name, so one never stands in for the other.
    if (l.type === "icon") {
      if (own(l, "name") === own(l, "file")) throw new FileError(at, "an icon needs either name (the app's) or file (the widget's own)");
      // One icon, or one per state: `state` picks the entry, falling back to idle, then off.
      const choice = (v, k, ok, why) => {
        if (typeof v === "string" || !isObj(v)) {
          if (!ok(v)) throw new FileError(`${at}.${k}`, why(v));
          return { [k]: v, map: Object.assign(Object.create(null), { idle: v }) };
        }
        keysOf(v, ICON_STATES, `${at}.${k}`);
        if (!own(v, "idle") && !own(v, "off")) throw new FileError(`${at}.${k}`, "an icon per state needs idle or off: every other state falls back to it");
        const map = Object.create(null);
        for (const st of Object.keys(v)) {
          if (!ok(v[st])) throw new FileError(`${at}.${k}.${st}`, why(v[st]));
          map[st] = v[st];
        }
        return { map };
      };
      if (own(l, "name")) {
        const c = choice(l.name, "name", (n) => typeof n === "string" && ID.test(n), () => "must be one of the app's icon names");
        L.icon = c.name;
        L.names = c.map;
      } else {
        const c = choice(l.file, "file", (n) => typeof n === "string" && own(w.icons, n), (n) => `the widget has no icon '${String(n).slice(0, 40)}'`);
        L.file = c.file;
        L.files = c.map;
      }
    }
    if (l.type === "text") compileFit(l, L, scope, at, w);
    if (l.type === "row" && own(l, "line")) compileLine(l, L, at);
    if (l.type === "row") {
      if (own(l, "gap") && typeof l.gap === "string") L.gapF = formula(l.gap, scope, `${at}.gap`, w);
      else if (own(l, "gap") && !(isNum(l.gap) && l.gap >= 0 && l.gap <= 100)) throw new FileError(`${at}.gap`, "must be a number of px, 0 to 100, or a formula");
      L.gap = own(l, "gap") && isNum(l.gap) ? l.gap : 6;
      if (!Array.isArray(l.items) || l.items.length > 8) throw new FileError(`${at}.items`, "must be a list of up to 8 texts");
      L.items = l.items.map((it, i) => {
        const iat = `${at}.items[${i}]`;
        keysOf(it, ROW_ITEM, iat);
        if (it.type !== "text") throw new FileError(`${iat}.type`, "a row holds texts");
        if (own(it, "align") && it.align !== "start" && it.align !== "end") throw new FileError(`${iat}.align`, "must be start or end");
        if (own(it, "shorten") && typeof it.shorten !== "boolean") throw new FileError(`${iat}.shorten`, "must be true or false");
        const I = { type: "text", at: iat, f: {}, end: it.align === "end", shorten: it.shorten === true };
        for (const k of Object.keys(it)) if (!NOT_FORMULA.has(k)) I.f[k] = formula(it[k], scope, `${iat}.${k}`, w);
        compileFit(it, I, scope, iat, w);
        return I;
      });
    }
    return L;
  }
  function compileFit(l, L, scope, at, w) {
    if (own(l, "fit")) {
      keysOf(l.fit, ["width", "lines"], `${at}.fit`);
      L.fit = formula(l.fit.width, scope, `${at}.fit.width`, w);
      if (own(l.fit, "lines")) {
        if (l.fit.lines !== 1 && l.fit.lines !== 2) throw new FileError(`${at}.fit.lines`, "must be 1 or 2");
        L.fitLines = l.fit.lines;
      }
    }
    if (own(l, "overlap")) {
      if (l.overlap !== "skip") throw new FileError(`${at}.overlap`, "must be \"skip\"");
      L.skip = true;
    }
    if (own(l, "line")) compileLine(l, L, at);
  }
  function compileLine(l, L, at) {
    if (!isNum(l.line) || l.line < 1 || l.line > 3) throw new FileError(`${at}.line`, "must be a number from 1 to 3");
    L.line = l.line;
  }

  function compileRepeat(r, outer, scope, at, w) {
    if (!isObj(r)) throw new FileError(at, "must be an object");
    if (own(r, "each")) {
      keysOf(r, ["each", "as", "index"], at);
      const kind = outer.get(r.each);
      if (!kind || !kind.startsWith("list:")) throw new FileError(`${at}.each`, "must name a list bind");
      if (typeof r.as !== "string" || !NAME.test(r.as) || RESERVED.has(r.as) || KEPT_FOR_APP.test(r.as)) throw new FileError(`${at}.as`, "must be a plain name, not starting app_ or _");
      const fields = (w.listFields && w.listFields[kind.slice(5)]) || LIST_FIELDS[kind.slice(5)];
      for (const f of fields) declare(scope, `${r.as}.${f}`, "value", `${at}.as`);
      if (own(r, "index")) declare(scope, r.index, "value", `${at}.index`);
      return { each: r.each, as: r.as, fields, index: r.index };
    }
    keysOf(r, ["as", "from", "to", "step"], at);
    for (const k of ["from", "to", "step"]) if (!own(r, k)) throw new FileError(`${at}.${k}`, "is required");
    const R = { as: r.as, from: formula(r.from, outer, `${at}.from`, w), to: formula(r.to, outer, `${at}.to`, w), step: formula(r.step, outer, `${at}.step`, w) };
    declare(scope, r.as, "value", `${at}.as`);
    return R;
  }

  /** A key tile: the key module owns its keys and rules; the engine gives it formulas and its place. */
  function compileKey(l, outer, at, w, parents) {
    const KEY = keyModule();
    if (!KEY) throw new FileError(`${at}.type`, "a key layer needs the app's key module");
    const fail = (k, why) => { throw new FileError(k, why); };
    const L = Object.assign({ f: {}, lets: [] }, KEY.compile(l, at, { formula: (src, k) => formula(src, outer, k, w), icons: w.icons, parents, fail }), { type: "key", at, id: w.layerCount });
    w.keys.push(L);
    return L;
  }

  function compilePress(list, scope, w) {
    if (list === undefined) return [];
    if (!Array.isArray(list)) throw new FileError("press", "must be a list");
    if (list.length > w.pressCap) throw new FileError("press", `more than ${w.pressCap} areas`);
    const ids = new Set();
    return list.map((p, i) => {
      const at = `press[${i}]`;
      keysOf(p, PRESS_KEYS, at);
      if (typeof p.id !== "string" || !NAME.test(p.id) || RESERVED.has(p.id)) throw new FileError(`${at}.id`, "must be a plain name");
      if (ids.has(p.id)) throw new FileError(`${at}.id`, `'${p.id}' is used twice`);
      ids.add(p.id);
      const P = { id: p.id, f: {} };
      for (const k of ["x", "y", "w", "h"]) {
        if (!own(p, k)) throw new FileError(`${at}.${k}`, "is required");
        P.f[k] = formula(p[k], scope, `${at}.${k}`, w);
      }
      if (own(p, "show")) P.show = formula(p.show, scope, `${at}.show`, w);
      if (own(p, "ring")) {
        keysOf(p.ring, ["x", "y"], `${at}.ring`);
        P.ring = { x: formula(p.ring.x, scope, `${at}.ring.x`, w), y: formula(p.ring.y, scope, `${at}.ring.y`, w) };
      }
      if (own(p, "until")) P.until = formula(p.until, scope, `${at}.until`, w);
      if (own(p, "wait") && !(isNum(p.wait) && p.wait >= 0 && p.wait <= 10)) throw new FileError(`${at}.wait`, "must be seconds, 0 to 10");
      P.wait = own(p, "wait") ? p.wait : 0;
      if (own(p, "tip")) P.tip = text(p.tip, 200, `${at}.tip`);
      P.steps = {};
      if (own(p, "steps")) {
        keysOf(p.steps, STEPS, `${at}.steps`);
        for (const k of Object.keys(p.steps)) {
          if (!(isNum(p.steps[k]) && p.steps[k] >= 0 && p.steps[k] <= 5000)) throw new FileError(`${at}.steps.${k}`, "must be ms, 0 to 5000");
          P.steps[k] = p.steps[k];
        }
      }
      const s = p.send;
      if (w.v2) P.send = sendOf2(s, `${at}.send`);
      else if (isObj(s) && own(s, "action")) {
        keysOf(s, ["action"], `${at}.send`);
        if (typeof s.action !== "string" || !/^[A-Za-z0-9_]{1,80}$/.test(s.action)) throw new FileError(`${at}.send.action`, "must be a game action name");
        P.send = { action: s.action };
      } else if (isObj(s) && own(s, "state")) {
        keysOf(s, ["state", "position"], `${at}.send`);
        if (typeof s.state !== "string" || !MODE_ID.test(s.state)) throw new FileError(`${at}.send.state`, "must be a mode or toggle id");
        if (typeof s.position !== "string" || !/^[a-z0-9_]{1,40}$/.test(s.position)) throw new FileError(`${at}.send.position`, "must be a position name");
        P.send = { state: s.state, position: s.position };
      } else throw new FileError(`${at}.send`, "must be { action } or { state, position }");
      return P;
    });
  }

  // ------------------------------------------------------------ format 2: a look reads its slot

  const LOOK_KEYS = ["name", "tip", "fits", "needs", "size", "min", "options", "icons", "images", "image", "masks", "tables", "let", "state", "layers", "press", "pressEach", "keyWords", "pressedMs", "textBoxes"];
  // As the service's press types name an image.
  const IMAGE_NAME = /^[A-Za-z0-9_-]{1,40}$/;
  const SLOT_POSITION_FIELDS = ["name", "label", "settable", "reported"];
  const SLOT_LIVE = ["slot.value", "slot.text", "slot.tone", "slot.scaled", "slot.fraction", "slot.lamp", "slot.on", "slot.movingTo", "slot.raw", "slot.spooled", "slot.items", "slot.count", "slot.press", "slot.image", "slot.scale", "slot.step"];
  const LOOK_OPTION_KINDS = { text: true, positions: true, range: true };
  // What a press may send in a format 2 look; the service resolves each from the catalog.
  function sendOf2(s, at) {
    // A panel's slot by name, with the send it makes there: its action unless another is given.
    if (isObj(s) && typeof s.slot === "string" && s.slot !== "action" && Object.keys(s).length <= 2) {
      if (!/^[a-z][a-z0-9_]{0,31}$/.test(s.slot)) throw new FileError(`${at}.slot`, "names one of the panel's slots");
      const rest = Object.fromEntries(Object.entries(s).filter(([k]) => k !== "slot"));
      if (!Object.keys(rest).length || rest.action === true) return { slot: s.slot };
      const inner = sendOf2(rest, at);
      if (inner.slot) throw new FileError(at, "a panel slot's send is its action, { set }, { toggle: true } or { next: true }");
      return { slot: s.slot, ...inner };
    }
    const one = isObj(s) && Object.keys(s).length === 1 ? Object.keys(s)[0] : "";
    if (one === "slot" && s.slot === "action") return { slot: "action" };
    if (one === "toggle" && s.toggle === true) return { toggle: true };
    if (one === "next" && s.next === true) return { next: true };
    if (one === "set" && typeof s.set === "string" && /^'?[a-z0-9_]{1,40}'?$|^[A-Za-z_][A-Za-z0-9_]*\.name$/.test(s.set)) return { set: s.set.replace(/'/g, "") };
    throw new FileError(at, "must be { slot: 'action' }, { set }, { toggle: true } or { next: true }, or on a panel { slot: <slot name> } with one of those; a format 2 look never names an action");
  }

  /** One press area per shown position, laid out once, so an area never moves under a finger. */
  function compilePressEach(e, scope, w, positions) {
    const at = "pressEach";
    keysOf(e, ["each", "as", "index", "show", "x", "y", "w", "h", "send", "until", "wait", "tip", "steps", "ring"], at);
    if (e.each !== "slot.positions") throw new FileError(`${at}.each`, "must be slot.positions");
    if (typeof e.as !== "string" || !NAME.test(e.as) || RESERVED.has(e.as) || KEPT_FOR_APP.test(e.as)) throw new FileError(`${at}.as`, "must be a plain name");
    const inner = new Map(scope);
    for (const f of SLOT_POSITION_FIELDS) declare(inner, `${e.as}.${f}`, "value", `${at}.as`);
    if (own(e, "index")) declare(inner, e.index, "value", `${at}.index`);
    const area = { x: e.x, y: e.y, w: e.w, h: e.h, show: e.show, until: e.until, wait: e.wait, tip: e.tip, steps: e.steps, send: e.send, ring: e.ring };
    for (const k of Object.keys(area)) if (area[k] === undefined) delete area[k];
    return positions.map((p, i) => {
      const [P] = compilePress([Object.assign({ id: `${e.as}_${p.name}` }, area)], inner, w);
      P.consts = Object.create(null);
      for (const f of SLOT_POSITION_FIELDS) P.consts[`${e.as}.${f}`] = p[f];
      if (own(e, "index")) P.consts[e.index] = i;
      if (P.send.set !== undefined && /\.name$/.test(P.send.set)) P.send = { ...P.send, set: p.name };
      return P;
    });
  }

  /** The slot's names: live binds by the widget's type, the catalog's constants, lists and derived names. */
  function addSlot(w, env, scope) {
    w.v2 = true;
    w.listFields = Object.create(null);
    w.consts = Object.create(null);
    for (const b of env.binds) {
      declare(scope, b.name, b.list ? `list:${b.name}` : b.as === "scale" ? "list:scale" : "value", "slot");
      if (b.list) w.listFields[b.name] = b.fields;
      w.binds.push(b);
    }
    for (const [name, v] of Object.entries(env.consts)) {
      declare(scope, name, Array.isArray(v) ? `list:${name}` : "value", "slot");
      // An empty scale where the type has none reads as a scale does.
      if (Array.isArray(v)) w.listFields[name] = /\.scale$/.test(name) ? LIST_FIELDS.scale : SLOT_POSITION_FIELDS;
      w.consts[name] = Array.isArray(v) ? v.map((p) => item(p)) : v;
    }
  }

  const cutText = (x) => (typeof x === "string" ? x.slice(0, 40) : undefined);
  /** A state's text: its position's catalog label (gear: DOWN), else the position's own name. */
  const POSITION_TEXT = (otherwise) => "known(slot.value) ? (known(find(slot.positionsAll, 'name', slot.value)) ? upper(at(slot.positionsAll, find(slot.positionsAll, 'name', slot.value), 'label')) : upper(slot.value)) : " + otherwise;

  /**
   * The slot's live reads. A look with a press type (plan 1e) also reads the state the service
   * shows for it, `slot.press` ('' for the null state) and its image `slot.image`; with sides, the
   * sides are its positions and `slot.value` is the side shown.
   */
  function slotBinds(slot) {
    const out = dataBinds(slot);
    if (typeof slot.press !== "string") return out;
    const p = (name, as) => ({ name, press: slot.press, as });
    const binds = slot.sided ? out.binds.filter((b) => b.name !== "slot.value").concat([p("slot.value", "side")]) : out.binds;
    return { binds: binds.concat([p("slot.press", "state"), p("slot.image", "image")]), derived: out.derived };
  }

  /** The slot's live reads for each type of data; derived names are formulas over them. */
  function dataBinds(slot) {
    const v = (name, as) => ({ name, value: slot.of, as });
    const m = (name, as) => ({ name, mode: slot.of, as });
    switch (slot.type) {
      case "number": return { binds: [v("slot.value", "number"), v("slot.text", "text"), v("slot.tone", "tone"), v("slot.scaled", "scaled"), v("slot.fraction", "fraction"), v("slot.lamp", "lamp"), v("slot.scale", "scale")], derived: {} };
      case "flag": return { binds: [v("slot.value", "on"), v("slot.text", "text"), v("slot.tone", "tone"), v("slot.lamp", "lamp")], derived: { "slot.on": "slot.value" } };
      case "text": case "state": return { binds: [v("slot.value", "text"), v("slot.tone", "tone"), v("slot.lamp", "lamp")], derived: { "slot.text": "slot.value" } };
      case "switch": return { binds: [m("slot.value", "position"), m("slot.movingTo", "movingTo"), m("slot.raw", "raw"), m("slot.spooled", "spooled")], derived: { "slot.on": "known(slot.value) ? slot.value == 'on' : missing", "slot.text": POSITION_TEXT("missing"), "slot.tone": "''", "slot.lamp": "known(slot.movingTo) or slot.value == 'on' ? 'on' : known(slot.value) ? 'off' : missing" } };
      case "mode": return { binds: [m("slot.value", "position"), m("slot.raw", "raw"), m("slot.spooled", "spooled")], derived: { "slot.text": POSITION_TEXT("slot.raw"), "slot.tone": "''" } };
      case "list": return { binds: [{ name: "slot.items", list: slot.of, v2: true, fields: Array.isArray(slot.fields) ? slot.fields.slice(0, 16) : [] }], derived: { "slot.count": "count(slot.items)" } };
      // A sequence: its status ('' while it has not run here), the step it is on, and words over them.
      case "sequence": {
        const q = (name, as) => ({ name, sequence: slot.of, as });
        return { binds: [q("slot.value", "status"), q("slot.step", "step")], derived: {
          "slot.on": "slot.value == 'running'",
          "slot.text": "slot.value == 'running' ? 'RUN ' + (known(slot.step) ? slot.step : 0) + '/' + slot.steps : slot.value != '' ? upper(slot.value) : 'RUN'",
          "slot.tone": "slot.value == 'running' ? 'warn' : slot.value == 'done' ? 'info' : slot.value != '' ? 'bad' : 'off'",
          "slot.lamp": "slot.value == 'running' ? 'on' : 'off'",
        } };
      }
      // A child of its own type (a push on a switch) still reads its parent's data.
      default:
        if (/^panel:/.test(slot.type)) return panelBinds(slot);
        return slot.parentType && slot.parentType !== slot.type ? dataBinds({ ...slot, type: slot.parentType }) : { binds: [], derived: {} };
    }
  }

  /** A panel slot's own name for one of the slot's names: slot.value is slot.health.value. */
  const panelName = (n, name) => name.replace(/^slot\./, `slot.${n}.`);
  const panelSlots = (slot) => (isObj(slot.slots) ? Object.entries(slot.slots).filter(([n, s]) => /^[a-z][a-z0-9_]{0,31}$/.test(n) && isObj(s)).slice(0, 32) : []);

  /**
   * A panel's live reads: each slot's, as its own type reads them, under slot.<name>. A slot the
   * widget left out reads nothing, so its names are missing.
   */
  function panelBinds(slot) {
    const binds = [], derived = {};
    for (const [n, s] of panelSlots(slot)) {
      if (typeof s.of !== "string" || !s.of || /^panel:/.test(s.type)) continue;
      const one = dataBinds(s);
      for (const b of one.binds) binds.push({ ...b, name: panelName(n, b.name) });
      for (const [k, f] of Object.entries(one.derived)) derived[panelName(n, k)] = f.replace(/\bslot\./g, `slot.${n}.`);
    }
    return { binds, derived };
  }

  /** A panel slot's catalog constants, as a single slot's are, under slot.<name>. */
  function panelConsts(slot, consts) {
    for (const [n, s] of panelSlots(slot)) {
      const all = Array.isArray(s.positions) ? s.positions.slice(0, 8).map((p) => ({ name: String(p.name), label: String(p.label), settable: p.settable === true, reported: p.reported !== false })) : [];
      const scale = Array.isArray(s.scale) && s.scale.length === 2 && s.scale.every(isNum) ? { min: s.scale[0], max: s.scale[1] } : null;
      Object.assign(consts, {
        [`slot.${n}.label`]: cutText(s.label), [`slot.${n}.short`]: cutText(s.short), [`slot.${n}.unit`]: cutText(s.unit),
        [`slot.${n}.decimals`]: isNum(s.decimals) ? s.decimals : undefined,
        [`slot.${n}.min`]: scale ? scale.min : undefined, [`slot.${n}.max`]: scale ? scale.max : undefined,
        [`slot.${n}.reported`]: s.reported === true, [`slot.${n}.shareable`]: s.shareable === true,
        [`slot.${n}.positions`]: all, [`slot.${n}.positionsAll`]: all,
      });
    }
  }

  /**
   * The editor's word on a look's press type (plan 1e): sides that do not set one reported mode
   * are allowed, and the rocker then shows the last press. A warning only; it never refuses.
   */
  function pressWarning(press) {
    if (!isObj(press) || press.mixed !== true || !Array.isArray(press.sides) || press.sides.length < 2) return "";
    const names = press.sides.map(String);
    const list = `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
    return `${list} set different modes; the rocker shows the last press`;
  }

  /** The positions a look shows: its `positions` option ("settable", "all", "reported", or names). */
  function shownPositions(all, pick) {
    if (Array.isArray(pick)) return pick.map((n) => all.find((p) => p.name === n)).filter(Boolean);
    if (pick === "all") return all.slice();
    if (pick === "reported") return all.filter((p) => p.reported);
    return all.filter((p) => p.settable);
  }

  /**
   * A format 2 look drawn for one widget: the look (a definitions node's, or a widget's own child),
   * the widget's slot as the service sent it, and the options in force (the look's defaults under
   * the child's, under the board's). `boxes` is the board widget's text box choices, by box id.
   * Returns { widget } or { errors: [{ key, reason }] }.
   */
  function compileLook(look, slot, options, boxes) {
    try {
      return { widget: compileLookDef(look, slot, options || {}, boxes) };
    } catch (e) {
      if (e instanceof FileError) return { errors: [{ key: e.key, reason: e.reason }] };
      throw e;
    }
  }

  function compileLookDef(look, slot, chosen, boxes, extra) {
    if (!isObj(look)) throw new FileError("look", "must be a JSON object");
    keysOf(look, LOOK_KEYS, "look");
    if (!isObj(slot) || typeof slot.of !== "string") throw new FileError("slot", "the widget's slot is missing");
    if (!Array.isArray(look.size) || look.size.length !== 2) throw new FileError("size", "must be [w, h]");
    // The service times the pressed state; the page only refuses what the service refuses.
    if (own(look, "pressedMs") && !(Number.isInteger(look.pressedMs) && look.pressedMs >= 0 && look.pressedMs <= 5000)) throw new FileError("pressedMs", "must be ms, 0 to 5000");
    const def = { format: FORMAT, id: "look", name: typeof look.name === "string" ? look.name : slot.label || "Look", tip: typeof look.tip === "string" ? look.tip : "", size: { w: look.size[0], h: look.size[1] } };
    for (const k of ["icons", "tables", "let", "state", "layers", "press", "keyWords"]) if (own(look, k)) def[k] = look[k];
    // A look's masks are a format 1 file's images: the files its layers' masks name.
    if (own(look, "masks")) def.images = look.masks;
    if (!own(look, "layers")) def.layers = [];
    const positionsAll = Array.isArray(slot.positions) ? slot.positions.slice(0, 8).map((p) => ({ name: String(p.name), label: String(p.label), settable: p.settable === true, reported: p.reported !== false })) : [];
    let positions = positionsAll.filter((p) => p.settable);
    const scale = Array.isArray(slot.scale) && slot.scale.length === 2 && slot.scale.every(isNum) ? { min: slot.scale[0], max: slot.scale[1] } : null;
    const consts = {
      "slot.label": cutText(slot.label), "slot.short": cutText(slot.short),
      "slot.word": cutText(slot.word),
      "slot.unit": cutText(slot.unit), "slot.decimals": isNum(slot.decimals) ? slot.decimals : undefined,
      "slot.min": scale ? scale.min : undefined, "slot.max": scale ? scale.max : undefined,
      "slot.reported": slot.reported === true, "slot.flipOnly": slot.flipOnly === true, "slot.hold": slot.hold === true, "slot.confirm": slot.confirm === true,
      "slot.steps": Number.isInteger(slot.steps) && slot.steps >= 0 ? slot.steps : undefined,
    };
    if (own(look, "options")) {
      if (!isObj(look.options)) throw new FileError("options", "must be an object");
      def.options = {};
      for (const [k, o] of Object.entries(look.options)) {
        // A format 1 option (orientation, iconColours): the look's value is the default a child's or board's choice overrides.
        // A format 1 option defined with its range ({number, min, max}) stays defined; the choice is its value on the board.
        if (!(isObj(o) && own(o, "kind"))) { def.options[k] = own(chosen, k) && !isObj(o) ? chosen[k] : o; continue; }
        keysOf(o, ["kind", "default", "label"], `options.${k}`);
        if (!own(LOOK_OPTION_KINDS, o.kind)) throw new FileError(`options.${k}.kind`, `must be one of ${Object.keys(LOOK_OPTION_KINDS).join(", ")}`);
        if (!NAME.test(k) || KEPT_FOR_APP.test(k) || RESERVED.has(k)) throw new FileError(`options.${k}`, "an option's name is a plain name");
        const v = own(chosen, k) ? chosen[k] : o.default;
        if (o.kind === "text") consts[k] = typeof v === "string" ? v.slice(0, 40) : "";
        else if (o.kind === "positions") positions = shownPositions(positionsAll, v);
        else if (o.kind === "range" && Array.isArray(v) && v.length === 2 && v.every(isNum)) [consts["slot.min"], consts["slot.max"]] = v;
      }
    }
    consts["slot.positions"] = positions;
    consts["slot.positionsAll"] = positionsAll;
    consts["slot.shareable"] = slot.shareable === true;
    panelConsts(slot, consts);
    const { binds, derived } = slotBinds(slot);
    binds.push({ name: "live", value: "app.link", as: "on" });
    // A look that fits several types names every live field; those the type has not read missing.
    const named = new Set([...binds.map((b) => b.name), ...Object.keys(derived), ...Object.keys(consts)]);
    const live = [...SLOT_LIVE, ...panelSlots(slot).flatMap(([n]) => SLOT_LIVE.map((name) => panelName(n, name)))];
    for (const n of live) if (!named.has(n)) consts[n] = /\.(items|scale)$/.test(n) ? [] : undefined;
    const textBoxes = extra ? extra.textBoxes : own(look, "textBoxes") ? checkTextBoxes(look.textBoxes, look.size).map((B) => chooseBox(B, boxes)) : [];
    const w = compileFile(def, { binds, consts, derived, positions, pressEach: own(look, "pressEach") ? look.pressEach : null, pictures: look.images, image: look.image, textBoxes, f3: extra && extra.f3, pressCap: extra && extra.pressCap });
    for (const image of Array.isArray(slot.pressImages) ? slot.pressImages : []) {
      if (!w.groupNames.has(image) && !own(w.pictures, image)) throw new FileError("image", `the press type draws '${String(image).slice(0, 40)}', which is neither a layer group's name nor one of the look's images`);
    }
    return w;
  }

  // ------------------------------------------------------------ format 2: text boxes (plan 2a)

  // A box's pixels are measured on the look at its own size with cells this big, then scaled.
  const BOX_CELL = 48;
  const BOX_KEYS = ["id", "name", "hint", "title", "left", "top", "align", "size", "font", "text", "value", "role", "tone", "edit"];
  const BOX_ALIGN = { center: "middle", left: "start", right: "end" };
  const BOX_SIZE = [4, 200];
  const BOX_MOVE = 200;
  const MAX_BOXES = 16;
  const MAX_BOX_TEXT = 40;
  const MAX_BOX_HINT = 120;
  const BOX_ID = /^[A-Za-z][A-Za-z0-9_-]{0,31}$/;
  // A box whose id is a plain name is read by the look's formulas as box.<id>.
  const BOX_NAME = /^[A-Za-z][A-Za-z0-9_]{0,31}$/;
  // A theme's font role: the page draws it with var(--font-<role>), else the theme's text font.
  const FONT_ROLE = /^[a-z][a-z0-9-]{0,23}$/;
  // What a widget's look child may change of a box without a copy of the look.
  const BOX_OVERRIDES = ["text", "value", "font", "size"];
  // Half a capital's height under the anchor: the line is centred on the box's top.
  const BOX_CAP = 0.36;
  const BOX_LINE = 1.05;

  /**
   * A look's text boxes, checked. A box with `left` and `top` is drawn by the engine in the look's
   * pixels at 48 px cells; one without is placed by the look's own layers, which read its text as
   * `box.<id>`. Every box's default is its JSON's: `text`, or a `value` formula.
   */
  function checkTextBoxes(list, size) {
    if (!Array.isArray(list)) throw new FileError("textBoxes", "must be a list");
    if (list.length > MAX_BOXES) throw new FileError("textBoxes", `more than ${MAX_BOXES} text boxes`);
    if (!size.every((n) => Number.isInteger(n) && n >= 1 && n <= 24)) throw new FileError("size", "must be [w, h] in cells, 1 to 24");
    const ref = { w: size[0] * BOX_CELL, h: size[1] * BOX_CELL };
    const ids = new Set();
    let titled = false;
    return list.map((b, i) => {
      const at = `textBoxes[${i}]`;
      keysOf(b, BOX_KEYS, at);
      if (typeof b.id !== "string" || !BOX_ID.test(b.id)) throw new FileError(`${at}.id`, "must be 1 to 32 letters, digits, - or _, starting with a letter");
      if (ids.has(b.id)) throw new FileError(`${at}.id`, `'${b.id}' is used twice`);
      ids.add(b.id);
      const px = (k, max) => {
        if (!(isNum(b[k]) && b[k] >= 0 && b[k] <= max)) throw new FileError(`${at}.${k}`, `must be 0 to ${max} px, on the look at its own size with 48 px cells`);
        return b[k];
      };
      const fontSize = (x, k) => {
        if (!(isNum(x) && x >= BOX_SIZE[0] && x <= BOX_SIZE[1])) throw new FileError(k, `must be a font size of ${BOX_SIZE[0]} to ${BOX_SIZE[1]} px`);
        return x;
      };
      const placed = own(b, "left") || own(b, "top");
      if (!placed) {
        for (const k of ["align", "size", "font", "role", "tone"]) if (own(b, k)) throw new FileError(`${at}.${k}`, "is for a box with left and top; the look's layers place and style this one");
      }
      if (own(b, "title") && typeof b.title !== "boolean") throw new FileError(`${at}.title`, "must be true or false");
      if (b.title === true && titled) throw new FileError(`${at}.title`, "a look has one title box");
      if (b.title === true) titled = true;
      if (own(b, "align") && !own(BOX_ALIGN, b.align)) throw new FileError(`${at}.align`, "must be center, left or right");
      if (own(b, "font") && !(typeof b.font === "string" && FONT_ROLE.test(b.font))) throw new FileError(`${at}.font`, "must be a theme font role: lower-case letters, digits or -, such as label, value or title");
      if (own(b, "text") === own(b, "value")) throw new FileError(at, "needs its default: its own \"text\", or a \"value\" formula");
      if (own(b, "value") && typeof b.value !== "string") throw new FileError(`${at}.value`, "must be a formula");
      if (own(b, "role") && !ROLES.has(b.role)) throw new FileError(`${at}.role`, `must be one of ${[...ROLES].join(", ")}`);
      if (own(b, "tone") && typeof b.tone !== "string") throw new FileError(`${at}.tone`, "must be a formula");
      const B = {
        id: b.id, name: own(b, "name") ? text(b.name, MAX_BOX_TEXT, `${at}.name`) : b.id, hint: own(b, "hint") ? text(b.hint, MAX_BOX_HINT, `${at}.hint`) : "",
        title: b.title === true, placed, ref,
        left: placed ? px("left", ref.w) : 0, top: placed ? px("top", ref.h) : 0, align: own(b, "align") ? b.align : "center",
        size: placed ? fontSize(b.size, `${at}.size`) : 0, font: own(b, "font") ? b.font : "",
        text: own(b, "text") ? text(b.text, MAX_BOX_TEXT, `${at}.text`) : "", value: own(b, "value") ? b.value : undefined,
        role: own(b, "role") ? b.role : "label", tone: b.tone,
        edit: { text: false, size: null, move: 0 },
      };
      if (own(b, "edit")) {
        keysOf(b.edit, ["text", "size", "move"], `${at}.edit`);
        const e = b.edit;
        if (own(e, "text") && typeof e.text !== "boolean") throw new FileError(`${at}.edit.text`, "must be true or false");
        B.edit.text = e.text === true;
        if (!placed && (own(e, "size") || own(e, "move"))) throw new FileError(`${at}.edit`, "a box the look's layers place offers its text only");
        if (own(e, "size")) {
          if (!Array.isArray(e.size) || e.size.length !== 2) throw new FileError(`${at}.edit.size`, "must be [min, max]");
          const [lo, hi] = e.size.map((x) => fontSize(x, `${at}.edit.size`));
          if (!(lo <= B.size && B.size <= hi)) throw new FileError(`${at}.edit.size`, `must hold the box's own size, ${B.size}`);
          B.edit.size = [lo, hi];
        }
        if (own(e, "move")) {
          if (!(isNum(e.move) && e.move >= 0 && e.move <= BOX_MOVE)) throw new FileError(`${at}.edit.move`, `must be 0 to ${BOX_MOVE} px`);
          B.edit.move = e.move;
        }
      }
      return B;
    });
  }
  const clampTo = (x, lo, hi) => Math.min(hi, Math.max(lo, x));

  /**
   * A look with a widget child's text box defaults over its own (`textBoxes` on the child, by box
   * id: text or value, font, size), so a widget changes them without a copy of the look. An
   * override for a box the look lacks, or a key no child may change, refuses the child.
   */
  function withBoxDefaults(look, overrides) {
    if (overrides === undefined) return look;
    if (!isObj(overrides)) throw new FileError("textBoxes", "a look child's textBoxes is an object of box id: defaults");
    const list = isObj(look) && Array.isArray(look.textBoxes) ? look.textBoxes : [];
    for (const [id, o] of Object.entries(overrides)) {
      if (!list.some((b) => isObj(b) && b.id === id)) throw new FileError(`textBoxes.${id.slice(0, 32)}`, "the look has no text box of that id");
      keysOf(o, BOX_OVERRIDES, `textBoxes.${id}`);
      if (own(o, "text") && own(o, "value")) throw new FileError(`textBoxes.${id}`, "gives text or value, not both");
    }
    return {
      ...look,
      textBoxes: list.map((b) => {
        const o = isObj(b) && own(overrides, b.id) ? overrides[b.id] : null;
        if (!o) return b;
        const out = { ...b, ...o };
        if (own(o, "text")) delete out.value;
        if (own(o, "value")) delete out.text;
        return out;
      }),
    };
  }

  /** A box's default as words, for the pane's placeholder: its text, or a catalog name it reads. */
  function defaultWords(B, all, slot, depth = 0) {
    if (B.value === undefined) return B.text;
    const m = /^\s*(slot|box)\.([A-Za-z_][A-Za-z0-9_]*)\s*$/.exec(B.value);
    if (!m || depth > MAX_BOXES) return "";
    if (m[1] === "slot") return isObj(slot) && typeof slot[m[2]] === "string" ? slot[m[2]] : "";
    const to = all.find((x) => x.id === m[2]);
    return to ? defaultWords(to, all, slot, depth + 1) : "";
  }

  /**
   * What the widget pane offers for each of a look's boxes that has `edit`: its name and hint, a
   * text field, a size range and a nudge, and the default the field stands in for. [] when the
   * look has none or is refused.
   */
  function textBoxControls(look, slot) {
    if (!isObj(look) || !Array.isArray(look.textBoxes) || !Array.isArray(look.size)) return [];
    try {
      const all = checkTextBoxes(look.textBoxes, look.size);
      return all
        .map((B) => ({ id: B.id, name: B.name, hint: B.hint, title: B.title, font: B.font, text: B.edit.text, size: B.edit.size, defaultSize: B.size, move: B.edit.move, placeholder: defaultWords(B, all, slot) }))
        .filter((c) => c.text || c.size || c.move);
    } catch (e) {
      if (e instanceof FileError) return [];
      throw e;
    }
  }
  /** The look's title box id, or '' when it has none: the box that names the tile. */
  function titleBox(look) {
    if (!isObj(look) || !Array.isArray(look.textBoxes) || !Array.isArray(look.size)) return "";
    try {
      const B = checkTextBoxes(look.textBoxes, look.size).find((x) => x.title);
      return B ? B.id : "";
    } catch (e) {
      if (e instanceof FileError) return "";
      throw e;
    }
  }

  /** The player's choices for a box, held to what its `edit` allows. */
  function chooseBox(B, boxes) {
    const c = isObj(boxes) && own(boxes, B.id) && isObj(boxes[B.id]) ? boxes[B.id] : {};
    const out = { ...B, dx: 0, dy: 0, player: "" };
    if (B.edit.text && typeof c.text === "string" && c.text.trim()) out.player = c.text.trim().slice(0, MAX_BOX_TEXT);
    if (B.edit.size && isNum(c.size)) [out.size, out.sized] = [clampTo(c.size, ...B.edit.size), true];
    if (B.edit.move && Array.isArray(c.offset) && c.offset.length === 2 && c.offset.every(isNum)) [out.dx, out.dy] = c.offset.map((d) => clampTo(d, -B.edit.move, B.edit.move));
    return out;
  }

  /**
   * Each box's text as a formula: the player's text, else its default; a title box shows the
   * page's own title where the page gives one (a crewmate's card it reads). Those with a plain id
   * are names, `box.<id>`, the look's layers and the other boxes read.
   */
  function compileBoxLets(boxes, scope, w) {
    const nameOf = (B) => (B.f3 ? `text.${B.id}` : BOX_NAME.test(B.id) ? `box.${B.id}` : "");
    for (const B of boxes) if (nameOf(B)) declare(scope, nameOf(B), "value", `textBoxes.${B.id}`);
    const trees = new Map();
    for (const [i, B] of boxes.entries()) {
      let tree = B.player ? { k: "lit", v: B.player } : B.value !== undefined ? formula(B.value, scope, `textBoxes[${i}].${B.f3 ? "show" : "value"}`, w) : { k: "lit", v: B.text };
      if (B.title && !B.f3) tree = { k: "if", c: { k: "bin", op: "!=", a: { k: "name", n: "label" }, b: { k: "lit", v: "" } }, a: { k: "name", n: "label" }, b: tree };
      B.tree = tree;
      if (nameOf(B)) trees.set(nameOf(B), tree);
    }
    const out = [];
    const seen = new Map();
    const visit = (name, chain) => {
      if (seen.get(name) === "done") return;
      if (seen.get(name) === "busy") throw new FileError(`textBoxes.${name.replace(/^(box|text)\./, "")}`, `needs itself (${[...chain, name].join(" -> ")})`);
      seen.set(name, "busy");
      for (const dep of namesIn(trees.get(name))) if (trees.has(dep)) visit(dep, [...chain, name]);
      seen.set(name, "done");
      out.push([name, trees.get(name)]);
    };
    for (const name of trees.keys()) visit(name, []);
    return out;
  }

  /** A box with left and top as a layer of the look: drawn over its layers, as text only. */
  function compileBox(B, scope, w, at) {
    ++w.layerCount;
    const f = { text: B.tree, role: { k: "lit", v: B.role } };
    if (B.tone !== undefined) f.tone = formula(B.tone, scope, `${at}.tone`, w);
    // Format 3: a place or size given as a formula is in the tile's own pixels, over the drawing's names.
    for (const [k, src] of [["x", B.leftF], ["y", B.topF], ["size", B.sizeF], ["fit", B.fit]]) if (src !== undefined) f[k] = formula(src, scope, `${at}.${k}`, w);
    return { type: "box", at, id: w.layerCount, f, lets: [], box: B };
  }

  /** A box's width for a text: the page's measure where it has one, else the estimate. */
  function boxWidth(t, size, cls, tight, ctx, font) {
    const role = ((/(^| )(r-[a-z]+)( |$)/.exec(cls || "") || [])[2] || "r-label") + (tight ? " tb-tight" : "");
    const got = ctx.measureTitle && ctx.measureTitle(t, size, role, font);
    return isNum(got) && got > 0 ? got : measure(t, size, ctx.mono, tight ? false : labelOf(cls, ctx));
  }

  /**
   * A box's text in its room, as the app fits text: whole; else without letter spacing; else
   * broken at a space into two lines where both stay in the tile; else cut with a clean ellipsis,
   * the whole text on hover.
   */
  function fitBox(str, size, room, twoLines, cls, ctx, font) {
    const fits = (t, tight) => boxWidth(t, size, cls, tight, ctx, font) <= room;
    if (fits(str, false)) return { text: str };
    if (fits(str, true)) return { text: str, tight: true };
    const words = twoLines ? str.split(" ") : [];
    for (let i = words.length - 1; i >= 1; i--) {
      const one = words.slice(0, i).join(" "), two = words.slice(i).join(" ");
      if (fits(one, true) && fits(two, true)) return { text: one, text2: two, tight: true };
    }
    for (let n = str.length - 1; n >= 2; n--) {
      const t = `${str.slice(0, n - 1).trimEnd()}…`;
      if (fits(t, true)) return { text: t, tight: true, full: str };
    }
    return null;
  }

  function boxOut(L, s, ctx, out) {
    const B = L.box;
    const str = asText(run(L.f.text, s, ctx));
    if (str === undefined || str === "") return OFF;
    const sx = ctx.W / B.ref.w, sy = ctx.H / B.ref.h;
    const at = (k, px, scale) => (L.f[k] ? run(L.f[k], s, ctx) : px * scale);
    const x = at("x", B.left, sx) + B.dx * sx, y = at("y", B.top, sy) + B.dy * sy;
    if (!inLimit(x) || !inLimit(y)) return OFF;
    // A player's size is in the type's pixels, as a number default is.
    const px = L.f.size && !B.sized ? run(L.f.size, s, ctx) : B.size * Math.min(sx, sy);
    if (!isNum(px)) return OFF;
    const size = floorSize(px, out.cls, ctx, 1);
    const edge = B.align === "left" ? ctx.W - ctx.pad - x : B.align === "right" ? x - ctx.pad : 2 * Math.min(x - ctx.pad, ctx.W - ctx.pad - x);
    const fitW = L.f.fit ? run(L.f.fit, s, ctx) : undefined;
    const room = isNum(fitW) ? fitW : edge;
    const twoLines = y - BOX_LINE * size >= ctx.pad && y + BOX_LINE * size <= ctx.H - ctx.pad;
    const fit = room > 0 ? fitBox(cut(str), size, room, twoLines, out.cls, ctx, B.font) : null;
    if (!fit) return OFF;
    if (fit.tight) out.cls = out.cls ? `${out.cls} tb-tight` : "tb-tight";
    const lines = fit.text2 ? 2 : 1;
    out.a.x = x;
    out.a.y = y - ((lines - 1) * BOX_LINE * size) / 2 + BOX_CAP * size;
    out.a.size = size;
    out.a.anchor = BOX_ALIGN[B.align];
    out.text = fit.text;
    out.text2 = fit.text2;
    out.full = fit.full;
    out.box = B.id;
    out.font = B.font;
    // A box's own colour, unless its tone warns.
    if (B.colour && !/(^| )t-(warn|bad)( |$)/.test(out.cls || "")) out.paint = { ...(out.paint || {}), fill: B.colour };
    return out;
  }

  // ------------------------------------------------------------ the data a widget reads

  const DASH = "—";
  function numberOf(r) {
    if (!r || r.tone === "unknown" || r.text === DASH) return undefined;
    const x = parseFloat(String(r.text).replace(/,/g, ""));
    return Number.isFinite(x) ? x : undefined;
  }
  const BAND_TONES = new Set(["ok", "warn", "bad"]);
  const textOf = (r) => (r && r.tone !== "unknown" && r.text !== DASH && String(r.text).trim() ? String(r.text) : undefined);
  const onOf = (r) => (r && r.tone !== "unknown" && r.text !== DASH && typeof r.on === "boolean" ? r.on : undefined);

  /** The catalog's scale for a value, as a list: the whole scale first (tone ""), then its bands. */
  function scaleOf(id) {
    const s = G && own(G.SCALES, id) ? G.SCALES[id] : undefined;
    if (!s) return undefined;
    const band = (tone) => ([from, to]) => item({ tone, from, to: Math.min(to, s.max), step: s.step, d: s.d || 0, unit: s.unit });
    return [band("")([s.min, s.max]), ...(s.warn || []).map(band("warn")), ...(s.bad || []).map(band("bad"))];
  }
  function readValue(vals, id, as) {
    if (as === "scale") return scaleOf(id);
    const r = vals && vals.values && own(vals.values, id) ? vals.values[id] : undefined;
    if (as === "lamp") return r && LAMPS.has(r.lamp) ? r.lamp : undefined;
    if (as === "text") return textOf(r) === undefined ? undefined : cut(textOf(r));
    if (as === "on") return onOf(r);
    if (as === "fraction") return r && r.tone !== "unknown" && isNum(r.fraction) ? r.fraction : undefined;
    const x = numberOf(r);
    if (as === "number") return x;
    const d = x !== undefined && G && G.gauged(id) ? G.dial(id, x) : undefined;
    // Every type with a reading has a tone, so a look's formulas over it never read a missing
    // name: the catalog scale's band where it has one, else the service's, else none (a number is ok).
    if (as === "tone") {
      if (textOf(r) === undefined && x === undefined) return undefined;
      return d ? d.tone : BAND_TONES.has(r.tone) ? r.tone : x !== undefined ? "ok" : "";
    }
    if (x === undefined) return undefined;
    return d ? d.text : String(x);
  }
  // The master mode while the service does not yet send modes by id: the page's own values.
  const MASTER_NAMES = { NAV: "nav", SCM: "scm" };
  function readMode(vals, id, as) {
    const m = vals && vals.modes && own(vals.modes, id) ? vals.modes[id] : undefined;
    if (m) {
      if (m.freshness && m.freshness !== "fresh") return undefined;
      if (as === "spooled") return typeof m.spooled === "boolean" ? m.spooled : undefined;
      const v = as === "raw" ? m.rawText || m.raw : m[as];
      return typeof v === "string" ? cut(v) : undefined;
    }
    if (id !== "master_mode" || as === "movingTo") return undefined;
    if (as === "spooled") return readValue(vals, "ship.master_mode_spooled", "on");
    const reported = readValue(vals, "ship.master_mode", "text");
    if (reported === undefined) return undefined;
    return as === "position" ? (own(MASTER_NAMES, reported) ? MASTER_NAMES[reported] : undefined) : own(MASTER_NAMES, reported) ? undefined : reported;
  }
  const item = (o) => Object.assign(Object.create(null), o);
  function readList(vals, list) {
    if (list === "shieldFaces") return ((vals && vals.shieldFaces) || []).map((r) => item({ fraction: r && isNum(r.fraction) ? r.fraction : undefined }));
    const w = vals && vals.weapons;
    if (!w) return undefined;
    return (w.countermeasures || []).map((c) => item({
      type: c && c.type !== undefined ? String(c.type).toUpperCase() : undefined,
      amount: c && isNum(c.amount) ? c.amount : undefined,
    }));
  }
  // One read per values push, shared by every widget that binds the same thing: the service sends
  // a new object each push, so the object itself is the key.
  const readCache = new WeakMap();
  function readList2(vals, b) {
    const list = vals && vals.lists && own(vals.lists, b.list) ? vals.lists[b.list] : undefined;
    if (!Array.isArray(list)) return undefined;
    return list.slice(0, CAPS.repeat).map((r) => {
      const o = Object.create(null);
      for (const f of b.fields) {
        const x = r && own(r, f) ? r[f] : undefined;
        o[f] = typeof x === "string" ? cut(x) : isNum(x) || typeof x === "boolean" ? x : undefined;
      }
      return o;
    });
  }
  /** A press type's state as the service reports it: the state ('' when null), its image, or the side shown. */
  function readPress(vals, key, as) {
    const p = vals && isObj(vals.presses) && own(vals.presses, key) && isObj(vals.presses[key]) ? vals.presses[key] : undefined;
    if (!p) return as === "state" ? "" : undefined;
    const state = typeof p.state === "string" ? cut(p.state) : undefined;
    if (as === "state") return state === undefined ? "" : state;
    if (as === "side") return state;
    return typeof p.image === "string" ? cut(p.image) : undefined;
  }
  /**
   * A sequence's status and step: the one running, else its last result on this page
   * (`sequenceResults`, by id), else '' and no step.
   */
  function readSequence(vals, id, as) {
    const run = vals && isObj(vals.running) && vals.running.id === id && vals.running.status === "running" ? vals.running : null;
    const last = vals && isObj(vals.sequenceResults) && own(vals.sequenceResults, id) && isObj(vals.sequenceResults[id]) ? vals.sequenceResults[id] : null;
    const p = run || last;
    if (as === "status") return p && typeof p.status === "string" ? cut(p.status) : "";
    return p && isNum(p.step) ? p.step : undefined;
  }
  function readOne(vals, b) {
    if (b.v2) return readList2(vals, b);
    if (b.press) return readPress(vals, b.press, b.as);
    if (b.sequence) return readSequence(vals, b.sequence, b.as);
    const key = b.list ? `l|${b.list}` : b.mode ? `m|${b.mode}|${b.as}` : `v|${b.value}|${b.as}`;
    let cache = vals && typeof vals === "object" ? readCache.get(vals) : undefined;
    if (!cache && vals && typeof vals === "object") readCache.set(vals, (cache = new Map()));
    if (cache && cache.has(key)) return cache.get(key);
    const v = b.list ? readList(vals, b.list) : b.mode ? readMode(vals, b.mode, b.as) : readValue(vals, b.value, b.as);
    if (cache) cache.set(key, v);
    return v;
  }
  /** The widget's binds from the service's values, by name. */
  function readBinds(w, vals) {
    const out = Object.create(null);
    for (const b of w.binds) out[b.name] = readOne(vals, b);
    return out;
  }

  // ------------------------------------------------------------ a frame

  /** One widget on the board: its file and what it remembers between frames. */
  function instance(widget) {
    return { widget, mem: new Map(), traces: new Map(), need: new Map(), pending: null, untilNow: new Map(), step: null, failed: null, last: new Map(), targets: new Map() };
  }

  /** The type scale's step for a cell size, as the page picks it: 48, 64 or 72. */
  const TEXT_STEP = (cell) => (cell <= 48 ? 48 : cell <= 64 ? 64 : 72);
  const LAYOUT_DEFAULT = { W: 288, H: 216, cell: 72, pad: 9, fs: { label: 12, small: 14, value: 20, big: 32 }, mono: false, label: "" };

  /** A player setting from the board, else the file's default. */
  const optionOf = (w, lay, k) => (lay.options && own(lay.options, k) && OPTIONS[k].includes(lay.options[k]) ? lay.options[k] : w.options[k]);

  /** The last press's timed step at t, or "". */
  function stepAt(inst, t) {
    const s = inst.step;
    if (!s) return "";
    const ms = (t - s.at) * 1000;
    const pressed = s.steps.pressed || 0;
    if (ms < pressed) return "pressed";
    const after = s.refused ? "refused" : "sent";
    if (ms < pressed + (s.steps[after] || 0)) return after;
    inst.step = null;
    return "";
  }

  /**
   * Works out one frame: every layer's attributes and text, the press areas and the state.
   * input: { vals | binds, layout, t (seconds), reduced }.
   */
  /** Ids of the data a control shows and sets, for each control whose presses need the seat. */
  function seatedData(w) {
    if (!w.f3 || !w.f3.controls) return [];
    return Object.values(w.f3.controls)
      .filter((c) => c.inSeat && c.data && Object.values(c.states).some((st) => st.can))
      .map((c) => c.data);
  }
  /**
   * Out of the seat, a control whose presses need it shows no status (an inSeat control takes
   * presses and shows its status only in the seat): its data reads as not reported.
   */
  function seatedVals(w, vals, lay) {
    if (lay.seated !== false || !vals) return vals;
    const ids = seatedData(w);
    if (!ids.length) return vals;
    const drop = (m) => (isObj(m) ? Object.fromEntries(Object.entries(m).filter(([id]) => !ids.includes(id))) : m);
    return { ...vals, values: drop(vals.values), modes: drop(vals.modes), toggles: drop(vals.toggles) };
  }

  function frame(inst, input) {
    const w = inst.widget;
    if (inst.failed) return { failed: inst.failed, state: "", layers: [], press: [] };
    const lay = Object.assign({}, LAYOUT_DEFAULT, input.layout);
    const fs = Object.assign({}, LAYOUT_DEFAULT.fs, lay.fs);
    const t = input.t;
    const measured = (fn) => (typeof fn === "function" ? (...a) => { charge(ctx, MEASURE_COST); return fn(...a); } : null);
    const ctx = {
      steps: CAPS.steps, t, reduced: Boolean(input.reduced), mono: Boolean(lay.mono), moving: false,
      measureTitle: measured(input.measureTitle),
      titleBase: measured(input.titleBase),
      titleRoom: typeof input.titleRoom === "function" ? input.titleRoom : null,
      // Memory per call and per repeat item, so four faces through one smooth() keep four values.
      item: "", elements: 0,
      mem: (n) => {
        const key = `${n.slot}|${ctx.item}`;
        let m = inst.mem.get(key);
        if (!m) inst.mem.set(key, (m = {}));
        return m;
      },
      W: lay.W, H: lay.H, cell: lay.cell, pad: lay.pad, fsLabel: fs.label, titlePre: typeof lay.titlePre === "string" ? lay.titlePre.slice(0, 4) : "", reads: typeof lay.reads === "string" ? lay.reads : "", ox: 0, kx: 0, ky: 0, scale: 1, tiltH: 1, tiltV: 1, overlap: new Map(), inst,
    };
    if (inst.pending && t - inst.pending.at > inst.pending.wait) inst.pending = null;
    const step = stepAt(inst, t);
    const scope = Object.assign(Object.create(null), w.tables, w.consts, input.binds || readBinds(w, seatedVals(w, input.vals, lay)), {
      W: lay.W, H: lay.H, cell: lay.cell, textStep: lay.textStep || TEXT_STEP(lay.cell), pad: lay.pad, fsLabel: fs.label, fsSmall: fs.small, fsValue: fs.value, fsBig: fs.big,
      mono: Boolean(lay.mono), label: cut(String(lay.label || "")), pi: Math.PI, bars: lay.bars === "segmented" ? "segmented" : "plain",
      radius: isNum(lay.radius) ? Math.min(24, Math.max(0, lay.radius)) : 6,
      titlePre: typeof lay.titlePre === "string" ? lay.titlePre.slice(0, 4) : "",
      vertical: optionOf(w, lay, "orientation") === "vertical", fileColours: optionOf(w, lay, "iconColours") === "file",
      waiting: inst.pending ? inst.pending.id : "", step, stepArea: step && inst.step ? inst.step.id : "",
    });
    for (const [k, opt] of w.numbers) scope[k] = playerNumber(opt, lay, k);
    if (w.f3) f3Runtime(inst, scope, step, lay, input.vals);
    try {
      bindLets(w.lets, scope, ctx);
      // The service's image for the shown state wins; a look without a press type names its own.
      ctx.image = scope["slot.image"] !== undefined ? scope["slot.image"] : w.imageF ? run(w.imageF, scope, ctx) : undefined;
      const layers = w.layers.map((L) => layerOut(L, scope, ctx));
      // Keys are HTML over the drawing: a later key could cover an earlier key's NO DATA.
      if (w.keys.length && keyModule().overlap(layers)) throw new Stop("keys overlap");
      const press = w.press.map((P) => {
        const s = P.consts ? Object.assign(Object.create(scope), P.consts) : scope;
        const box = {};
        for (const k of ["x", "y", "w", "h"]) box[k] = run(P.f[k], s, ctx);
        // A control whose action needs the seat cannot be pressed out of it, whatever the drawing shows.
        const seated = !P.f3 || s[`control.${P.f3.control}.seat`] !== false;
        const on = seated && (!P.show || run(P.show, s, ctx) === true) && ["x", "y", "w", "h"].every((k) => isNum(box[k]));
        if (P.until) inst.untilNow.set(P.id, run(P.until, s, ctx) === true);
        if (P.ring) {
          const rx = run(P.ring.x, s, ctx), ry = run(P.ring.y, s, ctx);
          if (isNum(rx) && isNum(ry)) Object.assign(box, { ringX: rx, ringY: ry });
        }
        if (!P.f3) return { id: P.id, on, ...box, tip: P.tip };
        const target = f3Target(w, P, scope);
        inst.targets.set(P.id, target);
        const st = target ? w.f3.controls[P.f3.control].states[target] : null;
        return { id: P.id, on, ...box, tip: P.tip, control: P.f3.control, state: target, hold: Boolean(st && st.hold), can: Boolean(st && st.can) };
      });
      if (inst.pending && inst.untilNow.get(inst.pending.id)) inst.pending = null;
      const raw = w.hasState ? scope.state : "";
      const data = dataOf(w, scope, layers);
      // The app's no data wins; a file can add its own, never hide the app's.
      const state = data.none || raw === undefined ? "nd" : STATES.has(raw) ? raw : "";
      return { state, missing: state === "nd" ? [] : data.missing, layers, press, step, steps: CAPS.steps - ctx.steps, moving: ctx.moving || Boolean(inst.pending) || Boolean(inst.step) };
    } catch (e) {
      if (!(e instanceof Stop)) throw e;
      inst.failed = e.message;
      return { failed: e.message, state: "", layers: [], press: [] };
    }
  }

  const drawn = (out) => (out.items ? out.items.length === 0 || out.items.some((o) => !o.hidden) : !out.hidden);
  /**
   * The binds the drawn layers read: none of them there is the app's NO DATA, some missing its
   * smaller mark. Views of one mode count as there when any of them is known.
   */
  function dataOf(w, scope, layers) {
    const read = new Set();
    layers.forEach((out, i) => { if (drawn(out)) for (const b of w.layerReads[i]) read.add(b); });
    return missingOf(w, scope, read);
  }
  /**
   * The app's own data, not the game's: a value's scale and the app.* values are there whatever
   * the game sends, so they never keep NO DATA away.
   */
  const appData = (b) => Boolean(b.press) || Boolean(b.sequence) || (Boolean(b.value) && (b.as === "scale" || b.value.startsWith("app.")));
  /** Of the binds `read`, those missing; none of the game's there is NO DATA. */
  function missingOf(w, scope, read) {
    if (!read || !read.size) return { none: false, missing: [] };
    const modeKnown = new Set();
    for (const b of w.binds) if (b.mode && scope[b.name] !== undefined) modeKnown.add(b.mode);
    const reads = w.binds.filter((b) => read.has(b.name));
    const missing = reads.filter((b) => scope[b.name] === undefined && !(b.mode && modeKnown.has(b.mode)));
    const game = reads.filter((b) => !appData(b));
    // A press type always has a state to show, so its look is never NO DATA.
    const pressed = reads.some((b) => b.press && scope[b.name] !== undefined);
    return { none: !pressed && game.length > 0 && missing.filter((b) => !appData(b)).length === game.length, missing: missing.map((b) => b.name) };
  }

  /**
   * Binds named formulas lazily: each runs on its first read, at the time and repeat item it was
   * bound at. A let nothing drawn reads costs nothing, and its phase() or smooth() never keeps the
   * widget redrawing (a lever's blink while it is still, say).
   */
  function bindLets(lets, scope, ctx) {
    const item = ctx.item, t = ctx.t;
    for (const [name, n] of lets) {
      let done = false, value;
      Object.defineProperty(scope, name, {
        configurable: true, enumerable: true,
        get() {
          if (done) return value;
          const was = [ctx.item, ctx.t];
          ctx.item = item;
          ctx.t = t;
          try { value = run(n, scope, ctx); } finally { [ctx.item, ctx.t] = was; }
          done = true;
          return value;
        },
      });
    }
  }

  function layerOut(L, scope, ctx) {
    charge(ctx);
    if (!L.repeat) {
      const s = L.lets.length ? Object.create(scope) : scope;
      bindLets(L.lets, s, ctx);
      return single(L, s, ctx);
    }
    const items = [];
    const R = L.repeat;
    const outer = ctx.item;
    const one = (s, i) => {
      charge(ctx);
      ctx.item = `${outer}/${L.id}.${i}`;
      bindLets(L.lets, s, ctx);
      items.push(single(L, s, ctx));
      ctx.item = outer;
    };
    if (R.each) {
      const list = scope[R.each];
      if (!Array.isArray(list)) return { items };
      if (list.length > CAPS.repeat) throw new Stop(`repeat over ${CAPS.repeat}`);
      list.forEach((it, i) => {
        const s = Object.create(scope);
        for (const f of R.fields) s[`${R.as}.${f}`] = it[f];
        if (R.index) s[R.index] = i;
        one(s, i);
      });
      return { items };
    }
    const from = run(R.from, scope, ctx), to = run(R.to, scope, ctx), step = run(R.step, scope, ctx);
    if (!isNum(from) || !isNum(to) || !isNum(step)) return { items };
    if (step <= 0) throw new Stop("repeat step not above 0");
    // The count is fixed before the loop: adding a tiny step to a large number may not change it.
    const span = (to - from) / step;
    if (!(span < CAPS.repeat)) throw new Stop(`repeat over ${CAPS.repeat}`);
    const count = span < 0 ? 0 : Math.floor(span + 1e-9) + 1;
    for (let i = 0; i < count; i++) {
      const s = Object.create(scope);
      s[R.as] = from + i * step;
      one(s, i);
    }
    return { items };
  }

  const inLimit = (x) => isNum(x) && Math.abs(x) <= ATTR_LIMIT;
  const OFF = { on: false };
  // Hidden by its own `show`: not drawn, so its binds do not count for no data.
  const HIDDEN = { on: false, hidden: true };

  /** Paint, colour, filter and dash: names from the app's lists, numbers held to their range. */
  function paintOut(L, s, ctx, out) {
    const f = L.f;
    const p = {};
    for (const k of ["fill", "stroke"]) {
      if (!f[k]) continue;
      const v = run(f[k], s, ctx);
      if (own(COLOURS, v) || own(PAINTS, v) || hatchOf(v)) p[k] = v;
    }
    if (f.strokeWidth) {
      const v = run(f.strokeWidth, s, ctx);
      if (isNum(v)) p.strokeWidth = Math.min(CAPS.strokeWidth, Math.max(0, v));
    }
    if (f.filter) {
      const v = run(f.filter, s, ctx);
      if (FILTERS.has(v)) p.filter = v;
    }
    if (f.dash) {
      const len = run(f.dash, s, ctx), off = f.dashOffset ? run(f.dashOffset, s, ctx) : 0;
      if (isNum(len) && isNum(off)) p.dash = [Math.min(1, Math.max(0, len)), mod(off, 1)];
    }
    if (f.dashes) {
      const d = run(f.dashes, s, ctx);
      if (d === "dashed") p.dashes = true;
      else if (d === "rule") p.dashes = "rule";
    }
    if (f.ends && run(f.ends, s, ctx) === "theme") p.ends = true;
    out.paint = p;
  }
  /** A hatch paint, "hatch:<colour>": stripes in one of the colours. */
  const hatchOf = (v) => (typeof v === "string" && v.startsWith("hatch:") && own(COLOURS, v.slice(6)) && v !== "hatch:none" ? v.slice(6) : undefined);

  // Per type: the number keys, and which of them must be there.
  const NUMS = {
    group: [["x", "y", "scale", "tilt"], []],
    line: [["x1", "y1", "x2", "y2"], ["x1", "y1", "x2", "y2"]],
    rect: [["x", "y", "w", "h", "rx"], ["x", "y", "w", "h"]],
    circle: [["cx", "cy", "r"], ["cx", "cy", "r"]],
    arc: [["cx", "cy", "r", "from", "to"], ["cx", "cy", "r", "from", "to"]],
    path: [["x", "y"], []],
    icon: [["x", "y", "size"], ["x", "y", "size"]],
  };
  /** A layer's number keys into out.a; false when one it needs is missing or out of range. */
  function nums(L, s, ctx, out) {
    const [keys, need] = NUMS[L.type];
    for (const k of keys) {
      const v = L.f[k] ? run(L.f[k], s, ctx) : undefined;
      if (v === undefined && !need.includes(k)) continue;
      if (!inLimit(v)) return false;
      out.a[k] = v;
    }
    return true;
  }
  function single(L, s, ctx) {
    if (++ctx.elements > CAPS.elements) throw new Stop(`over ${CAPS.elements} shapes`);
    const f = L.f;
    if (L.name !== undefined && L.name !== ctx.image) return HIDDEN;
    if (L.type === "picture") return own(ctx.inst.widget.pictures, ctx.image) ? { on: true, a: { w: ctx.W, h: ctx.H }, paint: {}, picture: ctx.image } : HIDDEN;
    if (f.show && run(f.show, s, ctx) !== true) return HIDDEN;
    const out = { on: true, a: {}, cls: classOut(L, s, ctx) };
    paintOut(L, s, ctx, out);
    if (f.opacity) {
      const o = run(f.opacity, s, ctx);
      if (!isNum(o)) return OFF;
      out.a.opacity = Math.min(1, Math.max(0, o));
    }
    switch (L.type) {
      case "group": {
        if (!nums(L, s, ctx, out)) return OFF;
        if (out.a.scale !== undefined && !(out.a.scale >= SCALE_RANGE[0] && out.a.scale <= SCALE_RANGE[1])) return OFF;
        if (out.a.tilt !== undefined) out.a.tilt = Math.min(30, Math.max(-30, out.a.tilt));
        out.axis = L.axis;
        out.clip = L.clip;
        if (L.mask) {
          const m = {};
          for (const k of ["x", "y", "w", "h"]) m[k] = run(L.mask.f[k], s, ctx);
          if (!["x", "y", "w", "h"].every((k) => inLimit(m[k])) || m.w <= 0 || m.h <= 0) return OFF;
          out.mask = m;
        }
        const saved = [ctx.ox, ctx.scale, ctx.tiltH, ctx.tiltV, ctx.kx, ctx.ky];
        ctx.ox += (out.a.x || 0) * ctx.scale;
        ctx.kx += out.a.x || 0;
        ctx.ky += out.a.y || 0;
        ctx.scale *= out.a.scale === undefined ? 1 : out.a.scale;
        if (out.a.tilt !== undefined) {
          // The tilt matrix foreshortens its axis by cos(tilt): "x" squeezes height, "y" width.
          if (out.axis === "x") ctx.tiltV *= Math.cos(rad(out.a.tilt));
          else ctx.tiltH *= Math.cos(rad(out.a.tilt));
        }
        out.kids = L.layers.map((K) => layerOut(K, s, ctx));
        [ctx.ox, ctx.scale, ctx.tiltH, ctx.tiltV, ctx.kx, ctx.ky] = saved;
        return out;
      }
      case "line": return nums(L, s, ctx, out) ? out : OFF;
      case "rect": return nums(L, s, ctx, out) && out.a.w >= 0 && out.a.h >= 0 ? out : OFF;
      case "circle": return nums(L, s, ctx, out) && out.a.r >= 0 ? out : OFF;
      case "arc": return nums(L, s, ctx, out) && out.a.r >= 0 ? out : OFF;
      case "path": out.d = L.d; return nums(L, s, ctx, out) ? out : OFF;
      case "icon": {
        const st = f.state ? run(f.state, s, ctx) : undefined;
        const map = L.names || L.files;
        out.icon = map[iconStateOf(map, st)];
        if (L.files) out.iconState = iconStateOf(ctx.inst.widget.icons[out.icon], st);
        return nums(L, s, ctx, out) && out.a.size > 0 ? out : OFF;
      }
      case "text": return textOut(L, s, ctx, out);
      case "box": return boxOut(L, s, ctx, out);
      case "row": return rowOut(L, s, ctx, out);
      case "trace": return traceOut(L, s, ctx, out);
      case "key": {
        const gone = missingOf(ctx.inst.widget, s, L.meaningBinds);
        return Object.assign(out, keyModule().out(L, { run: (tree) => run(tree, s, ctx), nd: gone.none, part: gone.missing.length > 0, ox: ctx.kx, oy: ctx.ky, W: ctx.W, H: ctx.H, reads: ctx.reads }));
      }
    }
    return OFF;
  }

  function classOut(L, s, ctx) {
    if (!L.f.role && !L.f.tone) return "";
    const list = [];
    if (L.f.role) {
      const role = run(L.f.role, s, ctx);
      if (ROLES.has(role)) list.push(`r-${role}`);
    }
    if (L.f.tone) {
      const tone = run(L.f.tone, s, ctx);
      if (TONES.has(tone)) list.push(`t-${tone}`);
    }
    return list.join(" ");
  }

  /** The least size a text may draw at, in its own units: the app's floor, whatever the file says. */
  /**
   * The least size a text may take in its own units, as the page's floor measures drawn text: by
   * its scale on screen, the group scales, its squeeze (scaleX) and any tilt counted, on the
   * narrower axis.
   */
  function floorSize(size, cls, ctx, scaleX) {
    const least = isLabel(cls) ? Math.max(MIN_TEXT, ctx.fsLabel) : MIN_TEXT;
    const onScreen = ctx.scale * Math.min(scaleX * ctx.tiltH, ctx.tiltV);
    return Math.max(size, least / onScreen);
  }
  /**
   * A text cut with an ellipsis to its width: measured by role in the page's font where it can
   * (measureTitle), else by the estimate. `o` is the text as drawn (its size asked, class, squeeze).
   */
  function shorten(s, o, width, ctx) {
    const role = (/(^| )(r-[a-z]+)( |$)/.exec(o.cls || "") || [])[2] || "r-label";
    const inLine = /(^| )in-line( |$)/.test(o.cls || "") ? " in-line" : "";
    const sx = o.a.scaleX || 1;
    const label = labelOf(o.cls, ctx);
    const m = (t) => {
      const got = ctx.measureTitle && ctx.measureTitle(t, o.asked, role + inLine);
      return (isNum(got) && got > 0 ? got : measure(t, o.asked, ctx.mono, label)) * sx;
    };
    if (m(s) <= width) return s;
    const cutAt = (n) => `${s.slice(0, n - 1).trimEnd()}…`;
    // The longest cut that fits, by halves: a long text costs a few measures, not one a letter.
    let lo = 1, hi = s.length - 1;
    while (lo < hi) {
      const mid = Math.ceil((lo + hi) / 2);
      if (m(cutAt(mid)) <= width) lo = mid; else hi = mid - 1;
    }
    return lo >= 2 ? cutAt(lo) : "";
  }
  /**
   * A title in its width, as the page fits its panel titles: whole at its size; else smaller, down
   * to the text floor; else without the theme's title mark ("// "), at its size or smaller; else
   * cut with an ellipsis at the floor. Measured by the page where it can (measureTitle), else by
   * the estimate.
   */
  function fitTitle(text, size, width, ctx) {
    const m = (t) => {
      const got = ctx.measureTitle && ctx.measureTitle(t, size);
      return isNum(got) && got > 0 ? got : measure(t, size, ctx.mono, labelOf("r-title", ctx));
    };
    const at = (t) => {
      // Whole pixels and a 4% margin, as the page shrinks a title that overflows its box.
      const w = Math.round(m(t));
      if (w <= width) return { text: t, size };
      const smaller = ((size * width) / w) * 0.96;
      return smaller >= MIN_TEXT ? { text: t, size: smaller } : null;
    };
    const pre = ctx.titlePre;
    const bare = pre && text.startsWith(pre) ? text.slice(pre.length) : null;
    const fitted = at(text) || (bare && at(bare));
    if (fitted) return fitted;
    const last = bare || text;
    const atFloor = MIN_TEXT / size;
    // Still too wide at the floor: two lines, broken at a space, as the page's floor wraps a title.
    const words = last.split(" ");
    for (let i = words.length - 1; i >= 1; i--) {
      const [one, two] = [words.slice(0, i).join(" "), words.slice(i).join(" ")];
      if (m(one) * atFloor <= width && m(two) * atFloor <= width) return { text: one, text2: two, size: MIN_TEXT };
    }
    // Else cut with an ellipsis, as long as it fits there.
    for (let n = last.length - 1; n >= 2; n--) {
      const t = `${last.slice(0, n - 1).trimEnd()}…`;
      if (m(t) * atFloor <= width) return { text: t, size: MIN_TEXT };
    }
    return null;
  }
  /** Two lines broken at the space nearest the middle, each measured in the page's font; null if one line fits or two do not. */
  function wrapInTwo(str, out, width, ctx) {
    const role = (/(^| )(r-[a-z]+)( |$)/.exec(out.cls || "") || [])[2] || "r-label";
    const m = (t) => {
      const got = ctx.measureTitle && ctx.measureTitle(t, out.asked, role);
      return (isNum(got) && got > 0 ? got : measure(t, out.asked, ctx.mono, labelOf(out.cls, ctx))) * (out.a.scaleX || 1);
    };
    if (m(str) <= width) return null;
    const spaces = [...str.matchAll(/ /g)].map((x) => x.index).sort((a, b) => Math.abs(a - str.length / 2) - Math.abs(b - str.length / 2));
    for (const i of spaces) {
      const pair = [str.slice(0, i).trimEnd(), str.slice(i + 1).trimStart()];
      if (pair[0] && pair[1] && m(pair[0]) <= width && m(pair[1]) <= width) return pair;
    }
    return null;
  }
  function textBits(T, s, ctx, out) {
    const str = asText(T.f.text ? run(T.f.text, s, ctx) : "");
    if (str === undefined || str === "") return false;
    const size = T.f.size ? run(T.f.size, s, ctx) : ctx.fsLabel;
    if (!isNum(size) || size <= 0 || size > 400) return false;
    if (T.f.scaleX) {
      const sx = run(T.f.scaleX, s, ctx);
      if (!isNum(sx) || sx < SCALE_RANGE[0] || sx > SCALE_RANGE[1]) return false;
      out.a.scaleX = sx;
    }
    // Fitting measures the size asked for, as the library looks do; the floor applies when drawn.
    out.asked = size;
    out.a.size = floorSize(size, out.cls, ctx, out.a.scaleX || 1);
    const anchor = T.f.anchor ? run(T.f.anchor, s, ctx) : "start";
    out.a.anchor = ANCHORS.has(anchor) ? anchor : "start";
    let str2 = cut(str);
    const title = /(^| )r-title( |$)/.test(out.cls || "");
    // A word set as a line of HTML text takes the page's text spacing, not the drawing's.
    if (T.line) out.cls = out.cls ? `${out.cls} in-line` : "in-line";
    out.titleSize = title ? size : 0;
    out.lineSize = title || T.line ? size : 0;
    if (T.fit && title && !out.a.scaleX) {
      let width = run(T.fit, s, ctx);
      if (!isNum(width)) return false;
      const room = ctx.titleRoom && ctx.titleRoom();
      if (isNum(room) && room > 0) width = Math.min(width, room);
      const t = fitTitle(str2, size, width, ctx);
      if (!t) return false;
      str2 = t.text;
      out.text2 = t.text2;
      out.asked = t.size;
      // The text floor on screen, the group scales and any tilt counted, as floorSize counts them.
      out.a.size = Math.max(t.size, MIN_TEXT / (ctx.scale * Math.min(ctx.tiltH, ctx.tiltV)));
    } else if (T.fit) {
      const width = run(T.fit, s, ctx);
      if (!isNum(width)) return false;
      const two = T.fitLines === 2 && wrapInTwo(str2, out, width, ctx);
      if (two) {
        [str2, out.text2] = two;
        out.text = str2;
        return true;
      }
      str2 = shorten(str2, out, width, ctx);
      if (!str2) return false;
    }
    out.text = str2;
    return true;
  }
  /**
   * A title, or a text with `line`, sits in its line as the page sets a line of text: the file's y
   * names the baseline of a line whose top is a size above it (pad + fsLabel for a panel title);
   * the page moves the baseline to where its font puts it in that line (`line` times the size
   * tall, 1 for a title), at the size drawn. A title's rule sits half a size under its line.
   * Without the page (tests), the baseline stays where the file put it.
   */
  function placeLine(out, L, ctx) {
    const top = out.a.y - out.lineSize;
    const role = (/(^| )(r-[a-z]+)( |$)/.exec(out.cls || "") || [])[2] || "r-label";
    const base = ctx.titleBase && ctx.titleBase(out.a.size, L.line || 1, role);
    // A whole pixel, as the page sets a line's baseline.
    if (isNum(base) && base > 0) out.a.y = Math.round(top + base);
    if (out.titleSize) ctx.titleBottom = out.ruleY = top + out.a.size * (out.text2 ? 2.55 : 1.5);
  }
  const ZERO = { k: "lit", v: 0 };
  // Group scale and text squeeze: positive and within reason, so no text can be flipped or crushed.
  const SCALE_RANGE = [0.05, 20];
  function textOut(L, s, ctx, out) {
    if (!textBits(L, s, ctx, out)) return OFF;
    for (const k of ["x", "y"]) {
      const v = run(L.f[k] || ZERO, s, ctx);
      if (!inLimit(v)) return OFF;
      out.a[k] = v;
    }
    // Two lines from fit stay centred on the line the file named.
    if (out.text2 && L.fitLines === 2) out.a.y -= out.a.size * 0.525;
    if (out.lineSize) placeLine(out, L, ctx);
    if (L.skip) {
      const width = textw(out.text, out.asked, ctx.mono) * (out.a.scaleX || 1) * ctx.scale;
      const x = ctx.ox + out.a.x * ctx.scale;
      const left = out.a.anchor === "start" ? x : out.a.anchor === "end" ? x - width : x - width / 2;
      const last = ctx.overlap.has(L.id) ? ctx.overlap.get(L.id) : -Infinity;
      if (left < last + 6 || left < ctx.pad || left + width > ctx.W - ctx.pad) return OFF;
      ctx.overlap.set(L.id, left + width);
    }
    return out;
  }
  function rowOut(L, s, ctx, out) {
    const x = run(L.f.x || ZERO, s, ctx), y = run(L.f.y || ZERO, s, ctx);
    const width = L.f.width ? run(L.f.width, s, ctx) : ctx.W;
    if (!inLimit(x) || !inLimit(y) || !isNum(width)) return OFF;
    const items = [];
    for (const I of L.items) {
      if (++ctx.elements > CAPS.elements) throw new Stop(`over ${CAPS.elements} shapes`);
      if (I.f.show && run(I.f.show, s, ctx) !== true) continue;
      const o = { on: true, a: {}, cls: classOut(I, s, ctx) };
      if (L.line) o.cls = o.cls ? `${o.cls} in-line` : "in-line";
      paintOut(I, s, ctx, o);
      if (I.f.opacity) {
        const op = run(I.f.opacity, s, ctx);
        if (!isNum(op)) continue;
        o.a.opacity = Math.min(1, Math.max(0, op));
      }
      if (!textBits(I, s, ctx, o)) continue;
      items.push({ o, I, width: wordWidth(o, ctx) });
    }
    const gapV = L.gapF ? run(L.gapF, s, ctx) : L.gap;
    if (!isNum(gapV)) return OFF;
    const gap = Math.min(100, Math.max(0, gapV));
    const used = () => items.reduce((sum, it) => sum + it.width, 0) + gap * Math.max(0, items.length - 1);
    for (const it of items.filter((x2) => x2.I.shorten)) {
      if (used() <= width) break;
      const room = Math.max(0, it.width - (used() - width));
      it.o.text = shorten(it.o.text, it.o, room, ctx);
      if (it.o.text) it.width = wordWidth(it.o, ctx);
      else items.splice(items.indexOf(it), 1);
    }
    while (items.length && used() > width) items.pop();
    // A centred row is one run of words, centred on x, as the page centres a line.
    const anchor = L.f.anchor ? run(L.f.anchor, s, ctx) : "start";
    if (anchor === "middle") {
      let left = x - used() / 2;
      for (const it of items) { it.o.a.x = left; it.o.a.anchor = "start"; left += it.width + gap; }
    } else {
      let left = x, right = x + width;
      for (const it of items.filter((x2) => !x2.I.end)) { it.o.a.x = left; it.o.a.anchor = "start"; left += it.width + gap; }
      for (const it of items.filter((x2) => x2.I.end).reverse()) { it.o.a.x = right; it.o.a.anchor = "end"; right -= it.width + gap; }
    }
    // A row with `line` is one line of text: its baseline is where the page puts it for the
    // largest word, and every word sits on it.
    let base = y;
    const big = L.line && items.reduce((a, it) => (!a || it.o.asked > a.o.asked ? it : a), null);
    if (big) {
      const o = { a: { y, size: big.o.a.size }, lineSize: big.o.asked, cls: big.o.cls };
      placeLine(o, L, ctx);
      base = o.a.y;
    }
    out.kids = items.map((it) => { it.o.a.y = base; return it.o; });
    return out;
  }

  /** A row word's width: measured by the page where it can (cached per text, size and role), else the estimate. */
  function wordWidth(o, ctx) {
    const role = (/(^| )(r-[a-z]+)( |$)/.exec(o.cls || "") || [])[2] || "r-label";
    const inLine = /(^| )in-line( |$)/.test(o.cls || "") ? " in-line" : "";
    const got = ctx.measureTitle && !o.a.scaleX && ctx.measureTitle(o.text, o.asked, role + inLine);
    return isNum(got) && got > 0 ? got : measure(o.text, o.asked, ctx.mono, labelOf(o.cls, ctx)) * (o.a.scaleX || 1);
  }

  // Widgets on a board (mounted), for the board's cap on trace samples.
  const onBoard = new Set();
  function reserveSamples(inst, id, need) {
    inst.need.set(id, need);
    if (!onBoard.has(inst)) return;
    let total = 0;
    for (const other of onBoard) for (const n of other.need.values()) total += n;
    if (total > CAPS.boardSamples) {
      inst.need.clear();
      throw new Stop("too many trace samples on the board");
    }
  }
  function traceOut(L, s, ctx, out) {
    const v = {};
    for (const k of ["x0", "x1", "seconds", "y", "amp"]) {
      v[k] = run(L.f[k] || ZERO, s, ctx);
      if (!inLimit(v[k])) return OFF;
    }
    // At least one sample long, so the speed (px a second) stays within what the page can draw.
    if (v.seconds < SAMPLE_DT || v.seconds > 60) return OFF;
    reserveSamples(ctx.inst, L.id, Math.ceil(v.seconds / SAMPLE_DT) + 2);
    let hist = ctx.inst.traces.get(L.id);
    if (!hist) ctx.inst.traces.set(L.id, (hist = { t: undefined, pts: [] }));
    const now = ctx.t;
    if (!ctx.reduced) {
      if (hist.t === undefined) hist.t = now - SAMPLE_DT;
      else if (now - hist.t > MAX_CATCH_UP) {
        hist.pts.push([hist.t + SAMPLE_DT, undefined]);
        hist.t = now - MAX_CATCH_UP;
      }
      for (let ts = hist.t + SAMPLE_DT; ts <= now + 1e-9; ts += SAMPLE_DT) {
        ctx.t = ts;
        const ss = Object.create(s);
        bindLets(L.sampleLets, ss, ctx);
        const y = run(L.sample, ss, ctx);
        hist.pts.push([ts, isNum(y) ? y : undefined]);
        hist.t = ts;
      }
      ctx.t = now;
      ctx.moving = true;
    }
    const keep = now - v.seconds - SAMPLE_DT;
    let drop = 0;
    while (drop < hist.pts.length && hist.pts[drop][0] < keep) drop++;
    if (drop) hist.pts.splice(0, drop);
    // Where each sample sits: x = x1 - (now - ts) * speed, y = y - amp * sample.
    out.samples = hist.pts;
    out.scroll = { x0: v.x0, x1: v.x1, now, speed: (v.x1 - v.x0) / v.seconds, y: v.y, amp: v.amp, keep };
    if (L.sweep) out.sweep = { start: now - mod(now, v.seconds), seconds: v.seconds };
    const last = hist.pts[hist.pts.length - 1];
    if (L.f.head && last && last[1] !== undefined) {
      const r = run(L.f.head, s, ctx);
      const cx = out.sweep ? v.x0 + (last[0] - out.sweep.start) * out.scroll.speed : v.x1 - (now - last[0]) * out.scroll.speed;
      const cy = v.y - v.amp * last[1];
      if (inLimit(r) && r > 0 && inLimit(cx) && inLimit(cy)) out.head = { cx, cy, r };
    }
    return out;
  }
  /** A trace layer's points on screen, null where a sample is missing. */
  function tracePoints(out) {
    const { x1, now, speed, y, amp } = out.scroll;
    return out.samples.map(([ts, v]) => (v === undefined ? null : [x1 - (now - ts) * speed, y - amp * v]));
  }

  /**
   * Path data from points fed in order, per px column its first, least, largest and last, so a
   * spike stays. `onColumn(text, lead)` gets each column's path text as the column closes, and
   * where the pen was before it ("" when it was up).
   */
  function columns(onColumn) {
    let col = null, down = false, last = "", i = 0;
    const text = (c, penDown) => {
      const keep = [c.first, c.lo, c.hi, c.last].filter((p, j, a) => a.indexOf(p) === j).sort((p, q) => p.i - q.i);
      let d = "";
      for (const p of keep) {
        d += `${penDown ? "L" : "M"}${r2(p.x)} ${r2(p.y)}`;
        penDown = true;
      }
      return d;
    };
    const close = () => {
      if (!col) return;
      const lead = down ? last : "";
      const d = text(col, down);
      down = true;
      last = `${r2(col.last.x)} ${r2(col.last.y)}`;
      col = null;
      onColumn(d, lead);
    };
    return {
      add(x, y) {
        const pt = { x, y, i: i++ };
        const c = Math.round(x);
        if (col && col.c !== c) close();
        if (!col) col = { c, first: pt, lo: pt, hi: pt, last: pt };
        else {
          if (y < col.lo.y) col.lo = pt;
          if (y > col.hi.y) col.hi = pt;
          col.last = pt;
        }
      },
      gap() {
        close();
        down = false;
      },
      close,
      /** The column still open, as path text; it stays open. */
      openText: () => (col ? text(col, down) : ""),
      /** Where the pen is; "" when it is up. */
      pen: () => (down ? last : ""),
    };
  }
  // A sweep leaves this much of the last pass cleared ahead of the pen, as a monitor does.
  const SWEEP_ERASE = 0.25;
  /** A sweep trace's two passes as path data: this pass from the left, and what is left of the last. */
  function sweepD(out) {
    const { x0, now, speed, y, amp } = out.scroll;
    const { start, seconds } = out.sweep;
    const pass = (from, to, shift) => traceD(out.samples.filter(([ts]) => ts >= from && ts <= to).map(([ts, v]) => (v === undefined ? null : [x0 + (ts - start + shift) * speed, y - amp * v])));
    return { now: pass(start, now, 0), old: now - start + SWEEP_ERASE < seconds ? pass(now - seconds + SWEEP_ERASE, start - 1e-9, seconds) : "" };
  }
  /** A trace's points as path data, by px column. */
  function traceD(points) {
    let d = "";
    const cols = columns((text) => { d += text; });
    for (const p of points) {
      if (p) cols.add(p[0], p[1]);
      else cols.gap();
    }
    cols.close();
    return d;
  }

  /** A press at (x, y) in the widget: the last listed area there gives the intent, or null. */
  /** The press area at x, y in the last frame (the topmost), or null. */
  function hitTest(frameOut, x, y) {
    if (!frameOut || frameOut.failed) return null;
    const hit = frameOut.press.filter((p) => p.on && x >= p.x && x <= p.x + p.w && y >= p.y && y <= p.y + p.h).pop();
    return hit ? hit.id : null;
  }
  function press(inst, frameOut, x, y, t) {
    const id = hitTest(frameOut, x, y);
    return id === null ? null : pressArea(inst, id, t);
  }
  /** A press on one area: starts its wait and its steps, and gives what to send. */
  function pressArea(inst, id, t) {
    const P = inst.widget.press.find((p) => p.id === id);
    if (!P) return null;
    if (P.f3) {
      const target = inst.targets.get(P.id) || f3Target(inst.widget, P, null, inst);
      if (!target) return null;
      inst.last.set(P.f3.control, target);
      inst.pressed = { id: P.id, control: P.f3.control, state: target };
    }
    if (P.until && P.wait > 0 && !inst.untilNow.get(P.id)) inst.pending = { id: P.id, at: t, wait: P.wait };
    if (Object.keys(P.steps).length) inst.step = { id: P.id, at: t, steps: P.steps, refused: false };
    if (P.f3) {
      const st = inst.widget.f3.controls[P.f3.control].states[inst.pressed.state];
      return { id: P.id, send: { control: P.f3.control, state: inst.pressed.state }, hold: st.hold === true, resolved: st.send };
    }
    return { id: P.id, send: Object.assign({}, P.send) };
  }
  /** The service's answer to a press: a refusal turns its "sent" step into "refused". */
  function answered(inst, id, ok) {
    if (inst.step && inst.step.id === id && !ok) inst.step.refused = true;
  }

  // ------------------------------------------------------------ drawing (the page only)

  const SVG = "http://www.w3.org/2000/svg";
  function r2(x) { return String(Math.round(x * 100) / 100); }
  const arcD = (a) => {
    const p = (deg) => [a.cx + a.r * Math.cos(rad(deg)), a.cy + a.r * Math.sin(rad(deg))];
    const [x0, y0] = p(a.from);
    const [x1, y1] = p(a.to);
    return `M${x0.toFixed(2)} ${y0.toFixed(2)} A${a.r} ${a.r} 0 ${a.to - a.from > 180 ? 1 : 0} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
  };
  /** The app's tilt: foreshortened on its axis, the near edge a little larger, as a 2D matrix about the origin. */
  function tiltMatrix(deg, axis) {
    const c = Math.cos(rad(deg)), k = Math.sin(rad(deg)) * 0.12;
    return axis === "x" ? `matrix(1 0 ${r2(-k)} ${r2(c)} 0 0)` : `matrix(${r2(c)} ${r2(k)} 0 1 0 0)`;
  }
  const TAG = { group: "g", line: "line", rect: "rect", circle: "circle", arc: "path", path: "path", text: "text", box: "text", row: "g", trace: "g", icon: "g", key: "g", picture: "g" };

  let mounts = 0;
  function el(tag, attrs) {
    const e = document.createElementNS(SVG, tag);
    for (const k of Object.keys(attrs || {})) e.setAttribute(k, attrs[k]);
    return e;
  }
  /** Each widget's own copies of the app's paints and filters, so ids never clash on the board. */
  function buildDefs(svg, prefix) {
    const defs = el("defs");
    for (const name of Object.keys(PAINTS)) {
      const [kind, stops, dir] = PAINTS[name];
      const g = kind === "linear" ? el("linearGradient", { id: `${prefix}-${name}`, x1: dir[0], y1: dir[1], x2: dir[2], y2: dir[3] }) : el("radialGradient", { id: `${prefix}-${name}` });
      for (const [offset, colour, op] of stops) {
        const stop = el("stop", { offset: String(offset) });
        stop.style.stopColor = colour;
        if (op !== undefined) stop.style.stopOpacity = String(op);
        g.appendChild(stop);
      }
      defs.appendChild(g);
    }
    const glow = el("filter", { id: `${prefix}-glow`, x: "-50%", y: "-50%", width: "200%", height: "200%" });
    glow.append(el("feGaussianBlur", { in: "SourceGraphic", stdDeviation: "2.5", result: "b" }), merge(["b", "SourceGraphic"]));
    const xray = el("filter", { id: `${prefix}-xray`, x: "-20%", y: "-20%", width: "140%", height: "140%" });
    xray.append(
      el("feMorphology", { in: "SourceAlpha", operator: "erode", radius: "1.5", result: "in" }),
      el("feComposite", { in: "SourceGraphic", in2: "in", operator: "out", result: "rim" }),
      el("feGaussianBlur", { in: "rim", stdDeviation: "3", result: "soft" }),
      merge(["soft", "rim", "SourceGraphic"]),
    );
    defs.append(glow, xray);
    svg.appendChild(defs);
  }
  function merge(ins) {
    const m = el("feMerge");
    for (const i of ins) m.appendChild(el("feMergeNode", { in: i }));
    return m;
  }

  function setAttr(e, k, v) {
    const cache = e._a || (e._a = {});
    if (cache[k] === v) return;
    cache[k] = v;
    if (v === null) e.removeAttribute(k);
    else e.setAttribute(k, v);
  }
  function setStyle(e, k, v) {
    const cache = e._s || (e._s = {});
    if (cache[k] === v) return;
    cache[k] = v;
    e.style.setProperty(k, v === null ? "" : v);
  }
  /** A number attribute, to 2 places; compared as a number, so an unchanged one costs no string. */
  function setNum(e, k, x) {
    const cache = e._n || (e._n = {});
    const v = Math.round(x * 100) / 100;
    if (cache[k] === v) return;
    cache[k] = v;
    // A geometry length set as a number skips building and parsing a string.
    const length = e[k] && e[k].baseVal;
    if (length && typeof length.value === "number") length.value = v;
    else e.setAttribute(k, String(v));
  }
  /** Compare-before-write for the root's own properties and flags. */
  function setProp(e, k, v) {
    if (e[k] !== v) e[k] = v;
  }
  const showEl = (e, on) => setAttr(e, "display", on ? null : "none");

  /** A layer's nodes, built once; a repeat keeps a pool that only grows. */
  function buildSlot(L, parent, view) {
    if (L.repeat) {
      const g = el("g");
      parent.appendChild(g);
      return { L, g, pool: [] };
    }
    return buildSingle(L, parent, view);
  }
  function buildSingle(L, parent, view) {
    const e = el(TAG[L.type]);
    parent.appendChild(e);
    const node = { L, el: e };
    if (L.type === "key") node.key = keyModule().build(view.keys);
    if (L.type === "group") {
      if (L.clip) {
        const id = `${view.prefix}-c${L.id}-${view.clips++}`;
        const cp = el("clipPath", { id });
        cp.appendChild(el("path", { d: L.clip }));
        view.defs.appendChild(cp);
        e.setAttribute("clip-path", `url(#${id})`);
      }
      if (L.mask) {
        const id = `${view.prefix}-m${L.id}-${view.clips++}`;
        const href = view.host.image ? view.host.image(L.mask.image, view.inst.widget.images[L.mask.image]) : null;
        node.mask = el("mask", { id, maskUnits: "userSpaceOnUse" });
        node.maskImage = el("image", { preserveAspectRatio: "none" });
        if (href) node.maskImage.setAttribute("href", href);
        node.mask.appendChild(node.maskImage);
        view.defs.appendChild(node.mask);
        e.setAttribute("mask", `url(#${id})`);
      }
      node.kids = L.layers.map((K) => buildSlot(K, e, view));
    }
    if (L.type === "row") node.texts = [];
    if (L.type === "trace") {
      // The line is drawn where time puts it and slid by one transform; the clip cuts its old end.
      const id = `${view.prefix}-t${view.clips++}`;
      const cp = el("clipPath", { id });
      node.clipRect = el("rect", { y: "-10000", height: "20000" });
      cp.appendChild(node.clipRect);
      view.defs.appendChild(cp);
      node.line = el("g", { "clip-path": `url(#${id})` });
      node.slide = el("g");
      node.line.appendChild(node.slide);
      node.head = el("circle");
      if (L.sweep) {
        node.old = el("path");
        node.now = el("path");
        e.append(node.old, node.now, node.head);
      } else e.append(node.line, node.head);
    }
    // Every icon a layer can show is built once; a frame only shows one and hides the rest.
    if (L.type === "icon" && L.names && view.host.icon) {
      node.names = {};
      for (const name of new Set(Object.values(L.names))) {
        const ic = view.host.icon(name);
        if (ic) { e.appendChild(ic); node.names[name] = ic; }
      }
    }
    if (L.type === "picture") {
      node.pictures = {};
      for (const [name, geometry] of Object.entries(view.inst.widget.pictures)) {
        if (geometry.raster) {
          // Hidden until the first draw picks the shown one, so a remount never flashes both.
          const im = el("image", { preserveAspectRatio: "none", display: "none" });
          const href = view.host.image ? view.host.image(name, geometry.raster) : null;
          if (href) im.setAttribute("href", href);
          node.pictures[name] = im;
        } else node.pictures[name] = buildIcon(geometry, view.keepColours);
        e.appendChild(node.pictures[name]);
      }
    }
    if (L.type === "icon" && L.files) {
      node.files = {};
      for (const file of new Set(Object.values(L.files))) {
        const states = view.inst.widget.icons[file];
        node.files[file] = {};
        for (const st of Object.keys(states)) {
          const box = buildIcon(states[st], view.keepColours);
          e.appendChild(box);
          node.files[file][st] = box;
        }
      }
    }
    return node;
  }

  /**
   * An icon's checked geometry as SVG elements, every attribute set one by one, never as markup.
   * In the theme's colours a file colour becomes the layer's own (currentColor).
   */
  function styleShape(e, sh, keepColours) {
    const paint = (v) => (v === "none" || keepColours ? v : "currentColor");
    if (sh.fill) e.setAttribute("fill", paint(sh.fill));
    if (sh.stroke) e.setAttribute("stroke", paint(sh.stroke));
    if (own(sh, "sw")) e.setAttribute("stroke-width", String(sh.sw));
    if (sh.cap) e.setAttribute("stroke-linecap", sh.cap);
    if (sh.join) e.setAttribute("stroke-linejoin", sh.join);
    if (sh.rule) e.setAttribute("fill-rule", sh.rule);
    if (own(sh, "opacity")) e.setAttribute("opacity", String(sh.opacity));
    if (sh.dash) e.setAttribute("stroke-dasharray", sh.dash.join(" "));
    if (sh.transform) e.setAttribute("transform", `matrix(${sh.transform.join(" ")})`);
  }
  function buildShapes(shapes, parent, keepColours, doc = document) {
    for (const sh of shapes) {
      const e = doc.createElementNS(SVG, sh.t);
      for (const k of SHAPE_KEYS[sh.t]) {
        if (!own(sh, k) || k === "shapes") continue;
        e.setAttribute(k, k === "points" ? sh.points.join(" ") : String(sh[k]));
      }
      styleShape(e, sh, keepColours);
      if (sh.shapes) buildShapes(sh.shapes, e, keepColours, doc);
      parent.appendChild(e);
    }
  }
  /** One icon state as an <svg> of its own, the state's drawing keys on it as on a file's root. */
  function buildIcon(state, keepColours, doc = document) {
    const box = doc.createElementNS(SVG, "svg");
    box.setAttribute("viewBox", state.viewBox.join(" "));
    box.setAttribute("width", "24");
    box.setAttribute("height", "24");
    styleShape(box, state.style, keepColours);
    buildShapes(state.shapes, box, keepColours, doc);
    return box;
  }

  function applySlot(slot, out, view) {
    if (!slot.pool) return applySingle(slot, out, view);
    const items = out.items || [];
    for (let i = 0; i < items.length; i++) {
      if (!slot.pool[i]) slot.pool[i] = buildSingle(slot.L, slot.g, view);
      applySingle(slot.pool[i], items[i], view);
    }
    for (let i = items.length; i < slot.pool.length; i++) {
      showEl(slot.pool[i].el, false);
      hideHtml(slot.pool[i]);
    }
  }
  /**
   * Keys and title rules are HTML beside the SVG, so hiding an SVG group does not hide them: a
   * hidden group or a pool item past a shrunk repeat hides its own, never left with a last state.
   */
  function hideHtml(node) {
    if (node.key) keyModule().apply(node.key, { hidden: true });
    if (node.rule) setProp(node.rule, "hidden", true);
    for (const k of node.kids || []) hideHtml(k);
    for (const k of node.pool || []) hideHtml(k);
  }
  function applyPaint(e, p, view) {
    const last = e._p;
    if (last && last.fill === p.fill && last.stroke === p.stroke && last.strokeWidth === p.strokeWidth && last.filter === p.filter && last.dashes === p.dashes && last.ends === p.ends &&
      (last.dash === p.dash || (last.dash && p.dash && last.dash[0] === p.dash[0] && last.dash[1] === p.dash[1]))) return;
    e._p = p;
    const ref = (v) => (own(PAINTS, v) ? `url(#${view.prefix}-${v})` : hatchOf(v) ? `url(#${hatchDef(view, hatchOf(v))})` : COLOURS[v]);
    setStyle(e, "fill", p.fill ? ref(p.fill) : null);
    setStyle(e, "stroke", p.stroke ? ref(p.stroke) : null);
    setStyle(e, "stroke-width", p.strokeWidth === undefined ? null : `${r2(p.strokeWidth)}px`);
    setAttr(e, "filter", p.filter ? `url(#${view.prefix}-${p.filter})` : null);
    setAttr(e, "pathLength", p.dash ? "1" : null);
    // One lit length and the rest dark: the pattern is the outline's length, so an offset wraps round.
    setAttr(e, "stroke-dasharray", p.dash ? `${r2(p.dash[0])} ${r2(1 - p.dash[0])}` : p.dashes === true ? "3 3" : null);
    setStyle(e, "stroke-dasharray", p.dashes === "rule" ? "var(--wff-rule)" : null);
    setStyle(e, "stroke-linecap", p.ends ? "var(--wff-ends)" : null);
    setAttr(e, "stroke-dashoffset", p.dash ? String(Math.round(-p.dash[1] * 1000) / 1000) : null);
  }
  /** The hatch pattern for one colour, made the first time the widget uses it. */
  function hatchDef(view, colour) {
    const id = `${view.prefix}-hatch-${colour}`;
    if (!view.hatches.has(colour)) {
      view.hatches.add(colour);
      const pat = el("pattern", { id, width: "6", height: "6", patternUnits: "userSpaceOnUse", patternTransform: "rotate(45)" });
      const r = el("rect", { width: "3", height: "6" });
      r.style.fill = COLOURS[colour];
      pat.appendChild(r);
      view.defs.appendChild(pat);
    }
    return id;
  }
  function applyText(e, o, view) {
    const a = o.a;
    if (a.scaleX !== undefined) {
      setAttr(e, "x", null);
      setAttr(e, "y", null);
      if (e._n) {
        delete e._n.x;
        delete e._n.y;
      }
      setAttr(e, "transform", `translate(${r2(a.x)} ${r2(a.y)}) scale(${r2(a.scaleX)} 1)`);
    } else {
      setAttr(e, "transform", null);
      setNum(e, "x", a.x);
      setNum(e, "y", a.y);
    }
    // As a style, so no page class can set it below the floor.
    setStyle(e, "font-size", `${Math.round(a.size * 100) / 100}px`);
    setAttr(e, "text-anchor", a.anchor);
    setAttr(e, "opacity", a.opacity === undefined ? null : r2(a.opacity));
    setAttr(e, "class", o.cls || null);
    applyPaint(e, o.paint || {}, view);
    const shown = o.text2 ? `${o.text}\n${o.text2} ${r2(a.x)}` : o.text;
    if (e._t !== shown) {
      e._t = shown;
      if (!o.text2) e.textContent = o.text;
      else {
        // A title wrapped at the floor: its second line under the first, at the same start.
        const line = (text, dy) => {
          const t = document.createElementNS(SVG, "tspan");
          t.setAttribute("x", r2(a.x));
          if (dy) t.setAttribute("dy", "1.05em");
          t.textContent = text;
          return t;
        };
        e.replaceChildren(line(o.text, false), line(o.text2, true));
      }
    }
  }
  /** A text box: its text, and the whole text on hover when cut. */
  function applyBox(e, o, view) {
    applyText(e, o, view);
    setAttr(e, "data-box", o.box);
    const family = o.font ? `var(--font-${o.font}, var(--font))` : "";
    if (e._font !== family) { e._font = family; e.style.fontFamily = family; }
    let tip = e.querySelector("title");
    if (!o.full) return void (tip && tip.remove());
    if (!tip) e.appendChild((tip = document.createElementNS(SVG, "title")));
    if (tip.textContent !== o.full) tip.textContent = o.full;
  }
  const LINE_KEYS = ["x1", "y1", "x2", "y2"], CIRCLE_KEYS = ["cx", "cy", "r"];

  // Columns per sealed piece of a trace: a frame rewrites only the newest piece's path.
  const CHUNK_COLUMNS = 24;
  // Past this many px from where it started, the trace starts again from its samples, to keep
  // the numbers in the path small.
  const REBASE_PX = 1e5;
  function drawTrace(node, out, view) {
    const sc = out.scroll;
    const samples = out.samples;
    const newest = samples.length ? samples[samples.length - 1][0] : undefined;
    let tc = node.tc;
    const key = `${sc.speed}|${sc.y}|${sc.amp}`;
    if (!tc || tc.key !== key || (sc.now - tc.base) * sc.speed > REBASE_PX || (newest !== undefined && tc.lastTs !== undefined && newest < tc.lastTs)) {
      if (tc) for (const c of tc.chunks) c.el.remove();
      tc = node.tc = { key, base: samples.length ? samples[0][0] : sc.now, chunks: [], lastTs: undefined, ts: 0 };
      tc.cols = columns((text, lead) => addColumn(node, tc, text, lead));
    }
    let from = samples.length;
    while (from > 0 && (tc.lastTs === undefined || samples[from - 1][0] > tc.lastTs)) from--;
    for (let i = from; i < samples.length; i++) {
      const [ts, v] = samples[i];
      tc.ts = ts;
      if (v === undefined) tc.cols.gap();
      else tc.cols.add((ts - tc.base) * sc.speed, sc.y - sc.amp * v);
      tc.lastTs = ts;
    }
    let live = tc.chunks[tc.chunks.length - 1];
    if (!live || live.sealed) live = newChunk(node, tc);
    const open = tc.cols.openText();
    setAttr(live.el, "d", (live.text ? live.text + open : carryOn(tc.cols.pen(), open)) || null);
    while (tc.chunks.length > 1 && tc.chunks[0].lastTs < sc.keep) tc.chunks.shift().el.remove();
    for (const c of tc.chunks) {
      setAttr(c.el, "class", `trace${out.cls ? ` ${out.cls}` : ""}`);
      applyPaint(c.el, out.paint, view);
    }
    setAttr(node.slide, "transform", `translate(${r2(sc.x1 - (sc.now - tc.base) * sc.speed)} 0)`);
    const left = sc.x1 - (sc.now - sc.keep) * sc.speed;
    setNum(node.clipRect, "x", left);
    setNum(node.clipRect, "width", sc.x1 - left + 100);
  }
  function applyKey(node, out, view) {
    const widget = view.inst.widget;
    keyModule().apply(node.key, out.on ? out : { hidden: true }, {
      appIcon: view.host.icon,
      fileIcon: (file, state) => buildIcon(widget.icons[file][iconStateOf(widget.icons[file], state)], view.keepColours),
      holds: view.host.holds,
      hot: view.hot,
      down: view.down,
      step: view.inst.step,
      stepName: view.last ? view.last.step : "",
      readOnly: view.readOnly,
      titlePre: view.host.titlePre,
      labelStep: view.host.labelStep,
      fit: view.host.fit,
    });
  }
  function drawSweep(node, out, view) {
    const d = sweepD(out);
    const cls = out.cls ? ` ${out.cls}` : "";
    setAttr(node.now, "d", d.now || null);
    setAttr(node.old, "d", d.old || null);
    setAttr(node.now, "class", `trace${cls}`);
    setAttr(node.old, "class", `trace old${cls}`);
    applyPaint(node.now, out.paint, view);
    applyPaint(node.old, out.paint, view);
  }
  /** A piece's first path text: where the pen was down, it starts from the pen. */
  const carryOn = (lead, text) => (text.startsWith("L") ? `M${lead}${text}` : text);
  function newChunk(node, tc) {
    const c = { el: el("path"), text: "", n: 0, lastTs: tc.ts, sealed: false };
    node.slide.appendChild(c.el);
    tc.chunks.push(c);
    return c;
  }
  function addColumn(node, tc, text, lead) {
    let c = tc.chunks[tc.chunks.length - 1];
    if (!c || c.sealed) c = newChunk(node, tc);
    c.text += c.text ? text : carryOn(lead, text);
    c.n++;
    c.lastTs = tc.ts;
    if (c.n >= CHUNK_COLUMNS) {
      c.sealed = true;
      setAttr(c.el, "d", c.text);
    }
  }
  /**
   * A title draws the panel title's rule under it, as the page's .panel > .ttl does: a line from
   * the title's start to the right pad, half the title size below its baseline, in the theme's
   * colour. It is HTML in the widget, like the page's title, so its right end is the same pad.
   */
  function titleRule(node, out, view) {
    const on = out.on && Boolean(out.text) && /(^| )r-title( |$)/.test(out.cls || "");
    if (!on) {
      if (node.rule) setProp(node.rule, "hidden", true);
      return;
    }
    if (!node.rule) {
      node.rule = document.createElement("div");
      node.rule.className = "wff-title-rule";
      view.el.insertBefore(node.rule, view.keys);
    }
    setProp(node.rule, "hidden", false);
    const { a } = out;
    setStyle(node.rule, "left", `${r2(!a.anchor || a.anchor === "start" ? a.x : view.layout.pad)}px`);
    // A title in a row has its rule half a size under the row's baseline.
    setStyle(node.rule, "top", `${r2(isNum(out.ruleY) ? out.ruleY : a.y + a.size / 2)}px`);
  }
  function applySingle(node, out, view) {
    const { L, el: e } = node;
    if (L.type === "key") return applyKey(node, out, view);
    showEl(e, out.on);
    if (L.type === "text") titleRule(node, out, view);
    if (!out.on) return void hideHtml(node);
    const a = out.a;
    if (L.type === "text") return applyText(e, out, view);
    if (L.type === "box") return applyBox(e, out, view);
    setAttr(e, "class", out.cls || null);
    setAttr(e, "opacity", a.opacity === undefined ? null : r2(a.opacity));
    if (L.type !== "trace") applyPaint(e, out.paint, view);
    switch (L.type) {
      case "group": {
        const parts = [];
        if (a.x !== undefined || a.y !== undefined) parts.push(`translate(${r2(a.x || 0)} ${r2(a.y || 0)})`);
        if (a.scale !== undefined) parts.push(`scale(${Math.round(a.scale * 1000) / 1000})`);
        if (a.tilt !== undefined) parts.push(tiltMatrix(a.tilt, out.axis));
        setAttr(e, "transform", parts.length ? parts.join(" ") : null);
        if (node.mask) {
          const m = out.mask;
          for (const t of [node.mask, node.maskImage]) {
            setNum(t, "x", m.x);
            setNum(t, "y", m.y);
            setNum(t, "width", m.w);
            setNum(t, "height", m.h);
          }
        }
        node.kids.forEach((k, i) => applySlot(k, out.kids[i], view));
        break;
      }
      case "line": for (const k of LINE_KEYS) setNum(e, k, a[k]); break;
      case "rect":
        setNum(e, "x", a.x);
        setNum(e, "y", a.y);
        setNum(e, "width", a.w);
        setNum(e, "height", a.h);
        setAttr(e, "rx", a.rx === undefined ? null : r2(a.rx));
        break;
      case "circle": for (const k of CIRCLE_KEYS) setNum(e, k, a[k]); break;
      case "arc": setAttr(e, "d", arcD(a)); break;
      case "path":
        setAttr(e, "d", out.d);
        setAttr(e, "transform", a.x === undefined && a.y === undefined ? null : `translate(${r2(a.x || 0)} ${r2(a.y || 0)})`);
        break;
      case "icon":
        setAttr(e, "transform", `translate(${r2(a.x)} ${r2(a.y)}) scale(${Math.round((a.size / 24) * 1000) / 1000})`);
        if (node.names) for (const name of Object.keys(node.names)) showEl(node.names[name], name === out.icon);
        if (node.files) for (const file of Object.keys(node.files)) for (const st of Object.keys(node.files[file])) showEl(node.files[file][st], file === out.icon && st === out.iconState);
        break;
      case "picture":
        for (const [name, box] of Object.entries(node.pictures)) {
          showEl(box, name === out.picture);
          setNum(box, "width", a.w);
          setNum(box, "height", a.h);
        }
        break;
      case "row":
        out.kids.forEach((o, i) => {
          if (!node.texts[i]) { node.texts[i] = el("text"); e.appendChild(node.texts[i]); }
          showEl(node.texts[i], true);
          applyText(node.texts[i], o, view);
        });
        for (let i = out.kids.length; i < node.texts.length; i++) showEl(node.texts[i], false);
        break;
      case "trace":
        if (L.sweep) drawSweep(node, out, view);
        else drawTrace(node, out, view);
        showEl(node.head, Boolean(out.head));
        if (out.head) {
          for (const k of CIRCLE_KEYS) setNum(node.head, k, out.head[k]);
          setAttr(node.head, "class", `head${out.cls ? ` ${out.cls}` : ""}`);
        }
        break;
    }
  }

  /**
   * The app's hold mark on every shown press area whose action the page holds, as on the built-in
   * confirm buttons: over everything the file draws, in widget coordinates (press areas sit in no
   * group). A key draws its own for the area it shows.
   */
  // The built-in ring: 14 px, 6 px in from the corner (dash.html .hold-ring).
  const RING = 14, RING_IN = 6;
  /**
   * Where a press area's ring sits: its top right corner, as on a built-in key, kept whole inside
   * the tile however far off it the area reaches, and moved below the REFUSED plate when it would
   * touch it (`plate`, in widget px, or null).
   */
  function ringAt(P, W, H, plate) {
    const clamp = (v, hi) => Math.min(Math.max(v, 2), Math.max(2, hi - 2 - RING));
    // Where the look places it (its centre), else in the area's top right corner.
    const placed = isNum(P.ringX) && isNum(P.ringY);
    const x = clamp(placed ? P.ringX - RING / 2 : P.x + P.w - RING_IN - RING, W);
    let y = clamp(placed ? P.ringY - RING / 2 : P.y + RING_IN, H);
    // The disc reaches 2 px past the ring: a gap of 3 keeps the two marks from touching.
    const gap = 3;
    if (plate && x < plate.x + plate.w + gap && plate.x < x + RING + gap && y < plate.y + plate.h + gap && plate.y < y + RING + gap) y = clamp(plate.y + plate.h + gap, H);
    return { x, y };
  }
  /** Whether a press holds now: a format 3 one as the state it enters, which the frame says; else as the page says. */
  function holdsNow(view, id) {
    if (view.inst.widget.f3) {
      const P = view.last && view.last.press ? view.last.press.find((p) => p.id === id) : null;
      return Boolean(P && P.hold);
    }
    return Boolean(view.host.holds && view.host.holds(id));
  }
  function holdRings(view, out, plate) {
    const want = new Set();
    if (out && (view.host.holds || view.inst.widget.f3) && !view.readOnly) {
      const keyed = new Set(shownKeys(out.layers).map((k) => k.press).filter((id) => id !== undefined));
      for (const P of out.press) {
        if (!P.on || keyed.has(P.id) || !holdsNow(view, P.id)) continue;
        want.add(P.id);
        let box = view.rings.get(P.id);
        if (!box) {
          box = document.createElement("div");
          box.className = "wff-hold";
          const ring = document.createElement("span");
          ring.className = "hold-ring";
          ring.title = "Hold to send";
          box.appendChild(ring);
          view.el.appendChild(box);
          view.rings.set(P.id, box);
        }
        setProp(box, "hidden", false);
        const at = ringAt(P, view.layout.W, view.layout.H, plate);
        setStyle(box, "left", `${r2(at.x)}px`);
        setStyle(box, "top", `${r2(at.y)}px`);
      }
    }
    for (const [id, box] of view.rings) if (!want.has(id)) setProp(box, "hidden", true);
  }

  /** The keys a frame shows: inside a hidden group, a hidden key or past a repeat's end, none. */
  function shownKeys(layers) {
    const keys = [];
    const walk = (o) => {
      if (!o || o.on === false || o.hidden) return;
      if (o.key) return void keys.push(o);
      (o.kids || []).forEach(walk);
      (o.items || []).forEach(walk);
    };
    layers.forEach(walk);
    return keys;
  }
  /** Whether the only shown key of a frame covers the whole widget. */
  function fillsWidget(layers, W, H) {
    const keys = shownKeys(layers);
    if (keys.length !== 1) return false;
    const [x, y, w, h] = keys[0].box;
    return x <= 0.5 && y <= 0.5 && w >= W - 0.5 && h >= H - 0.5;
  }
  /**
   * Whether a shown key says NO DATA on its own strip, so the widget's strip would only cover it.
   * A hidden key, or a key whose meaning has data, never takes the widget's strip away.
   */
  const keyCarriesStrip = (layers) => shownKeys(layers).some((k) => k.m === "nd");

  /**
   * A widget on the page, in its own persistent node, drawn by the engine's loop.
   * host: { icon(name) -> an SVG node or null, enabled() -> false while editing, holds(pressId) -> the page runs a hold,
   *         send({ widget, press, send, confirmed }, done(ok)), firstDraw(starting), stopped(msgNode, reason),
   *         describe(pressId) -> the app's words for what that area sends }.
   */
  function mount(widget, host) {
    const inst = instance(widget);
    const root = document.createElement("div");
    root.className = "w panel gauge lib wff";
    root.title = widget.tip;
    const svg = el("svg", { "aria-hidden": "true" });
    const nd = document.createElement("span");
    nd.className = "nd-strip lbl";
    nd.textContent = "NO DATA";
    nd.hidden = true;
    const msg = document.createElement("div");
    msg.className = "wff-msg";
    msg.hidden = true;
    // Key tiles are HTML over the drawing; NO DATA, REFUSED, the bind mark and the hold ring come later, so above them.
    const keys = document.createElement("div");
    // The page sizes the texts of a .same group as one: the size the longest needs, at least the floor.
    keys.className = inst.widget.keyWords === "same" ? "wff-keys same" : "wff-keys";
    root.append(svg, keys, nd, msg);
    const refused = document.createElement("span");
    refused.className = "wff-refused lbl";
    refused.textContent = "REFUSED";
    refused.hidden = true;
    root.append(refused);
    const view = { el: root, inst, host, keepColours: Boolean(host.options && host.options.iconColours === "file"), vals: null, layout: null, dirty: true, moving: false, visible: true, last: null, prefix: `wff${++mounts}`, clips: 0, hatches: new Set(), keys, hot: null, down: null, rings: new Map() };
    buildDefs(svg, view.prefix);
    view.defs = svg.firstChild;
    const slots = widget.layers.map((L) => buildSlot(L, svg, view));
    /** The tile as stopped: its reason in place of the drawing, and none of the drawing's marks. */
    const showFailed = (reason) => {
      root.dataset.m = "bad";
      root.dataset.failed = "";
      delete root.dataset.part;
      if (!msg.textContent) {
        msg.textContent = reason === "too slow" ? "TOO SLOW" : `STOPPED: ${reason.toUpperCase()}`;
        if (host.stopped) host.stopped(msg, reason);
      }
      if (view.failWhy) setProp(root, "title", `Stopped: ${view.failWhy}`);
      msg.hidden = false;
      svg.style.display = "none";
      nd.hidden = true;
      refused.hidden = true;
      holdRings(view, null);
    };
    const paint = (t, reduced) => {
      const { W, H } = view.layout;
      setAttr(svg, "viewBox", `0 0 ${W} ${H}`);
      setAttr(svg, "width", String(W));
      setAttr(svg, "height", String(H));
      const out = frame(inst, { vals: view.vals, layout: view.layout, t, reduced, measureTitle: view.measureTitle, titleBase: view.titleBase, titleRoom: view.titleRoom });
      view.last = out;
      view.moving = Boolean(out.moving);
      view.dirty = false;
      // A key the size of the widget is the widget, as the built-in tiles: no panel around it.
      const tile = !out.failed && fillsWidget(out.layers, W, H);
      const cls = tile ? "w key-tile gauge lib wff" : "w panel gauge lib wff";
      if (root.className !== cls) root.className = cls;
      if (out.failed) return showFailed(out.failed);
      if (root.dataset.m !== out.state) root.dataset.m = out.state;
      setProp(nd, "hidden", out.state !== "nd" || keyCarriesStrip(out.layers));
      const part = out.missing.join(", ");
      if (part !== view.part) {
        view.part = part;
        if (part) root.dataset.part = "";
        else delete root.dataset.part;
      }
      // The app's marks sit over whatever the file draws.
      setProp(refused, "hidden", !(inst.step && inst.step.refused));
      for (let i = 0; i < slots.length; i++) applySlot(slots[i], out.layers[i], view);
      holdRings(view, out, refused.hidden ? null : plateBox());
      if (!view.bindTitle && !view.pointing) setProp(root, "title", part ? `${widget.tip} Some data is missing: ${part}.` : widget.tip);
    };
    /** The REFUSED plate's box in widget px, as laid out (the tile may be scaled, as in the editor). */
    const plateBox = () => {
      if (typeof refused.getBoundingClientRect !== "function" || typeof root.getBoundingClientRect !== "function") return null;
      const r = refused.getBoundingClientRect(), b = root.getBoundingClientRect();
      if (!(r.width > 0) || !(b.width > 0)) return null;
      const k = view.layout.W / b.width;
      return { x: (r.left - b.left) * k, y: (r.top - b.top) * k, w: r.width * k, h: r.height * k };
    };
    view.draw = (t, reduced) => {
      if (!view.layout) return;
      // The page notes a widget before its first frame, so after a freeze it can leave that one off.
      const first = !view.drawn;
      if (first && host.firstDraw) host.firstDraw(true);
      try {
        paint(t, reduced);
      } catch (e) {
        // Whatever throws while this widget draws stops this widget alone, on its own tile, until
        // the file changes; the loop goes on to every other widget.
        if (!inst.failed) {
          inst.failed = "draw error";
          view.failWhy = String((e && e.message) || e).slice(0, 200);
        }
        view.last = { failed: inst.failed, state: "", layers: [], press: [] };
        view.moving = false;
        view.dirty = false;
        showFailed(inst.failed);
      }
      view.drawn = true;
      if (first && host.firstDraw) host.firstDraw(false);
    };
    /** The press area under a point on screen, or null; changes nothing. */
    view.hit = (clientX, clientY) => {
      const box = svg.getBoundingClientRect();
      if (!view.layout || !box.width || view.readOnly) return null;
      return hitTest(view.last, ((clientX - box.left) * view.layout.W) / box.width, ((clientY - box.top) * view.layout.H) / box.height);
    };
    /** Sends one press area; `confirmed` after the page's hold ring has run. */
    view.fire = (id, confirmed) => {
      if (host.readOnly && host.readOnly(id)) return;
      const intent = pressArea(inst, id, performance.now() / 1000);
      if (!intent) return;
      host.send({ widget: widget.id, press: intent.id, send: intent.send, resolved: intent.resolved, confirmed: Boolean(confirmed) }, (ok) => { answered(inst, intent.id, ok); view.dirty = true; loop.wake(); });
      view.dirty = true;
      loop.wake();
    };
    // One press, one action: the area is fixed at pointer down, and the release must land on it.
    let downId = null;
    root.addEventListener("pointerdown", (e) => {
      downId = host.enabled && !host.enabled() ? null : view.hit(e.clientX, e.clientY);
      pressing(downId);
    });
    for (const ev of ["pointerup", "pointercancel", "pointerleave"]) root.addEventListener(ev, () => pressing(null));
    root.addEventListener("click", (e) => {
      const id = downId;
      downId = null;
      if (id === null || (host.enabled && !host.enabled())) return;
      // A press the service holds is the page's: it runs the hold ring and fires when it fills.
      if (holdsNow(view, id)) return;
      if (view.hit(e.clientX, e.clientY) === id) view.fire(id, false);
    });
    // The app, not the file, says what a press sends: over an area, the tooltip is its action.
    // The area under a finger that is still down, for a key's pressed look.
    const pressing = (id) => {
      if (id === view.down) return;
      view.down = id;
      if (!widget.keys.length) return;
      view.dirty = true;
      loop.wake();
    };
    const hover = (id) => {
      if (id === view.hot) return;
      view.hot = id;
      if (!widget.keys.length) return;
      view.dirty = true;
      loop.wake();
    };
    root.addEventListener("pointermove", (e) => {
      const id = view.hit(e.clientX, e.clientY);
      hover(id);
      // A position the game cannot be set to reads as read only, never as a press that does nothing.
      setProp(root.style, "cursor", id !== null && host.readOnly && host.readOnly(id) ? "not-allowed" : "");
      if (!host.describe) return;
      view.pointing = id !== null;
      setProp(root, "title", id !== null ? host.describe(id) : widget.tip);
    });
    root.addEventListener("pointerleave", () => { view.pointing = false; hover(null); });
    const bindMark = document.createElement("span");
    bindMark.className = "wff-bind lbl";
    bindMark.hidden = true;
    root.append(bindMark);
    /**
     * The service's word on each bind: ok, no_such_field, not_in_game or no_set_action. The worst
     * shows: an unknown field as an error, not in the game greyed, no way to set it as read only.
     */
    view.binds = (statuses) => {
      const names = (st) => Object.keys(statuses || {}).filter((n) => statuses[n] === st);
      const worst = BIND_MARKS.find(([st]) => names(st).length);
      view.readOnly = Boolean(worst && worst[0] === "no_set_action");
      view.bindTitle = Boolean(worst);
      if (!worst) {
        if (root.dataset.bind !== undefined) delete root.dataset.bind;
        setProp(bindMark, "hidden", true);
        return;
      }
      if (root.dataset.bind !== worst[0]) root.dataset.bind = worst[0];
      setProp(bindMark, "hidden", false);
      setProp(bindMark, "textContent", worst[1]);
      setProp(root, "title", BIND_MARKS.filter(([st]) => names(st).length).map(([st, , why]) => `${why}: ${names(st).join(", ")}`).join("; "));
    };
    // A frame reads only its binds and the layout, and a widget that is not moving does not change
    // with time: when neither changed, a resting widget is not drawn again.
    // A title measured as the page draws it (font, tracking, case), kept until the layout changes,
    // so a frame costs no layout work; 0 while the widget is not laid out, and the estimate is used.
    const sizer = el("text", { class: "r-title", visibility: "hidden", x: "0", y: "-100" });
    svg.appendChild(sizer);
    const widths = new Map();
    // Least recently used out past the cap, so no file can grow the cache frame after frame.
    const recall = (key) => {
      const v = widths.get(key);
      if (v !== undefined) { widths.delete(key); widths.set(key, v); }
      return v;
    };
    const remember = (key, v) => {
      widths.delete(key);
      widths.set(key, v);
      if (widths.size > MEASURES_KEPT) widths.delete(widths.keys().next().value);
    };
    // A font that arrives after the first frame changes every measure: measure again.
    const fonts = typeof document !== "undefined" && document.fonts && document.fonts.addEventListener ? document.fonts : null;
    const refont = () => { widths.clear(); view.dirty = true; loop.wake(); };
    if (fonts) fonts.addEventListener("loadingdone", refont);
    view.measureTitle = (text, size, role = "r-title", font = "") => {
      const key = `${role}|${font}|${size}|${text}`;
      const known = recall(key);
      if (known !== undefined) return known;
      if (typeof sizer.getComputedTextLength !== "function") return 0;
      sizer.setAttribute("class", role);
      sizer.style.setProperty("font-size", `${size}px`);
      sizer.style.fontFamily = font ? `var(--font-${font}, var(--font))` : "";
      sizer.textContent = text;
      const w = sizer.getComputedTextLength();
      if (w > 0) remember(key, w);
      return w;
    };
    // Where the page puts the baseline in a line `line` sizes tall (CSS line-height), measured on
    // a hidden line of HTML text in the role's font, so it rounds exactly as the page's text does.
    const liner = document.createElement("div");
    liner.className = "wff-liner";
    liner.setAttribute("aria-hidden", "true");
    const linerMark = document.createElement("span");
    liner.textContent = "Hg";
    liner.appendChild(linerMark);
    root.appendChild(liner);
    view.titleBase = (size, line = 1, role = "r-title") => {
      const key = `base|${role}|${line}|${size}`;
      const known = recall(key);
      if (known !== undefined) return known;
      if (typeof liner.getBoundingClientRect !== "function" || typeof getComputedStyle !== "function") return 0;
      sizer.setAttribute("class", role);
      const font = getComputedStyle(sizer);
      Object.assign(liner.style, { fontFamily: font.fontFamily, fontWeight: font.fontWeight, fontSize: `${size}px`, lineHeight: String(line) });
      const box = liner.getBoundingClientRect();
      if (!(box.height > 0)) return 0;
      const base = linerMark.getBoundingClientRect().bottom - box.top;
      remember(key, base);
      return base;
    };
    view.titleRoom = () => {
      const known = recall("room");
      if (known !== undefined) return known;
      const lay = view.layout || {};
      const room = root.clientWidth - 2 * (lay.pad || 0) - (isNum(lay.markRoom) ? lay.markRoom : 0);
      if (room > 0) remember("room", room);
      return room;
    };
    view.update = (vals, layout) => {
      const w = inst.widget;
      const reads = JSON.stringify([readBinds(w, vals), w.f3 ? Object.keys(w.f3.controls).map((c) => f3Sent(w, vals, c)) : null]);
      const layoutKey = layout ? JSON.stringify(layout) : view.layoutKey;
      if (layoutKey !== view.layoutKey) widths.clear();
      const same = view.drawn && reads === view.reads && layoutKey === view.layoutKey;
      view.vals = vals;
      if (layout) view.layout = layout;
      view.reads = reads;
      view.layoutKey = layoutKey;
      if (same) return;
      view.dirty = true;
      loop.wake();
    };
    view.destroy = () => {
      if (fonts) fonts.removeEventListener("loadingdone", refont);
      loop.remove(view);
      onBoard.delete(inst);
    };
    onBoard.add(inst);
    loop.add(view);
    return view;
  }

  /** The engine's own loop: at most 30 frames a second, only for widgets that are shown and changing. */
  const loop = (() => {
    const views = new Set();
    let raf = 0, last = 0;
    const stats = { frames: 0, ms: 0, worst: 0, samples: [] };
    // drawHidden is for the timing page only: it measures every widget, on screen or not.
    const options = { drawHidden: false };
    const io = typeof IntersectionObserver === "function"
      ? new IntersectionObserver((list) => {
        for (const e of list) if (e.target._view) { e.target._view.visible = e.isIntersecting; if (e.isIntersecting) wake(); }
      })
      : null;
    const reducedQ = typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;
    function tick(now) {
      raf = 0;
      if (document.hidden) return;
      if (now - last < 1000 / 30 - 2) { raf = requestAnimationFrame(tick); return; }
      last = now;
      const t0 = performance.now();
      let more = false;
      const reduced = Boolean(reducedQ && reducedQ.matches);
      for (const v of views) {
        if ((!v.visible && !options.drawHidden) || !v.el.isConnected) continue;
        // A widget catches its own errors; this guard keeps the loop going should that ever fail.
        if (v.dirty || v.moving) {
          try { v.draw(now / 1000, reduced); } catch (e) { v.dirty = false; v.moving = false; }
        }
        if (v.moving) more = true;
      }
      const ms = performance.now() - t0;
      stats.frames++;
      stats.ms += ms;
      stats.worst = Math.max(stats.worst, ms);
      if (stats.samples.length < 5000) stats.samples.push(ms);
      if (more) raf = requestAnimationFrame(tick);
    }
    function wake() { if (!raf && typeof requestAnimationFrame === "function") raf = requestAnimationFrame(tick); }
    if (typeof document !== "undefined") document.addEventListener("visibilitychange", wake);
    return {
      stats, options, wake,
      add(v) { views.add(v); v.el._view = v; if (io) io.observe(v.el); wake(); },
      remove(v) { views.delete(v); if (io) io.unobserve(v.el); },
    };
  })();

  /** The engine's own styles, every colour a theme token. */
  const CSS = `
    .wff { overflow: hidden; --wff-low: var(--warn); --wff-ends: butt; --wff-rule: none; }
    [data-base="rsi"] .wff { --wff-ends: round; }
    [data-base="drake"] .wff { --wff-rule: 6 4; }
    [data-base="drake"] .wff { --wff-low: color-mix(in srgb, var(--warn) 55%, var(--bad)); }
    .wff > svg { position: absolute; left: 0; top: 0; }
    .wff .wff-msg { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; text-align: center; padding: var(--pad); font-size: var(--fs-label); color: var(--m-bad-fg); }
    .wff .wff-msg { flex-direction: column; gap: 6px; }
    .wff .wff-msg[hidden] { display: none; }
    .w.wff[data-m="nd"] .wff-msg { color: var(--dim); }
    .wff[data-failed] > .wff-keys, .wff[data-failed] > .wff-title-rule, .wff[data-failed] > .wff-refused { display: none; }
    .wff .wff-way { color: var(--accent); }
    .w.wff[data-m="arm"]::after { opacity: 1; border-style: dashed; border-color: var(--accent); }
    /* On a dark disc of the panel's own colour, so it reads as on a built-in key over any drawing, a frame corner included. */
    .wff > .wff-hold { position: absolute; width: 14px; height: 14px; pointer-events: none; z-index: 1; border-radius: 50%; background: var(--panel); box-shadow: 0 0 0 2px var(--panel); }
    .wff > .wff-hold > .hold-ring { left: 0; top: 0; right: auto; }
    .wff > .wff-liner { position: absolute; left: 0; top: 0; visibility: hidden; white-space: nowrap; pointer-events: none; }
    .wff > .wff-liner > span { display: inline-block; width: 0; height: 0; }
    .wff > .wff-hold[hidden] { display: none; }
    .wff > .wff-title-rule { position: absolute; right: var(--pad); height: 0; border-top: 1px solid color-mix(in srgb, var(--fr-accent) 22%, transparent); pointer-events: none; }
    [data-base="drake"][data-cell="48"] .wff text.r-title { letter-spacing: .06em; }
    .wff > .wff-title-rule[hidden], .wff.key-tile > .wff-title-rule { display: none; }
    .wff text.r-title { fill: color-mix(in srgb, var(--fg) 78%, var(--dim)); font-weight: var(--weight-label); letter-spacing: var(--tracking); text-transform: uppercase; }
    .wff text.r-label { fill: var(--dim); font-weight: var(--weight-label); letter-spacing: var(--tracking); text-transform: uppercase; }
    .wff text.r-value { fill: var(--value); font-weight: var(--weight-value); }
    .wff text.r-value.in-line { letter-spacing: normal; }
    .wff text.tb-tight { letter-spacing: 0 !important; }
    .wff text.r-mark { fill: var(--dim); }
    .wff text.t-warn { fill: var(--warn); } .wff text.t-bad { fill: var(--bad); } .wff text.t-unknown, .wff text.t-off { fill: var(--faint); }
    .wff .r-tick { stroke: var(--dim); stroke-width: 1.25; }
    .wff .trace { fill: none; stroke-width: 2.5; stroke-linejoin: round; stroke: var(--bar); }
    .wff .trace.t-warn { stroke: var(--warn); } .wff .trace.t-bad { stroke: var(--bad); } .wff .trace.t-unknown { stroke: var(--faint); } .wff .trace.old { opacity: .45; }
    .wff .head { fill: var(--bar); } .wff .head.t-warn { fill: var(--warn); } .wff .head.t-bad { fill: var(--bad); } .wff .head.t-unknown { fill: var(--faint); }
    .wff .r-rule { stroke: var(--line); stroke-width: 1; stroke-dasharray: 4 6; }
    .wff .r-track { fill: none; stroke: var(--lamp-off-bg); stroke-width: 10; }
    .wff .r-track.t-unknown { stroke: var(--faint); stroke-width: 2; stroke-dasharray: 5 4; }
    .wff :not(text).r-value { fill: none; stroke: var(--bar); stroke-width: 10; }
    .wff :not(text).r-value.t-warn { stroke: var(--warn); } .wff :not(text).r-value.t-bad { stroke: var(--bad); } .wff :not(text).r-value.t-unknown { stroke: var(--faint); }
    .wff g > svg { color: var(--fg); }
    .wff .t-ok > svg, .wff .t-info > svg { color: var(--lamp-on-fg); } .wff .t-bg > svg { color: var(--bg); } .wff .t-warn > svg { color: var(--warn); } .wff .t-bad > svg { color: var(--bad); } .wff .t-unknown > svg { color: var(--faint); }
    .w.wff[data-part]::before { content: ""; position: absolute; left: -1px; top: -1px; width: 9px; height: 9px; border-left: 2px dashed var(--m-nd-fg); border-top: 2px dashed var(--m-nd-fg); pointer-events: none; }
    .wff .wff-bind { position: absolute; right: 3px; top: 3px; z-index: 2; padding: 1px 5px; font-size: var(--fs-label); pointer-events: none; }
    .wff .wff-bind[hidden] { display: none; }
    .w.wff[data-bind="no_such_field"] { border: 1px dashed var(--m-bad-fg); }
    .w.wff[data-bind="no_such_field"] .wff-bind { color: var(--m-bad-fg); border: 1px solid var(--m-bad-fg); background: var(--bg); }
    .w.wff[data-bind="not_in_game"] > svg { opacity: .38; filter: grayscale(1); }
    .w.wff[data-bind="not_in_game"]::before { content: ""; position: absolute; inset: 0; pointer-events: none; background: repeating-linear-gradient(135deg, transparent 0 7px, color-mix(in srgb, var(--faint) 35%, transparent) 7px 9px); }
    .w.wff[data-bind="not_in_game"] .wff-bind { color: var(--dim); background: var(--bg); border: 1px solid var(--line); }
    .w.wff[data-bind="no_set_action"] { cursor: not-allowed; }
    .w.wff[data-bind="no_set_action"] .wff-bind { color: var(--dim); border: 1px dotted var(--dim); }
    /* Fixed height, so a file can keep its legend readable above it (format doc, NO DATA). */
    .wff .nd-strip { box-sizing: border-box; height: calc(var(--fs-label) * 1.1 + 5px); padding: 3px 0 2px; }
    /* Centred in a band that leaves the top right corner to the hold ring; the page may add the reason. */
    .wff .wff-refused { position: absolute; left: 4px; right: 22px; width: fit-content; max-width: calc(100% - 26px); box-sizing: border-box; margin: 0 auto; overflow: hidden; top: 5px; font-size: 10px; letter-spacing: .06em; line-height: 1.3; color: var(--bad); background: var(--bg); border: 1px solid var(--bad); border-radius: 2px; padding: 0 5px; white-space: nowrap; }
  `;
  if (typeof document !== "undefined") {
    const style = document.createElement("style");
    style.textContent = CSS;
    document.head.appendChild(style);
  }

  // ------------------------------------------------------------ format 3 (docs/widget-format-v3.md)

  const FORMAT3 = 3;
  const DATA_KINDS = ["number", "flag", "text", "state", "switch", "mode", "action", "list", "sequence", "panel"];
  const TYPE_KEYS = ["kind", "name", "tip", "fits", "size", "min", "drawing", "states", "controls", "slots", "textBoxes", "latch", "needs", "options"];
  // A drawing is format 2's look keys, moved unchanged, and the options it offers.
  const DRAWING_KEYS = ["let", "layers", "icons", "tables", "images", "masks", "image", "pressedMs", "pressEach", "options", "needs", "state", "press", "keyWords", "optionsOffered"];
  const STATE_KEYS = ["action", "is", "image", "drawing", "pressedMs", "steps"];
  const CONTROL_KEYS = ["slot", "latch", "states"];
  const BOX3_KEYS = ["id", "role", "font", "placement_center", "placed", "align", "size", "fit", "default_text", "show", "tone", "colour", "editable", "name", "hint"];
  const STATE_NAME = /^[A-Za-z0-9_]{1,32}$/;
  // Each assignment form a widget may give a state (spec 3).
  const SHOWN_FIELDS = { value: "slot.text", unit: "slot.unit", count: "slot.count", short: "slot.short" };
  const F3_PRESS_CAP = 24;
  const MAX_SEQUENCE_STEPS = 20;
  const quote = (x) => `'${String(x).replace(/'/g, "")}'`;
  const asList = (x) => (Array.isArray(x) ? x : []);

  /**
   * The shipped layers with a player's own merged in by id (decision B and E): a new id adds; a
   * shipped type, widget or theme id is refused; an action or data entry's settings override,
   * and an entry so mended is marked repaired. The report names each refusal and repair.
   */
  function mergeLayers(shipped, player) {
    const report = [];
    const out = {
      themes: { fonts: { ...((shipped.themes || {}).fonts || {}) }, themes: { ...((shipped.themes || {}).themes || {}) } },
      actions: { actions: { ...((shipped.actions || {}).actions || {}) }, data: { ...((shipped.actions || {}).data || {}) } },
      types: { drawings: { ...((shipped.types || {}).drawings || {}) }, types: { ...((shipped.types || {}).types || {}) } },
      widgets: { ...(shipped.widgets || {}) },
    };
    const add = (into, from, what) => {
      for (const [id, v] of Object.entries(from || {})) {
        if (own(into, id)) report.push({ id, what, refused: true, reason: `a shipped ${what} id; a player file adds, never replaces` });
        else into[id] = v;
      }
    };
    if (player) {
      add(out.themes.fonts, (player.themes || {}).fonts, "font");
      add(out.themes.themes, (player.themes || {}).themes, "theme");
      add(out.types.drawings, (player.types || {}).drawings, "drawing");
      add(out.types.types, (player.types || {}).types, "type");
      add(out.widgets, player.widgets, "widget");
      for (const part of ["actions", "data"]) {
        for (const [id, v] of Object.entries((player.actions || {})[part] || {})) {
          const was = out.actions[part][id];
          out.actions[part][id] = was ? { ...was, ...v, repaired: true } : { ...v };
          if (was) report.push({ id, what: part === "actions" ? "action" : "data", repaired: Object.keys(v) });
        }
      }
    }
    return { layers: out, report };
  }

  /** The data kind of a data or action id: the entry's own, an action's, or none. */
  function kindOf(layers, id) {
    const d = layers.actions.data[id];
    if (isObj(d)) return typeof d.dataKind === "string" ? d.dataKind : Array.isArray(d.positions) ? "mode" : d.on || d.toggle ? "switch" : Array.isArray(d.fields) || isObj(d.fields) ? "list" : "number";
    return own(layers.actions.actions, id) ? "action" : "";
  }
  /** A widget's data kind: a panel when its data names slots, a sequence with no data. */
  function widgetKind(layers, w) {
    if (isObj(w.data)) return "panel";
    if (typeof w.data === "string") return kindOf(layers, w.data) || "action";
    return "sequence";
  }

  /** A type's controls: its own, or the one `main` its top-level states make. */
  function controlsOf(t) {
    if (isObj(t.controls)) return t.controls;
    return isObj(t.states) ? { main: { states: t.states, latch: t.latch === true } } : {};
  }

  /** Whether a type fits a widget's data and passes its needs; a reason when it does not. */
  function typeFits(layers, t, w) {
    const kind = widgetKind(layers, w);
    const fits = asList(t.fits);
    if (!fits.includes(kind)) return `fits ${fits.join(", ") || "nothing"}, not ${kind}`;
    if ((t.kind === "sequence") !== (kind === "sequence")) return "a sequence type fits a sequence only";
    if (kind === "panel") {
      const slots = isObj(t.slots) ? t.slots : {};
      const missing = Object.keys(slots).filter((n) => !String(slots[n]).endsWith("?") && !own(w.data, n));
      if (missing.length) return `needs the slots ${missing.join(", ")}`;
      const extra = Object.keys(w.data).filter((n) => !own(slots, n));
      if (extra.length) return `has no slot ${extra.join(", ")}`;
    }
    if (kind === "switch") {
      for (const c of Object.values(controlsOf(t))) {
        const acts = Object.entries(c.states || {}).filter(([, s]) => isObj(s) && s.action === true);
        const marked = acts.filter(([n, s]) => n === "on" || n === "off" || s.is === "on" || s.is === "off");
        if (acts.length > 1 && marked.length < acts.length) return "its states do not say which is on and which is off";
      }
    }
    const d = typeof w.data === "string" ? layers.actions.data[w.data] : null;
    const needs = isObj(t.needs) ? t.needs : isObj(t.drawing) && t.drawing.use && isObj((layers.types.drawings[t.drawing.use] || {}).needs) ? layers.types.drawings[t.drawing.use].needs : null;
    if (needs && d) {
      const settable = Array.isArray(d.positions) ? d.positions.filter((p) => p.set).length : (d.on ? 1 : 0) + (d.off ? 1 : 0);
      if (isNum(needs.settable) && settable < needs.settable) return `needs ${needs.settable} settable positions`;
      if (needs.reported === true && typeof d.path !== "string") return "needs a reported state";
      if (needs.unit === true && typeof d.unit !== "string") return "needs a unit";
    }
    return "";
  }

  /** Whether every action state of a type gets a default on this widget, so `*` offers only what works unassigned. */
  function defaultsResolve(layers, t, w) {
    if (t.kind === "sequence") return true;
    const panel = isObj(w.data);
    for (const ctl of Object.values(controlsOf(t))) {
      const data = ctl.slot ? (panel ? w.data[ctl.slot] : undefined) : panel ? undefined : w.data;
      const kind = typeof data === "string" ? kindOf(layers, data) : "";
      const names = Object.keys(ctl.states || {});
      const acts = names.filter((n) => isObj(ctl.states[n]) && ctl.states[n].action === true);
      for (const n of acts) if (!defaultOf(layers, data, kind, n, ctl.states[n], acts)) return false;
    }
    return true;
  }

  /** A widget's choice: its id under `types`, and the type it names (`type`, else the id itself). */
  const typeOfChoice = (w, id) => (isObj(w.types[id]) && typeof w.types[id].type === "string" ? w.types[id].type : id);
  /**
   * The choices a widget offers, in its order, with `*` taking every other type that fits:
   * [{ id (the choice), type, name, default }].
   */
  function offeredTypes(layers, widgetId) {
    const w = layers.widgets[widgetId];
    if (!isObj(w) || !isObj(w.types)) return [];
    const inline = (id) => isObj(w.types[id]) && own(w.types[id], "drawing");
    const out = [];
    const named = new Set(Object.keys(w.types).filter((id) => id !== "*").map((id) => typeOfChoice(w, id)));
    for (const id of Object.keys(w.types)) {
      if (id === "*") {
        for (const [tid, t] of Object.entries(layers.types.types)) if (!named.has(tid) && !own(w.types, tid) && !typeFits(layers, t, w) && defaultsResolve(layers, t, w)) out.push([tid, tid]);
      } else if (inline(id) || own(layers.types.types, typeOfChoice(w, id))) out.push([id, typeOfChoice(w, id)]);
    }
    const first = out.length ? out[0][0] : "";
    return out.map(([id, type]) => ({ id, type, name: String((inline(id) ? w.types[id] : layers.types.types[type]).name || id), default: id === (w.default || first) }));
  }

  /** A catalog entry as the slot the engine draws over. */
  function slotOf(layers, id, kind) {
    const d = layers.actions.data[id] || layers.actions.actions[id] || {};
    const scale = isObj(d.scale) && isNum(d.scale.min) && isNum(d.scale.max) ? [d.scale.min, d.scale.max] : undefined;
    let positions;
    if (kind === "mode") positions = asList(d.positions).map((p) => ({ name: String(p.name), label: String(p.label || String(p.name).toUpperCase()), settable: typeof p.set === "string", reported: true }));
    if (kind === "switch") positions = [{ name: "on", label: "ON", settable: Boolean(d.on || d.toggle), reported: true }, { name: "off", label: "OFF", settable: Boolean(d.off || d.toggle), reported: true }];
    const fields = Array.isArray(d.fields) ? d.fields : isObj(d.fields) ? Object.keys(d.fields) : undefined;
    return {
      of: id, type: kind, label: d.label || id, short: d.short || d.label || id, unit: d.unit,
      decimals: isObj(d.scale) && isNum(d.scale.decimals) ? d.scale.decimals : undefined, scale, positions, fields,
      shareable: d.shareable === true, reported: typeof d.path === "string", inSeat: d.inSeat === true,
    };
  }

  /** The action an assignment sends, the position it sets, and its words, read from the catalog. */
  function sendOf3(layers, a, data, kind) {
    const acts = layers.actions.actions;
    const d = data ? layers.actions.data[data] || {} : {};
    const entry = (id) => (own(acts, id) ? acts[id] : null);
    const position = (name) => asList(d.positions).find((p) => p.name === name);
    const setsOf = (id) => (kind === "switch" ? (id === d.on ? "on" : id === d.off ? "off" : "") : kind === "mode" ? (asList(d.positions).find((p) => p.set === id) || {}).name || "" : "");
    const words = (id, sets) => {
      if (sets && kind === "mode" && position(sets)) return String(position(sets).label || sets.toUpperCase());
      if (sets && kind === "switch") return sets.toUpperCase();
      const e = entry(id);
      return e ? String(e.short || e.label || id) : String(id);
    };
    if (a === null) return { send: null, sets: "", label: "", action: "" };
    if (typeof a === "string") {
      const sets = setsOf(a);
      return { send: { action: a }, action: a, sets, label: words(a, sets), unknown: !entry(a) };
    }
    if (isObj(a) && typeof a.set === "string") {
      const id = kind === "switch" ? d[a.set] : (position(a.set) || {}).set;
      if (typeof id !== "string") return { error: `sets '${a.set.slice(0, 40)}', which is not a position of ${data || "its data"}` };
      return { send: { set: a.set }, action: id, sets: a.set, label: words(id, a.set), flipGuard: true };
    }
    if (isObj(a) && a.next === true) {
      if (kind !== "mode") return { error: "{ next: true } is for a mode" };
      return { send: { next: true }, action: "", sets: "", label: String(d.short || d.label || "NEXT"), next: true };
    }
    if (isObj(a) && typeof a.sequence === "string") return { send: { sequence: a.sequence }, action: "", sets: "", label: a.sequence };
    return { error: "must be an action id, { set }, { next: true }, { sequence } or null" };
  }

  /**
   * A state's default when its widget gives none (spec 2, in this order): a state named as one of
   * the data's positions takes the action that sets it; a single action state takes the toggle,
   * the next position or the action itself; else, for a mode only, the action states take the
   * positions in order.
   */
  function defaultOf(layers, data, kind, name, s, actionStates) {
    const d = data ? layers.actions.data[data] || {} : {};
    // "is": "next", a look's own press: the action itself, a switch's other side or a mode's next.
    // The service flips a switch from its reading; offline the switch's toggle stands in.
    if (s.is === "next") {
      if (kind === "action") return { a: data, why: "the action itself" };
      if (kind === "switch" && typeof d.toggle === "string") return { a: d.toggle, why: "the other side (the toggle)" };
      if (kind === "mode") return { a: { next: true }, why: "the next position" };
      return null;
    }
    const pos = s.is === "on" || s.is === "off" ? s.is : name;
    if (kind === "switch" && (pos === "on" || pos === "off")) {
      if (typeof d[pos] === "string") return { a: d[pos], why: `the ${pos} action` };
      if (typeof d.toggle === "string") return { a: d.toggle, why: "the toggle (no own action for this position)" };
    }
    if (kind === "mode" && asList(d.positions).some((p) => p.name === pos && p.set)) return { a: { set: pos }, why: `sets ${pos}` };
    if (actionStates.length === 1) {
      if (kind === "switch" && typeof d.toggle === "string") return { a: d.toggle, why: "the toggle" };
      if (kind === "mode") return { a: { next: true }, why: "the next position" };
      if (kind === "action") return { a: data, why: "the action itself" };
    }
    if (kind === "mode") {
      const settable = asList(d.positions).filter((p) => p.set);
      const i = actionStates.indexOf(name);
      if (i >= 0 && i < settable.length) return { a: { set: settable[i].name }, why: `position ${i + 1}, ${settable[i].name}` };
    }
    return null;
  }

  /** An action's hold, after the player's file: the action really sent, for set and next too. */
  const holdOf = (layers, id) => Boolean(id && isObj(layers.actions.actions[id]) && layers.actions.actions[id].hold === true);
  const inSeatOf = (layers, id, data) => {
    const a = id && layers.actions.actions[id];
    if (isObj(a) && typeof a.inSeat === "boolean") return a.inSeat;
    const d = data && layers.actions.data[data];
    return Boolean(isObj(d) && d.inSeat === true);
  };

  /**
   * One widget drawn as one of its types: the type with its drawing, the slot, each control's
   * states as assigned (widget, else default), and the load report's lines for it.
   * Returns { model, report } or { errors: [{ key, reason }], report }.
   */
  function resolveWidget(layers, widgetId, typeId) {
    const report = [];
    const fail = (key, reason) => ({ errors: [{ key, reason }], report });
    const w = layers.widgets[widgetId];
    if (!isObj(w)) return fail("widget", `no widget '${String(widgetId).slice(0, 60)}'`);
    if (!isObj(w.types)) return fail(`${widgetId}.types`, "must list the types it offers");
    const offered = offeredTypes(layers, widgetId);
    let tid = typeId || (offered.find((o) => o.default) || offered[0] || {}).id;
    if (!tid || !offered.some((o) => o.id === tid)) return fail(`${widgetId}.types`, `does not offer '${String(tid).slice(0, 40)}'`);
    const choiceId = tid;
    const choice = isObj(w.types[choiceId]) ? w.types[choiceId] : {};
    tid = (offered.find((o) => o.id === choiceId) || {}).type || choiceId;
    const t = own(choice, "drawing") ? choice : layers.types.types[tid];
    const at = `${widgetId}: ${tid}`;
    if (!isObj(t)) return fail(at, "no such type");
    try {
      keysOf(t, TYPE_KEYS, tid);
      if (own(choice, "hold") || Object.values(choice.states || {}).some((s) => isObj(s) && own(s, "hold"))) report.push({ widget: widgetId, type: tid, note: "a hold key on a widget has no effect; hold is set on the action" });
      const kind = widgetKind(layers, w);
      const panel = kind === "panel";
      const slot = panel
        ? { of: widgetId, type: `panel:${tid}`, label: w.name || widgetId, short: w.name || widgetId, slots: Object.fromEntries(Object.entries(isObj(t.slots) ? t.slots : {}).map(([n, k]) => {
          const id = w.data[n];
          const k0 = String(k).replace("?", "");
          return [n, typeof id === "string" ? { ...slotOf(layers, id, kindOf(layers, id) || k0), optional: String(k).endsWith("?") } : { of: "", type: k0, optional: true }];
        })) }
        : kind === "sequence" ? { of: widgetId, type: "sequence", label: w.name || widgetId, short: w.name || widgetId, word: w.name || widgetId }
          : { ...slotOf(layers, w.data, kind), word: (layers.actions.actions[w.data] || layers.actions.data[w.data] || {}).short };
      if (kind === "sequence") slot.steps = 0;
      const controls = {};
      const given = (c) => (c === "main" && !isObj(t.controls) ? choice : ((choice.controls || {})[c] || {}));
      for (const [c, ctl] of Object.entries(controlsOf(t))) {
        if (!STATE_NAME.test(c)) throw new FileError(`${tid}.controls.${c.slice(0, 32)}`, "a control's name is letters, digits or _");
        keysOf(ctl, CONTROL_KEYS, `${tid}.controls.${c}`);
        const data = ctl.slot ? (panel ? w.data[ctl.slot] : undefined) : panel ? undefined : w.data;
        const dkind = typeof data === "string" ? kindOf(layers, data) : kind === "sequence" ? "sequence" : "";
        const states = {};
        const names = Object.keys(ctl.states || {});
        const actionStates = names.filter((n) => isObj(ctl.states[n]) && ctl.states[n].action === true);
        for (const n of names) {
          const s = ctl.states[n];
          const sat = `${tid}.controls.${c}.states.${n}`;
          if (n === "next") throw new FileError(sat, "'next' is kept as a press target; a state may not be named next");
          if (!STATE_NAME.test(n)) throw new FileError(sat, "a state's name is letters, digits or _");
          keysOf(s, STATE_KEYS, sat);
          if (s.action !== true && s.action !== null) throw new FileError(`${sat}.action`, "a type's state says true (takes an action) or null (does nothing)");
          if (own(s, "is") && s.is !== "on" && s.is !== "off" && s.is !== "next") throw new FileError(`${sat}.is`, "must be on, off or next");
          const mine = isObj(given(c).states) && isObj(given(c).states[n]) ? given(c).states[n] : {};
          const where = `${widgetId}: ${tid}, control ${c}, state ${n}`;
          const st = { action: s.action, is: s.is || "", image: typeof s.image === "string" ? s.image : "", drawing: s.drawing, send: null, sets: "", label: "", hold: false, inSeat: false, can: false };
          if (s.action === null) {
            if (own(mine, "action") && mine.action !== null) throw new FileError(where, "this state takes no action in its type");
            states[n] = st;
            continue;
          }
          if (t.kind === "sequence") {
            const max = Number.isInteger(s.steps) ? s.steps : MAX_SEQUENCE_STEPS;
            const steps = asList(mine.steps);
            if (steps.length > max) throw new FileError(where, `${steps.length} steps; the type has ${max}`);
            const resolved = steps.map((x, i) => {
              if (isObj(x) && isNum(x.pause)) return { pause: x.pause };
              if (isObj(x) && x.next === true) return { next: true };
              if (isObj(x) && typeof x.set === "string") {
                const cut = x.set.lastIndexOf(".");
                const r = sendOf3(layers, { set: x.set.slice(cut + 1) }, x.set.slice(0, cut), kindOf(layers, x.set.slice(0, cut)));
                if (r.error) throw new FileError(`${where}, step ${i + 1}`, r.error);
                if (holdOf(layers, r.action)) throw new FileError(`${where}, step ${i + 1}`, `${r.action} holds, so it cannot be a sequence step`);
                return { set: x.set, action: r.action };
              }
              if (typeof x === "string") {
                if (holdOf(layers, x)) throw new FileError(`${where}, step ${i + 1}`, `${x} holds, so it cannot be a sequence step`);
                if (!own(layers.actions.actions, x)) report.push({ widget: widgetId, type: tid, control: c, state: n, note: `step ${i + 1}: ${x} is not in actions.json` });
                return { action: x };
              }
              throw new FileError(`${where}, step ${i + 1}`, "a step is an action id, { set }, { next: true } or { pause }");
            });
            slot.steps = resolved.length;
            Object.assign(st, { send: { sequence: widgetId }, steps: resolved, label: String(w.name || widgetId), can: resolved.length > 0, inSeat: resolved.some((x) => inSeatOf(layers, x.action)) });
            states[n] = st;
            continue;
          }
          let a = own(mine, "action") ? mine.action : undefined;
          let why = "the widget's";
          if (a === undefined) {
            const def = defaultOf(layers, data, dkind, n, s, actionStates);
            if (!def) throw new FileError(where, "no action and no default");
            [a, why] = [def.a, def.why];
          }
          const r = sendOf3(layers, a, data, dkind);
          if (r.error) throw new FileError(where, r.error);
          if (r.unknown) report.push({ widget: widgetId, type: tid, control: c, state: n, note: `${r.action} is not in actions.json; it is sent as written` });
          report.push({ widget: widgetId, type: tid, control: c, state: n, assigned: why, sends: r.send });
          const holdId = r.next ? "" : r.action;
          const nextHold = r.next && asList((layers.actions.data[data] || {}).positions).some((p) => holdOf(layers, p.set));
          Object.assign(st, { send: r.send, action: true, sets: s.is && !r.sets && dkind === "switch" ? "" : r.sets, label: r.label, hold: holdOf(layers, holdId) || Boolean(nextHold), inSeat: inSeatOf(layers, r.action, data), can: r.send !== null, flipGuard: Boolean(r.flipGuard) });
          states[n] = st;
        }
        const firstAction = actionStates.map((n) => states[n]).find((x) => x.send);
        controls[c] = {
          slot: ctl.slot || "", data: typeof data === "string" ? data : "", kind: dkind, latch: ctl.latch === true || (c === "main" && t.latch === true),
          momentary: names.some((n) => states[n].action === null), states, order: names,
          label: firstAction ? firstAction.label : "", inSeat: actionStates.some((n) => states[n].inSeat),
        };
      }
      if (panel && Object.values(controls).some((x) => Object.values(x.states).some((s) => s.send)) && w.reads) throw new FileError(at, "a type with a control that takes an action cannot read a crewmate");
      const drawings = isObj(layers.types.drawings) ? layers.types.drawings : {};
      return { model: { widget: widgetId, type: tid, choice: choiceId, name: String(w.name || widgetId), tip: String(w.tip || t.tip || ""), theme: w.theme || "default", category: w.category || "", def: t, drawing: withChoiceOptions(drawingOf(t, drawings, tid), choice.options), slot, controls, text: isObj(choice.text) ? choice.text : {}, fonts: (layers.themes || {}).fonts || {} }, report };
    } catch (e) {
      if (e instanceof FileError) return fail(e.key, e.reason);
      throw e;
    }
  }

  /** A type's drawing: a list of layers, its own drawing keys, or a shared one by `use` with the options it sets. */
  function drawingOf(t, drawings, tid) {
    const d = t.drawing;
    if (Array.isArray(d)) return { layers: d, chosen: {} };
    if (!isObj(d)) throw new FileError(`${tid}.drawing`, "must be a list of layers, a drawing, or { use, options }");
    if (!own(d, "use")) { keysOf(d, DRAWING_KEYS, `${tid}.drawing`); return { ...d, chosen: {} }; }
    keysOf(d, ["use", "options"], `${tid}.drawing`);
    if (!own(drawings, d.use) || !isObj(drawings[d.use])) throw new FileError(`${tid}.drawing.use`, `no drawing '${String(d.use).slice(0, 40)}' in types.json`);
    keysOf(drawings[d.use], DRAWING_KEYS, `drawings.${d.use}`);
    const offered = isObj(drawings[d.use].optionsOffered) ? drawings[d.use].optionsOffered : {};
    const chosen = { ...(isObj(t.options) ? t.options : {}), ...(isObj(d.options) ? d.options : {}) };
    const ownOptions = isObj(drawings[d.use].options) ? drawings[d.use].options : {};
    for (const k of Object.keys(chosen)) if (!own(offered, k) && !own(ownOptions, k)) throw new FileError(`${tid}.drawing.options.${k.slice(0, 32)}`, `the drawing ${d.use} does not offer it`);
    return { ...drawings[d.use], chosen };
  }

  /**
   * A format 3 text box as the engine's: placed by the engine at `placement_center` (numbers on
   * the type at 48 px cells, or formulas in the tile's pixels), or by the drawing, read as text.<id>.
   */
  function checkBox3(b, i, ref, fonts, text, label, report) {
    const at = `textBoxes[${i}]`;
    keysOf(b, BOX3_KEYS, at);
    if (!Number.isInteger(b.id) || b.id < 1 || b.id > 999) throw new FileError(`${at}.id`, "must be a whole number counting up from 1");
    if (own(b, "role") && !["label", "title", "value"].includes(b.role)) throw new FileError(`${at}.role`, "must be label, title or value");
    const role = b.role || "label";
    const byDrawing = b.placed === "drawing";
    if (own(b, "placed") && !byDrawing) throw new FileError(`${at}.placed`, "is \"drawing\" when the drawing places it");
    if (byDrawing === own(b, "placement_center")) throw new FileError(at, "needs placement_center, or \"placed\": \"drawing\"");
    let font = role;
    if (own(b, "font") && b.font !== "theme") {
      if (typeof b.font !== "string" || !FONT_ROLE.test(b.font)) throw new FileError(`${at}.font`, "is \"theme\" or a name from the themes' font list");
      if (fonts && !own(fonts, b.font)) report.push({ box: b.id, note: `font '${b.font}' is not in the font list; the theme's ${role} font is used` });
      else font = b.font;
    }
    const B = { f3: true, id: String(b.id), name: typeof b.name === "string" ? b.name.slice(0, MAX_BOX_TEXT) : role === "title" ? "Title" : `Text ${b.id}`, hint: typeof b.hint === "string" ? b.hint.slice(0, MAX_BOX_HINT) : "", title: role === "title", placed: !byDrawing, ref, left: 0, top: 0, align: "center", size: 12, font, role, tone: b.tone, text: "", value: undefined, edit: { text: false, size: null, move: 0 } };
    if (!byDrawing) {
      const pc = b.placement_center;
      if (!Array.isArray(pc) || pc.length !== 2) throw new FileError(`${at}.placement_center`, "must be [x, y]: numbers in pixels on the type, or formulas");
      for (const [j, k, kf, max] of [[0, "left", "leftF", ref.w], [1, "top", "topF", ref.h]]) {
        if (typeof pc[j] === "string") B[kf] = pc[j];
        else if (isNum(pc[j]) && pc[j] >= 0 && pc[j] <= max) B[k] = pc[j];
        else throw new FileError(`${at}.placement_center`, `must be within the type, 0 to ${max} px, or a formula`);
      }
      if (own(b, "align")) {
        if (!own(BOX_ALIGN, b.align)) throw new FileError(`${at}.align`, "must be center, left or right");
        B.align = b.align;
      }
      if (typeof b.size === "string") B.sizeF = b.size;
      else if (isNum(b.size) && b.size >= BOX_SIZE[0] && b.size <= BOX_SIZE[1]) B.size = b.size;
      else if (Array.isArray(b.size) && b.size.length === 2 && b.size.every(isNum)) B.size = b.size[1];
      else if (own(b, "size")) throw new FileError(`${at}.size`, `must be a font size of ${BOX_SIZE[0]} to ${BOX_SIZE[1]} px, [min, max], or a formula`);
      if (own(b, "fit")) {
        if (typeof b.fit !== "string") throw new FileError(`${at}.fit`, "must be a formula: the room the text may take");
        B.fit = b.fit;
      }
    } else for (const k of ["align", "size", "fit"]) if (own(b, k)) throw new FileError(`${at}.${k}`, "is for a box the engine places; the drawing places this one");
    if (own(b, "editable")) {
      keysOf(b.editable, ["text", "size", "move"], `${at}.editable`);
      const e = b.editable;
      B.edit.text = e.text === true;
      if (byDrawing && (own(e, "size") || own(e, "move"))) throw new FileError(`${at}.editable`, "a box the drawing places offers its text only");
      if (own(e, "size")) {
        if (!Array.isArray(e.size) || e.size.length !== 2 || !e.size.every((x) => isNum(x) && x >= BOX_SIZE[0] && x <= BOX_SIZE[1]) || e.size[0] > e.size[1]) throw new FileError(`${at}.editable.size`, "must be [min, max] font sizes");
        B.edit.size = e.size.slice();
      }
      if (own(e, "move")) {
        if (!(isNum(e.move) && e.move >= 0 && e.move <= BOX_MOVE)) throw new FileError(`${at}.editable.move`, `must be 0 to ${BOX_MOVE} px`);
        B.edit.move = e.move;
      }
    }
    if (own(b, "colour")) {
      if (!own(COLOURS, b.colour)) throw new FileError(`${at}.colour`, `must be one of the theme's colours: ${Object.keys(COLOURS).join(", ")}`);
      B.colour = b.colour;
    }
    if (own(b, "default_text") && typeof b.default_text !== "string") throw new FileError(`${at}.default_text`, "must be text");
    if (own(b, "show") && typeof b.show !== "string") throw new FileError(`${at}.show`, "must be a field or a formula");
    // What it shows with nothing set: the widget's text, else the type's default text, else its show field.
    const set = own(text, B.id) && typeof text[B.id] === "string" ? text[B.id] : own(b, "default_text") && b.default_text ? b.default_text : "";
    if (set) B.text = set.slice(0, MAX_BOX_TEXT);
    else if (b.show === "label") B.value = `label != '' ? label : ${quote(label.slice(0, MAX_BOX_TEXT))}`;
    else if (own(b, "show")) B.value = own(SHOWN_FIELDS, b.show) ? SHOWN_FIELDS[b.show] : b.show;
    return B;
  }

  /** The live fields of each control, as formulas over the slot and the press the engine remembers. */
  function controlLets(model) {
    const lets = {}, runtime = [];
    for (const [c, ctl] of Object.entries(model.controls)) {
      const base = ctl.slot ? `slot.${ctl.slot}` : "slot";
      const reported = ctl.kind === "switch" || ctl.kind === "mode";
      const V = `${base}.value`, M = `${base}.movingTo`;
      const C = `control.${c}`;
      runtime.push(`${C}.last`, `${C}.pend`, `${C}.step`, `${C}.seat`, `${C}.sent`);
      const acts = ctl.order.filter((n) => ctl.states[n].action === true);
      for (const n of ctl.order) {
        const st = ctl.states[n];
        const S = `${C}.state.${n}`;
        if (st.action === null) lets[`${S}.on`] = acts.length ? `not (${acts.map((x) => `${C}.state.${x}.on`).join(" or ")})` : "true";
        else if (st.sets && reported) lets[`${S}.on`] = `known(${V}) ? ${V} == ${quote(st.sets)} : ${C}.last == ${quote(n)}`;
        // Two presses or more on nothing the game reports (port locks): the last one the game took shows, in every window.
        else if (ctl.momentary && acts.length > 1) lets[`${S}.on`] = `${C}.step != '' ? ${C}.last == ${quote(n)} : ${C}.sent == ${quote(n)}`;
        else if (ctl.momentary) lets[`${S}.on`] = `${C}.step != '' and ${C}.last == ${quote(n)}`;
        else if (ctl.kind === "sequence") lets[`${S}.on`] = `${base}.value == 'running'`;
        else lets[`${S}.on`] = `${C}.last == ${quote(n)}`;
        lets[`${S}.waiting`] = st.sets && ctl.kind === "switch" ? `${C}.pend == ${quote(n)} or (known(${M}) and ${M} == ${quote(st.sets)})` : `${C}.pend == ${quote(n)}`;
        lets[`${S}.can`] = st.can ? `${C}.seat` : "false";
        lets[`${S}.label`] = quote(st.label);
        lets[`${S}.hold`] = st.hold ? "true" : "false";
      }
      const shownOrder = [...acts, ...ctl.order.filter((n) => !acts.includes(n))];
      const rest = ctl.order.find((n) => ctl.states[n].action === null) || ctl.order[0] || "";
      lets[`${C}.shown`] = shownOrder.reduceRight((acc, n) => `${C}.state.${n}.on ? ${quote(n)} : ${acc}`, quote(rest));
      const lit = acts.filter((n) => ctl.states[n].is !== "off" && ctl.states[n].sets !== "off" && n !== "off");
      lets[`${C}.lit`] = lit.length ? lit.map((n) => `${C}.state.${n}.on`).join(" or ") : "false";
      lets[`${C}.can`] = acts.some((n) => ctl.states[n].can) ? `${C}.seat` : "false";
      lets[`${C}.label`] = quote(ctl.label);
      // The main control's states are the type's: state.<name>.
      if (c === "main") for (const n of ctl.order) for (const f of ["on", "waiting", "can", "label", "hold"]) lets[`state.${n}.${f}`] = `${C}.state.${n}.${f}`;
    }
    return { lets, runtime };
  }

  /** A press area's target: the state it names, or the control's next from the state shown now. */
  function f3Target(w, P, scope, inst) {
    const ctl = w.f3.controls[P.f3.control];
    if (P.f3.state !== "next") return ctl.states[P.f3.state] ? P.f3.state : null;
    const acts = ctl.order.filter((n) => ctl.states[n].action === true);
    if (!acts.length) return null;
    if (ctl.momentary) return acts[0];
    const shown = scope ? scope[`control.${P.f3.control}.shown`] : inst && inst.last.get(P.f3.control);
    const i = acts.indexOf(shown);
    return acts[(i + 1) % acts.length];
  }

  /** The state of a control's last press the game took, as the service pushes it to every page. */
  function f3Sent(w, vals, c) {
    const key = `${w.f3.widget}|${w.f3.choice}|${c}`;
    return vals && isObj(vals.presses) && own(vals.presses, key) && typeof vals.presses[key] === "string" ? cut(vals.presses[key]) : "";
  }

  /** The press the engine remembers for each control, and the seat, as names a frame reads. */
  function f3Runtime(inst, scope, step, lay, vals) {
    const pending = inst.pending ? inst.targets.get(inst.pending.id) : "";
    const pendingControl = inst.pending ? (inst.widget.press.find((p) => p.id === inst.pending.id) || {}).f3 : null;
    const stepControl = step && inst.step ? (inst.widget.press.find((p) => p.id === inst.step.id) || {}).f3 : null;
    for (const [c, ctl] of Object.entries(inst.widget.f3.controls)) {
      scope[`control.${c}.last`] = inst.last.get(c) || "";
      scope[`control.${c}.sent`] = f3Sent(inst.widget, vals, c);
      scope[`control.${c}.pend`] = pendingControl && pendingControl.control === c ? pending || "" : "";
      scope[`control.${c}.step`] = stepControl && stepControl.control === c ? step : "";
      // Out of the seat greys what needs it; with no seat reported, everything counts as available.
      scope[`control.${c}.seat`] = !(ctl.inSeat && lay.seated === false);
    }
  }

  /**
   * A resolved widget (resolveWidget's model) as a widget the engine draws: its drawing as a
   * format 2 look, its text boxes as the engine's, and each control's live fields.
   * `boxes` is the player's choices on the board, by box id. Returns { widget } or { errors }.
   */
  function compileType(model, boxes) {
    try {
      return { widget: compileTypeDef(model, boxes) };
    } catch (e) {
      if (e instanceof FileError) return { errors: [{ key: e.key, reason: e.reason }] };
      throw e;
    }
  }

  function compileTypeDef(model, boxes) {
    const t = model.def, d = model.drawing;
    if (!Array.isArray(t.size) || t.size.length !== 2 || !t.size.every((n) => Number.isInteger(n) && n >= 1 && n <= 24)) throw new FileError(`${model.type}.size`, "must be [w, h] in cells, 1 to 24");
    // The compiled look's own name is capped as format 1's is; the widget's whole name stays its label.
    const look = { name: String(model.name).slice(0, 40), tip: model.tip, size: t.size };
    for (const k of ["let", "layers", "icons", "tables", "images", "masks", "image", "state", "keyWords", "pressedMs"]) if (own(d, k)) look[k] = d[k];
    // A drawing names a PNG or WebP picture by its file in the widget's folder, as a format 2 look's raster.
    if (isObj(d.images)) look.images = Object.fromEntries(Object.entries(d.images).map(([n, p]) => [n, typeof p === "string" ? { raster: p } : p]));
    look.layers = asList(d.layers).slice();
    const offered = isObj(d.optionsOffered) ? d.optionsOffered : {};
    // A drawing's own format 2 options (text, positions, range, number) stay as they were; the type sets their values.
    const opts = isObj(d.options) ? { ...d.options } : {};
    const lets = isObj(look.let) ? { ...look.let } : {};
    for (const [k, o] of Object.entries(offered)) {
      const v = own(d.chosen, k) ? d.chosen[k] : isObj(o) && own(o, "default") ? o.default : isObj(o) && Array.isArray(o.values) ? o.values[0] : undefined;
      if (isObj(o) && Array.isArray(o.values) && !o.values.includes(v)) throw new FileError(`${model.type}.options.${k}`, `must be ${o.values.join(" or ")}`);
      if (own(OPTIONS, k)) opts[k] = v;
      else if (v !== undefined) lets[k] = typeof v === "string" ? quote(v) : String(v);
    }
    if (Object.keys(opts).length) look.options = opts;
    if (Object.keys(lets).length) look.let = lets;
    // Each state's own drawing over the shared one, while it is the state shown.
    for (const [c, ctl] of Object.entries(model.controls)) {
      for (const n of ctl.order) {
        const sd = ctl.states[n].drawing;
        if (sd !== undefined) look.layers.push({ type: "group", show: `control.${c}.shown == ${quote(n)}`, layers: asList(sd) });
      }
    }
    const main = model.controls.main;
    if (!own(d, "image") && main && main.order.some((n) => main.states[n].image)) {
      look.image = main.order.reduceRight((acc, n) => (main.states[n].image ? `control.main.shown == ${quote(n)} ? ${quote(main.states[n].image)} : ${acc}` : acc), "''");
    }
    // Press areas name a control and a state; the state's assignment, not the drawing, decides the send.
    const targets = [];
    const press = asList(d.press).map((p, i) => {
      if (!isObj(p)) throw new FileError(`press[${i}]`, "must be an object");
      const { control, state, send, ...area } = p;
      const target = { control: typeof control === "string" ? control : "main", state: typeof state === "string" ? state : isObj(send) && typeof send.state === "string" ? send.state : "" };
      if (!own(model.controls, target.control)) throw new FileError(`press[${i}].control`, `the type has no control '${String(target.control).slice(0, 32)}'`);
      if (target.state !== "next" && !own(model.controls[target.control].states, target.state)) throw new FileError(`press[${i}].state`, `names a state of ${target.control}, or next`);
      targets.push(target);
      return { id: `p${i}`, ...area, send: { slot: "action" } };
    });
    const takesAction = Object.values(model.controls).some((c) => Object.values(c.states).some((s) => s.action === true));
    if (!press.length && !own(d, "pressEach") && takesAction && model.controls.main) {
      press.push({ id: "tile", x: 0, y: 0, w: "W", h: "H", send: { slot: "action" } });
      targets.push({ control: "main", state: "next" });
    }
    if (press.length) look.press = press;
    const ref = { w: t.size[0] * BOX_CELL, h: t.size[1] * BOX_CELL };
    const report = [];
    const ids = new Set();
    const textBoxes = asList(t.textBoxes).map((b, i) => {
      const B = checkBox3(b, i, ref, model.fonts, model.text, model.name, report);
      if (ids.has(B.id)) throw new FileError(`textBoxes[${i}].id`, `${B.id} is used twice`);
      ids.add(B.id);
      return chooseBox(B, boxes);
    });
    if (textBoxes.length > MAX_BOXES) throw new FileError("textBoxes", `more than ${MAX_BOXES} text boxes`);
    const f3 = controlLets(model);
    // A drawing may ask after a state or control its type lacks (the rocker's centre): it reads as missing.
    const asked = JSON.stringify([look.let, look.layers, look.press, look.image, look.state, asList(t.textBoxes).map((b) => [b.show, b.tone, b.placement_center, b.size, b.fit])]);
    for (const m of asked.matchAll(/\b(?:state|control)\.[A-Za-z0-9_]+(?:\.state\.[A-Za-z0-9_]+)?\.[A-Za-z_]+/g)) {
      if (!own(f3.lets, m[0]) && !f3.runtime.includes(m[0]) && F3_NAME.test(m[0])) f3.lets[m[0]] = "missing";
    }
    const w = compileF3Look(look, model.slot, textBoxes, f3, d.chosen);
    w.press.forEach((P, i) => { if (targets[i]) P.f3 = targets[i]; });
    w.f3 = { controls: model.controls, widget: model.widget, choice: model.choice, type: model.type, report };
    return w;
  }

  /** compileLookDef for a type: its look over its slot, with the engine's names and boxes. */
  function compileF3Look(look, slot, textBoxes, f3, chosen) {
    return compileLookDef(look, slot, isObj(chosen) ? chosen : {}, undefined, { textBoxes, f3, pressCap: F3_PRESS_CAP });
  }

  /**
   * The model compileType draws, from the service's widgets model (GET /api/widgets, format 3):
   * one widget, one of its choices (each control's states as the service resolved them), and the
   * slot the page made from the catalog. The service's resolution is the one sent, so the page
   * never works out a send of its own.
   */
  function modelFromService(svc, w, choice, slot) {
    const def = (isObj(svc.types) && isObj(svc.types[choice.type]) ? svc.types[choice.type] : choice.typeJson) || {};
    const tctl = controlsOf(def);
    const slotKind = (name) => (name ? (isObj(slot.slots) && isObj(slot.slots[name]) ? slot.slots[name].type : "") : slot.type);
    const controls = {};
    for (const c of asList(choice.controls)) {
      const tc = isObj(tctl[c.name]) ? tctl[c.name] : { states: {} };
      const kind = slotKind(c.slot) || "";
      const order = Object.keys(tc.states || {});
      const states = {};
      for (const n of order) {
        const ts = isObj(tc.states[n]) ? tc.states[n] : {};
        const ss = asList(c.states).find((x) => x && x.name === n) || {};
        const send = isObj(ss.send) && ss.send.kind !== "nothing" ? ss.send : null;
        const is = ts.is || ss.is || "";
        const sets = send && send.kind === "set" ? String(send.position || "") : kind === "switch" ? is || (n === "on" || n === "off" ? n : "") : "";
        states[n] = {
          action: ts.action === true ? true : null, is, image: typeof ts.image === "string" ? ts.image : "", drawing: ts.drawing,
          send, sets, label: String(ss.label || ""), hold: ss.hold === true, inSeat: c.inSeat === true, can: ss.can === true && Boolean(send),
          steps: send && send.kind === "steps" ? asList(send.steps) : undefined,
        };
      }
      const first = order.map((n) => states[n]).find((x) => x.action === true && x.send);
      controls[c.name] = { slot: c.slot || "", data: c.data || "", kind, latch: c.latch === true, momentary: order.some((n) => states[n].action === null), states, order, label: first ? first.label : "", inSeat: c.inSeat === true };
    }
    return {
      widget: w.id, choice: choice.id, type: choice.type, name: String(w.name || w.id), tip: String(w.tip || def.tip || ""), theme: w.theme || "default", category: w.category || "",
      def, drawing: withChoiceOptions(drawingOf(def, isObj(svc.drawings) ? svc.drawings : {}, choice.type), choice.options), slot, controls, text: isObj(choice.text) ? choice.text : {}, fonts: isObj(svc.fonts) ? svc.fonts : {},
    };
  }

  /** A widget's choice sets the drawing's options over the type's (Open on the doors' On key). */
  function withChoiceOptions(drawing, options) {
    if (!isObj(options)) return drawing;
    const offered = isObj(drawing.optionsOffered) ? drawing.optionsOffered : {};
    const ownOptions = isObj(drawing.options) ? drawing.options : {};
    const chosen = { ...drawing.chosen };
    for (const [k, v] of Object.entries(options)) if (own(offered, k) || own(ownOptions, k)) chosen[k] = v;
    return { ...drawing, chosen };
  }

  /** What the pane offers for each box: text, and size and move where the type allows; drawing-placed boxes text only. */
  function boxControls3(model) {
    if (!model || !isObj(model.def)) return [];
    const ref = { w: model.def.size[0] * BOX_CELL, h: model.def.size[1] * BOX_CELL };
    try {
      return asList(model.def.textBoxes).map((b, i) => checkBox3(b, i, ref, model.fonts, model.text, model.name, []))
        .map((B) => ({ id: B.id, name: B.name, hint: B.hint, role: B.role, textOnly: !B.placed, text: B.edit.text, size: B.edit.size, defaultSize: B.sizeF ? null : B.size, move: B.edit.move, placeholder: B.text || (B.value === undefined ? "" : B.value.startsWith("label != ''") ? model.name : /^slot\.short$/.test(B.value) ? model.slot.short || "" : "") }))
        .filter((c) => c.text || c.size || c.move);
    } catch (e) {
      if (e instanceof FileError) return [];
      throw e;
    }
  }

  return { FORMAT, FORMAT3, DATA_KINDS, mergeLayers, offeredTypes, typeFits, resolveWidget, modelFromService, compileType, boxControls3, CAPS, pathError, buildIcon, appIcons, arcD, parse, tokenize, compile, compileLook, textBoxControls, titleBox, withBoxDefaults, pressWarning, shownPositions, shorten, instance, frame, press, hitTest, pressArea, answered, readBinds, traceD, tracePoints, sweepD, textw, mount, loop, iconStateOf, SAMPLE_DT };
});
