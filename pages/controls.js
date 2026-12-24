// The port lock switch and the ATC request buttons' logic, and an action button's label, with no
// page. The game reports neither a port lock state nor traffic control's answer, so these only say
// what was sent: the port light shows the last port command the game took from any page or the
// control bus (the service keeps it until it restarts), in the armed style, and an ATC button shows "request sent"
// for a moment. Nothing here sends anything; dash.html sends on a press or a finished hold.
(function (root, factory) {
  const api = factory();
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.HP_CONTROLS = api;
})(typeof self !== "undefined" ? self : this, function () {
  "use strict";

  // The explicit actions, never the toggle: a toggle's result depends on a state nobody reports.
  const PORTS = {
    lock: { action: "v_lock_all_ports", hold: false, sent: "LOCKED" },
    unlock: { action: "v_unlock_all_ports", hold: true, sent: "UNLOCKED" },
  };

  /** What a port segment sends, and whether it needs the 1.5 s hold first. */
  const portPress = (segment) => {
    const p = PORTS[segment];
    return p ? { action: p.action, hold: p.hold } : null;
  };

  /** The last port command sent, from the service's `ports` push: its word, or undefined before one. */
  function pushedSent(push) {
    const p = Object.values(PORTS).find((x) => push && x.action === push.sent);
    return p ? p.sent : undefined;
  }

  /** The port light: armed (hatched) with the last command sent, or off and empty before one. */
  const portLight = (last) => (last ? { m: "arm", word: last } : { m: "off", word: "" });

  const ATC = {
    v_atc_request: { label: "ATC", name: "ATC request", icon: "atc" },
    v_atc_loading_area_request: { label: "Loading area", name: "Loading area request", icon: "atc-loading" },
    v_toggle_docking_request: { label: "Docking", name: "Docking request", icon: "docking" },
  };
  /** How long an ATC button says "request sent" after the game took the press. */
  const SENT_MS = 1500;
  const showsSent = (sentAt, now) => typeof sentAt === "number" && now - sentAt >= 0 && now - sentAt < SENT_MS;
  /** The words under an ATC button's label: never an answer, which the game does not report. */
  const atcWord = (sent) => (sent ? "REQUEST SENT" : "REQUEST");

  /** An action name made readable, as the service does when it has no game name: "Toggle landing system". */
  function readableAction(name) {
    const words = String(name).replace(/^v_/, "").replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/_/g, " ").toLowerCase().trim();
    return words.charAt(0).toUpperCase() + words.slice(1);
  }

  /** An action button's label: the user's own, else the catalog's default (the game's name), else the name made readable. */
  function actionLabel(userLabel, name, gameActions) {
    if (userLabel) return userLabel;
    const known = (gameActions || []).find((a) => a.name === name);
    return (known && known.label) || readableAction(name);
  }

  /** A game action's row in the Add widget picker: its button's default label, found by that or by the raw action name. */
  function actionPick(action) {
    const text = actionLabel("", action.name, [action]);
    return { text, search: `${text} ${action.name} ${readableAction(action.name)} ${action.category || ""}`.toLowerCase() };
  }

  /** An action map category in a player's words, from the groups files' `categories` (`names`); any other is its id made readable. */
  function categoryName(id, names) {
    if (names && Object.prototype.hasOwnProperty.call(names, id) && typeof names[id] === "string") return names[id];
    const words = String(id || "").replace(/_/g, " ").trim().toLowerCase();
    return words.charAt(0).toUpperCase() + words.slice(1);
  }

  return { PORTS, portPress, pushedSent, portLight, ATC, SENT_MS, showsSent, atcWord, readableAction, actionLabel, actionPick, categoryName };
});
