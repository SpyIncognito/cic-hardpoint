// A widget that reads a crewmate (plan 3d), with no page: the values it draws, the Reads choices
// in the widget pane, and What I send's note beside a ticked value. A crewmate's values come from
// the extras on their card, already drawn through this player's own catalog by the service; any
// other value, or a crewmate not here, is no data.
(function (root, factory) {
  const api = factory();
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.HP_FLEET_READS = api;
})(typeof self !== "undefined" ? self : this, function () {
  "use strict";

  const DASH = "\u2014";
  const noData = (entry) => {
    const out = { ...entry, freshness: "absent", text: DASH, tone: "unknown", lamp: "unknown" };
    delete out.fraction;
    delete out.on;
    return out;
  };

  const member = (fleet, id) => (fleet && id ? fleet.members.find((m) => m.member === id && !m.ship) : undefined);

  /**
   * The values model a widget that reads `id` draws: that member's values, every other one no
   * data, and none of this ship's support: what this ship lacks says nothing of the crewmate's.
   */
  function readsVals(vals, fleet, id) {
    if (!vals) return vals;
    const m = member(fleet, id);
    const values = {};
    for (const [k, v] of Object.entries(vals.values || {})) values[k] = noData(v);
    for (const [k, v] of Object.entries((m && m.values) || {})) values[k] = v;
    return { ...vals, values, support: {} };
  }

  /** A tile's title while it reads a crewmate here: "Pulse · Rook"; their own title otherwise. */
  function readsTitle(title, fleet, id) {
    const m = member(fleet, id);
    return m && !m.me && title ? `${title} \u00b7 ${m.handle}` : title;
  }

  /** The handle of the crewmate a widget reads, while they are here; "" otherwise. */
  function readsHandle(fleet, id) {
    const m = member(fleet, id);
    return m && !m.me ? m.handle : "";
  }

  /** The Reads choices: this player, then every crewmate on a card, and a saved one not here now. */
  function readsChoices(fleet, current) {
    const out = [{ value: "", text: "Me" }];
    const others = fleet ? fleet.members.filter((m) => !m.ship && !m.me) : [];
    for (const m of others) out.push({ value: m.member, text: m.handle });
    if (current && !others.some((m) => m.member === current)) out.push({ value: current, text: "A crewmate not here now" });
    return out;
  }

  /** What I send's note beside a ticked value, or "" when someone here takes it. */
  function extraNote(link, id) {
    if (!link || link.state !== "online") return "";
    // One crewmate on an older Hardpoint must not hide that the others asked for it.
    if ((link.askedExtra || []).includes(id)) return "";
    return link.carriesExtras ? "Nobody here has this one yet" : "This fleet can't show it yet";
  }

  /**
   * Whether a widget in its look can read a crewmate: only one that shows values, a value or a
   * panel whose every slot is one. `slot` is the look's: a panel's look that draws one value slot
   * is that value's. A switch, mode, action or list would draw this player's own under the
   * crewmate's name.
   */
  const offersReads = (slot) => Boolean(slot && (slot.data === "value" || (slot.data === "panel" && slot.slots && Object.values(slot.slots).every((s) => s && s.data === "value"))));

  /** What I send's line on the cap: how many values a card carries beyond the fixed fields. */
  function tickNote(fleet, ticked) {
    const cap = fleet && fleet.limits ? fleet.limits.extras : 0;
    if (!cap) return "";
    return ticked >= cap ? `${ticked} of ${cap} ticked: the most a card carries. Untick one to tick another.` : `Up to ${cap} values; ${ticked} ticked.`;
  }

  /** The load report's line on the values crewmates can send this player. */
  function readyNote(fleet) {
    if (!fleet || !fleet.limits) return "";
    const n = fleet.readyDefined || 0, cap = fleet.limits.extras;
    const base = `Crewmates can send you any value your catalog defines, with no need to mark it shareable: up to ${cap}.`;
    return n > cap ? `${base} Your catalog defines ${n}, so the first ${cap} are asked for (your own values first) and ${n - cap} are not.` : `${base} Your catalog defines ${n}.`;
  }

  /** A member's card had values over the caps, left out: said on their card's detail. */
  function droppedNote(member, fleet) {
    const n = member && member.extraDropped;
    if (!n) return "";
    const cap = fleet && fleet.limits ? fleet.limits.extras : 0;
    return `${n === 1 ? "1 value" : `${n} values`} on this card left out: over the limit of ${cap} values, or too long.`;
  }

  return { readsVals, readsTitle, readsHandle, readsChoices, extraNote, offersReads, tickNote, readyNote, droppedNote };
});
