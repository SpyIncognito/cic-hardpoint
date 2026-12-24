// The key layer of widgets from files (the key layer of a drawing, docs/widget-format-v3.md): the app's key, built
// from data only. A file gives a box, a label, up to three words, a meaning, an icon and the press
// area it belongs to; the app draws the same elements as dash.html's keyHtml, with createElement
// and textContent, so the page's .key CSS (RSI and Drake) applies unchanged. The widget engine
// compiles and evaluates the layer through this module and hands it a host element.
(function (root, factory) {
  const api = factory();
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.HP_KEY = api;
})(typeof self !== "undefined" ? self : this, function () {
  "use strict";

  const KEYS = ["type", "show", "x", "y", "w", "h", "label", "words", "short", "sub", "wordsWhenSmall", "meaning", "icon", "file", "press"];
  const MEANINGS = ["on", "off", "warn", "bad", "sel", "arm", "ok"];
  // A widget's choice for all its keys' words: each sized alone, or all at the size the longest needs.
  const KEY_WORDS = ["own", "same"];
  // A per-meaning icon map may also name the icon for no data.
  const ICON_MEANINGS = [...MEANINGS, "nd"];
  // A group that changes how the key looks would let a file shrink, hide or fade the app's marks.
  const GROUP_REFUSED = ["tilt", "scale", "clip", "mask", "opacity", "filter"];
  const MAX_WORDS = 3;
  // Every key word is sized as if it were this many characters long, so one look draws ESP and
  // Shields on at one size; a longer word wraps onto a second line before it shrinks. A word under
  // a label is a state (ON, DOWN), measured as a state's length.
  const WORD_REF = 10;
  const STATE_REF = 4;
  const TEXT_MAX = 40;
  // Small enough for a one-cell widget at 48 px cells, large enough for the NO DATA strip.
  const MIN_BOX = { w: 40, h: 28 };
  // A file icon's state for each meaning; a state the icon lacks falls back to idle, then off.
  const FILE_STATE = { on: "on", sel: "on", ok: "on", off: "off", arm: "changing", warn: "idle", bad: "idle", nd: "nodata" };
  const STEP_STATE = { pressed: "pressed", refused: "refused" };
  const ICON_NAME = /^[a-z0-9-]{1,40}$/;
  const PRESS_ID = /^[A-Za-z_][A-Za-z0-9_]{0,31}$/;

  const isObj = (x) => x !== null && typeof x === "object" && !Array.isArray(x);
  const own = (o, k) => isObj(o) && Object.prototype.hasOwnProperty.call(o, k);
  const isNum = (x) => typeof x === "number" && Number.isFinite(x);
  const cut = (x) => (typeof x === "string" ? x : isNum(x) ? String(x) : "").slice(0, TEXT_MAX);

  /** An icon key: one name, or a map from meaning to name, each checked by `ok`. */
  function iconChoice(v, at, ok, why, fail) {
    if (typeof v === "string") {
      if (!ok(v)) fail(at, why);
      return { all: v };
    }
    if (!isObj(v)) fail(at, `must be ${why.replace(/^must be /, "")}, or a map from meaning to one`);
    const map = Object.create(null);
    for (const k of Object.keys(v)) {
      if (!ICON_MEANINGS.includes(k)) fail(`${at}.${k.slice(0, 40)}`, `not a meaning; a key's meanings are ${ICON_MEANINGS.join(", ")}`);
      if (typeof v[k] !== "string" || !ok(v[k])) fail(`${at}.${k}`, why);
      map[k] = v[k];
    }
    if (!Object.keys(map).length) fail(at, "names no icon");
    return { map };
  }

  /**
   * Checks a key layer. `ctx`: formula(src, at) compiles one formula; icons is the widget's own
   * icon set; parents are the raw groups the key sits in, outermost first; fail(at, why) throws.
   */
  function compile(l, at, ctx) {
    const { formula, icons, parents = [], fail } = ctx;
    if (!isObj(l)) fail(at, "a layer must be an object");
    for (const k of Object.keys(l)) if (!KEYS.includes(k)) fail(`${at}.${k.slice(0, 40)}`, "not a key of a key layer; the app draws the key's look, so a file gives only its box, label, words, meaning, icon and press");
    parents.forEach((g, i) => {
      const bad = GROUP_REFUSED.find((k) => own(g, k));
      if (bad) fail(`${at}`, `a key may not sit in a group with ${bad} (group ${i + 1} out): nothing may shrink, clip or fade the app's marks on a key`);
    });
    const L = { type: "key", at, f: {}, words: [] };
    for (const k of ["x", "y", "w", "h"]) {
      if (!own(l, k)) fail(`${at}.${k}`, "is required");
      L.f[k] = formula(l[k], `${at}.${k}`);
    }
    if (!own(l, "meaning")) fail(`${at}.meaning`, `is required: a formula giving one of ${MEANINGS.join(", ")}`);
    L.f.meaning = formula(l.meaning, `${at}.meaning`);
    if (own(l, "show")) L.f.show = formula(l.show, `${at}.show`);
    if (own(l, "label")) L.f.label = formula(l.label, `${at}.label`);
    if (own(l, "sub")) L.f.sub = formula(l.sub, `${at}.sub`);
    if (own(l, "short")) L.f.short = formula(l.short, `${at}.short`);
    if (own(l, "wordsWhenSmall")) {
      if (l.wordsWhenSmall !== "hide" && l.wordsWhenSmall !== "keep") fail(`${at}.wordsWhenSmall`, "must be hide or keep");
      L.hideSmall = l.wordsWhenSmall === "hide";
    }
    if (own(l, "words")) {
      if (!Array.isArray(l.words) || l.words.length > MAX_WORDS) fail(`${at}.words`, `must be a list of up to ${MAX_WORDS} texts`);
      L.words = l.words.map((src, i) => formula(src, `${at}.words[${i}]`));
    }
    if (own(l, "icon") && own(l, "file")) fail(at, "a key has icon (the app's) or file (the widget's own), not both");
    if (own(l, "icon")) L.icon = iconChoice(l.icon, `${at}.icon`, (n) => ICON_NAME.test(n), "must be one of the app's icon names", fail);
    if (own(l, "file")) L.file = iconChoice(l.file, `${at}.file`, (n) => own(icons, n), "must be one of the widget's own icons", fail);
    if (own(l, "press")) {
      if (typeof l.press !== "string" || !PRESS_ID.test(l.press)) fail(`${at}.press`, "must be the id of one of the widget's press areas");
      L.press = l.press;
    }
    return L;
  }

  /** The widget's top-level `keyWords`: "own" (each key sizes its words alone) unless it says "same". */
  function keyWords(def, fail) {
    if (!own(def, "keyWords")) return "own";
    if (!KEY_WORDS.includes(def.keyWords)) fail("keyWords", `must be ${KEY_WORDS.join(" or ")}`);
    return def.keyWords;
  }

  /** After the press areas are compiled: each key's press names one of them. */
  function link(keys, pressIds, fail) {
    const ids = new Set(pressIds);
    for (const L of keys) if (L.press !== undefined && !ids.has(L.press)) fail(`${L.at}.press`, `the widget has no press area '${L.press}'`);
  }

  const pickIcon = (choice, m) => (!choice ? undefined : choice.all !== undefined ? choice.all : choice.map[m] !== undefined ? choice.map[m] : choice.map.off);

  /**
   * One frame of a key. `io`: run(tree) evaluates in the layer's scope; nd is true when every bind
   * the meaning reads is missing, part when only some are; ox and oy are the parent groups' move;
   * W and H the widget's box. The file's meaning can never take the app's NO DATA away.
   */
  function out(L, io) {
    if (L.f.show && io.run(L.f.show) !== true) return { key: true, hidden: true };
    const b = ["x", "y", "w", "h"].map((k) => io.run(L.f[k]));
    if (!b.every(isNum)) return { key: true, hidden: true };
    const W = isNum(io.W) ? io.W : Infinity, H = isNum(io.H) ? io.H : Infinity;
    const w = Math.min(Math.max(b[2], MIN_BOX.w), W), h = Math.min(Math.max(b[3], MIN_BOX.h), H);
    // Kept inside the widget, so its edge, strip and glyph are never cut off by the tile.
    const x = Math.min(Math.max(b[0] + (io.ox || 0), 0), Math.max(0, W - w));
    const y = Math.min(Math.max(b[1] + (io.oy || 0), 0), Math.max(0, H - h));
    const said = io.run(L.f.meaning);
    const m = io.nd || !MEANINGS.includes(said) ? "nd" : said;
    const words = L.words.map((t) => cut(io.run(t))).filter((t) => t.trim());
    // A key with no sub line of its own shows whose card it reads there (`reads`), on its own line.
    return {
      key: true, hidden: false, box: [x, y, w, h], m, part: Boolean(io.part) && m !== "nd",
      label: L.f.label ? cut(io.run(L.f.label)) : "", words, sub: L.f.sub ? cut(io.run(L.f.sub)).trim() : cut(io.reads || "").trim(), short: L.f.short ? cut(io.run(L.f.short)).trim() : "", hideSmall: Boolean(L.hideSmall),
      icon: pickIcon(L.icon, m), file: pickIcon(L.file, m), press: L.press,
    };
  }

  /** Whether two shown keys in a frame's layer outputs overlap: one could cover the other's marks. */
  function overlap(layers) {
    const boxes = [];
    const walk = (o) => {
      if (!o) return;
      if (o.key) { if (!o.hidden) boxes.push(o.box); return; }
      for (const k of o.kids || []) walk(k);
      for (const k of o.items || []) walk(k);
    };
    for (const o of layers) walk(o);
    for (let i = 0; i < boxes.length; i++) {
      for (let j = i + 1; j < boxes.length; j++) {
        const [a, c] = [boxes[i], boxes[j]];
        if (a[0] < c[0] + c[2] - 0.5 && c[0] < a[0] + a[2] - 0.5 && a[1] < c[1] + c[3] - 0.5 && c[1] < a[1] + a[3] - 0.5) return true;
      }
    }
    return false;
  }

  /** The icon size and place keyHtml gives: 48, 24 or none, and whether the caution glyph takes its place. */
  function iconPlace(m, W, H, has, labelStep) {
    const inPlace = (m === "warn" || m === "bad") && (H < 64 || W < 120);
    const room = m === "nd" ? H - labelStep - 8 : H;
    const any = inPlace || has;
    const size = !any ? 0 : room >= 96 && W >= 150 ? 48 : room >= 36 && W >= 80 ? 24 : 0;
    return { inPlace, size, top: Math.floor((room - size) / 2) };
  }

  /**
   * Icon only: a key that hides its words when small, has an icon, and has no room for it beside
   * them draws a 24 px icon in the middle, as the built-in power keys do. Its tooltip stays the
   * app's words for its press.
   */
  function iconOnly(o, W, H, has, labelStep) {
    if (!o.hideSmall || !has || iconPlace(o.m, W, H, true, labelStep).size) return null;
    const room = o.m === "nd" ? H - labelStep - 8 : H;
    if (room < 24) return null;
    return { left: Math.floor((W - 24) / 2), top: Math.floor((room - 24) / 2) };
  }

  /** Line heights (percent of the key) as the built-in keys use them: a label line, then the words. */
  function heights(hasLabel, n) {
    if (!n) return { label: 22, word: 0 };
    // Under a label the word is a state or what the press does: modest beside the label, never filling the key.
    if (hasLabel) return { label: 15, word: [18, 16, 14][n - 1] };
    return { label: 0, word: [40, 26, 20][n - 1] };
  }

  function span(doc, cls, text) {
    const e = doc.createElement("span");
    e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }
  /** An icon in a 24 or 48 px box, from geometry the engine built (never markup). */
  function iconBox(doc, svg, size) {
    const e = span(doc, size === 48 ? "ic i48" : "ic");
    if (svg) {
      svg.setAttribute("width", "100%");
      svg.setAttribute("height", "100%");
      svg.setAttribute("aria-hidden", "true");
      e.appendChild(svg);
    }
    return e;
  }
  function fitText(doc, cls, text, fh, extra) {
    const e = span(doc, `fit ${cls}`, text);
    e.style.setProperty("--n", String(Math.max(3, text.length + extra)));
    e.style.setProperty("--fh", String(fh));
    return e;
  }

  /** A key word: sized by the key's box and its role (a name, or a state under a label), never by its own length. */
  function wordText(doc, cls, text, fh, ref) {
    const e = span(doc, `fit kw ${cls}`, text);
    e.style.setProperty("--n", String(ref));
    // What the page measures the role's font with: ref characters of a name, or of a state.
    e.dataset.ref = (ref === STATE_REF ? "N" : "n").repeat(ref);
    e.style.setProperty("--fh", String(fh));
    return e;
  }

  /** The key's elements, built once in `host` (the engine's key layer over the widget's drawing). */
  function build(host, doc = host.ownerDocument) {
    const wrap = doc.createElement("div");
    wrap.className = "wff-key";
    wrap.hidden = true;
    host.appendChild(wrap);
    return { wrap, doc, sig: "", boxSig: "" };
  }

  /**
   * Draws a key's frame. `ctx`: appIcon(name) and fileIcon(file, state) give a fresh SVG element or
   * null; holds(id) says the service holds that area's action; hot is the press area under the
   * pointer and down the one under a pointer held down; step is the last press ({ id }) and
   * stepName its timed step; readOnly the widget's bind mark; titlePre the
   * theme's title mark length; labelStep the label size in px; fit(el) sizes text after a change.
   */
  function apply(node, o, ctx = {}) {
    const { wrap, doc } = node;
    if (!o || o.hidden) {
      if (!wrap.hidden) wrap.hidden = true;
      return;
    }
    if (wrap.hidden) wrap.hidden = false;
    const [x, y, W, H] = o.box;
    const boxSig = `${x}|${y}|${W}|${H}`;
    if (boxSig !== node.boxSig) {
      node.boxSig = boxSig;
      Object.assign(wrap.style, { left: `${x}px`, top: `${y}px`, width: `${W}px`, height: `${H}px` });
    }
    const pressable = o.press !== undefined && !ctx.readOnly;
    const held = pressable && Boolean(ctx.holds && ctx.holds(o.press));
    const down = pressable && ctx.down === o.press;
    const step = down ? "pressed" : ctx.step && ctx.step.id === o.press ? ctx.step.name || ctx.stepName || "" : "";
    const iconState = STEP_STATE[step] || FILE_STATE[o.m];
    const sig = JSON.stringify([o.m, o.label, o.words, o.short, o.sub, o.hideSmall, o.icon, o.file, iconState, W, H, held, pressable, ctx.titlePre || 0, ctx.labelStep || 0]);
    if (sig !== node.sig) {
      node.sig = sig;
      node.key = draw(doc, o, { ...ctx, held, pressable, iconState });
      wrap.replaceChildren(node.key);
      if (held) wrap.appendChild(Object.assign(span(doc, "hold-ring"), { title: "Hold to send" }));
      if (ctx.fit) ctx.fit(wrap);
    }
    const k = node.key;
    k.classList.toggle("part", o.part);
    k.classList.toggle("hot", pressable && ctx.hot === o.press);
    if ((k.dataset.step || "") !== step) {
      if (step) k.dataset.step = step;
      else delete k.dataset.step;
    }
  }

  function draw(doc, o, ctx) {
    const [, , W, H] = o.box;
    const labelStep = ctx.labelStep || 11;
    const k = doc.createElement("div");
    k.className = "key big";
    k.dataset.m = o.m;
    if (ctx.pressable) k.classList.add("press");
    if (ctx.held) k.classList.add("confirm", "held");
    const svgOf = () => (o.file !== undefined ? ctx.fileIcon && ctx.fileIcon(o.file, ctx.iconState) : o.icon !== undefined ? ctx.appIcon && ctx.appIcon(o.icon) : null);
    const mine = svgOf();
    const alone = iconOnly(o, W, H, Boolean(mine), labelStep);
    if (alone) {
      const ic = iconBox(doc, mine, 24);
      Object.assign(ic.style, { left: `${alone.left}px`, top: `${alone.top}px` });
      k.classList.add("icon-only");
      k.append(ic, span(doc, "kbar"), span(doc, "kstrip", o.m === "nd" ? "NO DATA" : ""));
      return k;
    }
    const place = iconPlace(o.m, W, H, Boolean(mine), labelStep);
    if (place.inPlace) k.classList.add("gly-in");
    if (place.size) {
      const svg = place.inPlace ? ctx.appIcon && ctx.appIcon("caution") : mine;
      const ic = iconBox(doc, svg, place.size);
      Object.assign(ic.style, { left: "12px", top: `${place.top}px` });
      k.appendChild(ic);
    }
    const kt = span(doc, "kt");
    kt.style.paddingLeft = `${place.size ? place.size + 10 : 0}px`;
    const fh = heights(Boolean(o.label), o.words.length);
    if (o.label) kt.appendChild(fitText(doc, "lbl", o.label, fh.label, ctx.titlePre || 0));
    o.words.forEach((w, i) => {
      const e = wordText(doc, ctx.held ? "val kword" : "val", w, fh.word, o.label ? STATE_REF : WORD_REF);
      // The first word's short form, taken where the word does not fit on one line (the page's sizeText).
      if (i === 0 && o.short && o.short !== w) Object.assign(e.dataset, { long: w, short: o.short });
      kt.appendChild(e);
    });
    // The sub-word is a small label line, the first text to go when the key runs out of room (.opt).
    if (o.sub) kt.appendChild(fitText(doc, "lbl opt", o.sub, 13, 0));
    const gly = span(doc, "kgly");
    gly.appendChild(iconBox(doc, ctx.appIcon && ctx.appIcon("caution"), 24));
    k.append(kt, gly, span(doc, "kbar"), span(doc, "kstrip", o.m === "nd" ? "NO DATA" : ""));
    return k;
  }

  // Only what the page's .key rules do not already give a key inside a widget from a file.
  const CSS = `
    .wff > .wff-keys { position: absolute; inset: 0; pointer-events: none; }
    .wff-key { position: absolute; container-type: size; }
    .wff-key[hidden] { display: none; }
    /* A widget from a file is a .gauge, whose icons are placed absolutely; the corner glyph sits in its own box. */
    .wff-key .kgly > .ic { position: static; }
    body:not(.editing) .wff-key .key.hot { --k-bd: var(--accent); }
    .wff-key .key[data-step="pressed"] { --k-bd: var(--accent); box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--accent) 55%, transparent); }
    .wff-key .key.part::before { content: ""; position: absolute; left: 3px; top: 3px; width: 8px; height: 8px; border-left: 2px dashed var(--m-nd-fg); border-top: 2px dashed var(--m-nd-fg); pointer-events: none; }
    .w.wff[data-bind="not_in_game"] > .wff-keys { opacity: .38; filter: grayscale(1); }
    /* ok: the built-in landed tile, the ok colour as a tint. */
    .wff-key .key[data-m="ok"] { --k-bg: color-mix(in srgb, var(--ok) 22%, var(--bg)); --k-fg: var(--fg); --k-bd: var(--ok); --k-bar: var(--ok); }
    .wff-key .key[data-m="ok"] .kbar { transform: scaleX(1); }
    .wff-key .key.icon-only { padding: 0; }
    /* A key word that needs two lines breaks at a space, the lines balanced. */
    .wff-key .fit.kw.kw2 { white-space: normal; text-wrap: balance; overflow-wrap: normal; }
    /* A sub-word is no title: no title mark, as on the built-in tiles. */
    .wff-key .fit.opt::before { content: none; }
  `;
  if (typeof document !== "undefined") {
    const style = document.createElement("style");
    style.textContent = CSS;
    document.head.appendChild(style);
  }

  return { KEYS, MEANINGS, ICON_MEANINGS, KEY_WORDS, GROUP_REFUSED, MIN_BOX, MAX_WORDS, WORD_REF, STATE_REF, compile, keyWords, link, out, overlap, build, apply, iconPlace, iconOnly };
});
