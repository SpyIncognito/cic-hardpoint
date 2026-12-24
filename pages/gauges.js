// The dashboard gauges' logic that needs no page: each gauge value's scale and bands as the
// service sends them from the catalog, a dial's needle and reading, and the compass card's turn.
// dash.html draws from it; node --test loads it.
(function (root, factory) {
  const api = factory();
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.HP_GAUGES = api;
})(typeof self !== "undefined" ? self : this, function () {
  "use strict";

  const isNum = (x) => typeof x === "number" && Number.isFinite(x);
  const clamp = (x, lo, hi) => Math.min(hi, Math.max(lo, x));
  const inBand = (x, list) => (list || []).some(([a, b]) => x >= a && x < b);

  // By value id, from the catalog (setScales): min and max are the drawn scale; warn and bad are
  // [from, to) ranges in the value's unit; d is the decimals shown; step is the dial's tick spacing.
  const SCALES = Object.create(null);

  const bandsOf = (list) => (Array.isArray(list) ? list.filter((b) => Array.isArray(b) && b.length === 2 && b.every(isNum) && b[0] < b[1]).map(([a, b]) => [a, b]) : []);

  /** The catalog's scales as the service sends them (`scales` in the widgets model), in place of the last. */
  function setScales(sent) {
    for (const id of Object.keys(SCALES)) delete SCALES[id];
    if (!sent || typeof sent !== "object") return;
    for (const [id, s] of Object.entries(sent)) {
      if (!s || !isNum(s.min) || !isNum(s.max) || !(s.min < s.max)) continue;
      const one = { min: s.min, max: s.max, unit: typeof s.unit === "string" ? s.unit : "", warn: bandsOf(s.warning), bad: bandsOf(s.danger) };
      if (isNum(s.step) && s.step > 0) one.step = s.step;
      if (Number.isInteger(s.decimals) && s.decimals >= 0) one.d = s.decimals;
      SCALES[id] = one;
    }
  }

  /** Whether a value's scale has bands, so its tone and its dial reading come from the scale. */
  const gauged = (id) => id in SCALES && SCALES[id].warn.length + SCALES[id].bad.length > 0;

  /** ok, warn, bad, or unknown when there is no number; a value past the scale takes its end's band. */
  function tone(id, x, bands) {
    if (!isNum(x)) return "unknown";
    const s = SCALES[id];
    if (!s) return "ok";
    const b = bands || s;
    const v = clamp(x, s.min, s.max - 1e-9);
    return inBand(v, b.bad) ? "bad" : inBand(v, b.warn) ? "warn" : "ok";
  }

  /** 0..1 along the scale, pinned at its ends. */
  const fraction = (id, x) => {
    const s = SCALES[id];
    return s && isNum(x) ? clamp((x - s.min) / (s.max - s.min), 0, 1) : 0;
  };

  const fmt = (x, d) => x.toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d });

  /**
   * A dial's reading. For G, the game's limit (g_meter.max) replaces the fixed bands while it is
   * on the scale: caution from 80 % of it, alarm at it. A value past the scale pins the needle at
   * the end and reads as over (">12"). While quantum travel is active the game reports G far past
   * anything felt (to 204 at a jump), so G raises no alarm then.
   */
  function dial(id, x, { limit, quantum } = {}) {
    const s = SCALES[id];
    if (!s) return { f: 0, tone: tone(id, x), text: isNum(x) ? String(x) : "--", unit: "", over: false, under: false, bands: { warn: [], bad: [] } };
    const useLimit = id === "ship.g_force" && isNum(limit) && limit > 0 && limit <= s.max;
    const bands = useLimit ? { warn: [[limit * 0.8, limit]], bad: [[limit, s.max]] } : { warn: s.warn, bad: s.bad };
    let t = tone(id, x, bands);
    if (id === "ship.g_force" && quantum && t !== "unknown") t = "ok";
    const over = isNum(x) && x > s.max;
    const under = isNum(x) && x < s.min;
    const text = !isNum(x) ? "--" : over ? `>${fmt(s.max, 0)}` : under ? `<${fmt(s.min, 0)}` : fmt(x, s.d || 0);
    return { f: fraction(id, x), tone: t, text, unit: s.unit, over, under, bands, limit: useLimit ? limit : undefined };
  }

  /** Whether quantum travel is active: the drive's state is known and not OFF. */
  const quantumActive = (stateText) => typeof stateText === "string" && stateText !== "OFF" && /[A-Z]/.test(stateText);

  /**
   * The compass card's angle after `prev`, unwound so the card turns the short way: 359 to 1 is
   * +2, never -358. The first heading is taken as it is.
   */
  function turn(prev, heading) {
    if (!isNum(heading)) return prev;
    if (!isNum(prev)) return heading;
    return prev + ((((heading - prev) % 360) + 540) % 360) - 180;
  }

  /**
   * The dimmed zero before a reading's leading whole number (the RSI look): one before a number
   * under four digits, none before a percentage, and none when the digit is already a lone 0, so
   * a reading of exactly zero is "0.00", never "00.00".
   */
  function leadPad(text) {
    const m = /^(\d+)(.*)$/.exec(String(text));
    return m && !m[2].trim().startsWith("%") && m[1].length < 4 && m[1] !== "0" ? "0" : "";
  }

  /** The altitude's dimmed zero: one before a number under five digits, none at 0 itself. */
  function altPad(metres) {
    const n = isNum(metres) ? Math.round(Math.abs(metres)) : 0;
    return n > 0 && n < 10000 ? "0" : "";
  }

  /**
   * How many digits wide the altitude panel sizes its number: the digits shown with their dimmed
   * zero and sign, a comma as `comma` of a digit (half in a proportional font, whole in a
   * monospaced one), and never under four, so a short reading is drawn big and the size changes
   * only past 1,000 and 10,000 m.
   */
  function altWidth(metres, commas, comma = 0.5) {
    if (!isNum(metres)) return 4;
    const n = Math.round(Math.abs(metres));
    const digits = String(n).length;
    const commaWidth = commas ? Math.floor((digits - 1) / 3) * comma : 0;
    return Math.max(4, digits + commaWidth + altPad(metres).length + (metres < 0 && n > 0 ? 1 : 0));
  }

  // A round lamp's face holds its label and NO DATA from this diameter in px; a smaller face with
  // this much room beside it has its words beside it.
  const ROUND_INSIDE = 56;
  const ROUND_BESIDE = 56;

  /** Where a round lamp in a box of w x h px puts its words: "inside" the face, "beside" it, or the label alone on a "small" face. */
  function roundWords(w, h) {
    const d = Math.min(w, h);
    return d >= ROUND_INSIDE ? "inside" : w - d >= ROUND_BESIDE ? "beside" : "small";
  }

  /** A heading as three digits, 000 to 359. */
  const headingText = (h) => (isNum(h) ? String(((Math.round(h) % 360) + 360) % 360).padStart(3, "0") : "---");

  return { SCALES, setScales, gauged, tone, fraction, dial, quantumActive, turn, headingText, leadPad, altPad, altWidth, roundWords };
});
