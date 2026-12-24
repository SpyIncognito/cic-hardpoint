// The contract board on CIC, as Hardpoint shows it (design 2026-12-20-contract-board-design.md):
// the owner's quiet ask lines (Cargo tab and fleet view) and the compact "Contracts on CIC" list
// with "Ask to share" (fleet view). The data is the `board` part of the `cargo` push. Nothing
// here makes a sound or a toast, and nothing shares in the game: the in-game share is the only
// way a contract moves.
// The consent words of design section 6, in the Cargo tab's dialog and in What I send.
window.HP_BOARD_TEXT = {
  CONSENT: "Share to CIC sends this contract to everyone in the event on CIC: its title (the game's own, which may name places or cargo), the ship it is planned on, the contract giver when known, every step's commodity, amount, pickup and drop place, and state, and whether you are in quantum travel. Others in the event can then ask you to share it in game. An admin or the admiral can remove it from the board. The event's relay can read it. Your grid, box layout and route stay with your crew. Stop sharing removes it from the board.",
  TICK: "Include my location and heading on my shared contracts",
  TICK_LINE: "Everyone in the event sees where you are and your quantum destination, until you untick it or stop sharing.",
};

const HP_BOARD = (() => {
  "use strict";
  let api = null;
  let how = null; // the asker an owner just said Share to: { from, letter, title }
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const board = () => {
    const v = window.HP_CARGO && window.HP_CARGO.view();
    return (v && v.board) || null;
  };

  const STATUS = { traveling: "Traveling", delivering: "Delivering", loading: "Loading", todo: "To do", done: "Done" };
  // The asker's answers, worded as design section 5 has them.
  const ANSWER = {
    asked: "Asked",
    share: "Sharing now: accept it in game",
    notNow: "Not now",
    noAnswer: "No answer",
    notTaking: "Not taking asks",
    busy: "Busy, try later",
  };
  const ANSWER_NOTE = { notNow: "ask again in 10 min" };

  /** The owner's ask lines: who asks for which of their shared contracts, with three answers. */
  function asksHtml(only) {
    const b = board();
    if (!b) return "";
    const lines = (b.asks || []).filter((a) => !only || a.entry === only).map((a) => `<div class="hb-ask" data-ask="${esc(a.id)}">
        <span class="hb-who"><b>${esc(a.from || "Someone")}</b> asks you to share <b>${esc(a.letter)} · ${esc(a.title)}</b>.</span>
        <span class="acts"><button class="hb-btn pri" data-hb="reply" data-id="${esc(a.id)}" data-answer="share" data-from="${esc(a.from || "them")}" data-letter="${esc(a.letter)}" data-title="${esc(a.title)}">Share</button><button class="hb-btn" data-hb="reply" data-id="${esc(a.id)}" data-answer="notNow">Not now</button><button class="hb-btn" data-hb="reply" data-id="${esc(a.id)}" data-answer="mute" title="No more asks for the rest of this event">Mute asks</button></span></div>`).join("");
    const shown = how
      ? `<div class="hb-ask hb-how"><span class="hb-who">To share <b>${esc(how.letter)} · ${esc(how.title)}</b> with <b>${esc(how.from)}</b>: open the contract in the mobiGlas, press <b>Share</b> and pick ${esc(how.from)}. Hardpoint cannot share for you.</span><span class="acts"><button class="hb-btn" data-hb="howok">OK</button></span></div>`
      : "";
    return lines + shown;
  }

  const delivered = (r) => (r.steps || []).filter((s) => s.state === "delivered").length;

  function whereHtml(r) {
    const l = r.location;
    if (!l) return '<span class="hb-off">not shared</span>';
    if (!l.place && !l.heading) return '<span class="hb-off">not known</span>';
    const eta = l.arrivesAtMs ? Math.max(0, Math.round((l.arrivesAtMs - Date.now()) / 60000)) : null;
    return `${l.place ? `<span class="hb-place">${esc(l.place)}</span>` : ""}${l.heading ? `<span class="hb-qt">→ ${esc(l.heading)}${eta != null ? ` · ${eta < 1 ? "under a minute" : `${eta} min`}` : ""}</span>` : ""}`;
  }

  /** "Owner away since 14:02:05 CET" while the relay says the owner's link is down (section 4.13),
   * in the time zone and clock of Settings > Time; empty once the field goes. */
  // The relay's stamp is a time since 1970: anything else, or one a Date cannot hold (the
  // formatter throws on those), is shown without its time rather than stopping the list.
  function awayText(r) {
    if (r.awaySinceMs == null) return "";
    const ms = r.awaySinceMs;
    if (!(api && api.when) || typeof ms !== "number" || !Number.isFinite(ms) || ms < 0) return "Owner away";
    let when;
    try { when = api.when(ms); } catch { return "Owner away"; }
    return typeof when === "string" && when ? `Owner away since ${when}` : "Owner away";
  }

  function askCell(b, r) {
    if (r.mine) return '<span class="hb-off">yours</span>';
    if (r.done) return "";
    if (!b.ask) return "";
    const st = (b.mine || {})[r.share];
    const word = st ? ANSWER[st] : null;
    const again = !st || st === "noAnswer" || st === "share" || st === "busy";
    const note = ANSWER_NOTE[st] ? ` <small>(${ANSWER_NOTE[st]})</small>` : "";
    // An ask to an away owner is only answered "busy" (section 4.13): offered again when they are back.
    const away = r.awaySinceMs != null;
    const button = !(again && st !== "share") ? ""
      : away ? '<button class="hb-btn" disabled title="The owner is away from CIC: an ask would only get Busy, try later">Ask to share</button>'
        : `<button class="hb-btn" data-hb="ask" data-share="${esc(r.share)}">Ask to share</button>`;
    const why = away && button && !word ? '<span class="hb-ans" data-st="away">Owner away</span>' : "";
    return `${word ? `<span class="hb-ans" data-st="${esc(st)}">${esc(word)}${note}</span>` : ""}${why}${button}`;
  }

  /** "Contracts on CIC": one line per row; a phone gets cards. Empty while not on such a CIC. */
  function listHtml() {
    const b = board();
    if (!b || b.availability !== "ready") return "";
    const rows = (b.rows || []).slice().sort((x, y) => Number(Boolean(x.done)) - Number(Boolean(y.done)) || String(x.handle || "").localeCompare(String(y.handle || "")));
    const body = rows.length ? rows.map((r) => { const away = awayText(r); return `<li class="hb-row${r.done ? " done" : ""}${away ? " away" : ""}">
        <span class="hb-l">${esc(r.letter)}</span>
        <span class="hb-t"><b>${esc(r.title)}</b><small>${r.mine ? "you" : esc(r.handle || "a member")}${r.unit ? ` · ${esc(r.unit)}` : ""}</small>${away ? `<span class="hb-away">${esc(away)}</span>` : ""}</span>
        <span class="hb-n" title="steps delivered">${delivered(r)} of ${(r.steps || []).length}</span>
        <span class="hb-s" data-st="${esc(r.status)}">${esc(STATUS[r.status] || r.status)}</span>
        <span class="hb-w">${whereHtml(r)}</span>
        <span class="hb-a">${askCell(b, r)}</span></li>`; }).join("")
      : '<li class="hb-none">No contracts on the board yet. Share one from the Cargo tab.</li>';
    return `<section class="hb-list" aria-label="Contracts on CIC"><h3>Contracts on CIC <small>${rows.length}</small></h3>${asksHtml()}<ul>${body}</ul></section>`;
  }

  /** What the fleet view's redraw key needs to know of the board. */
  function key() {
    const b = board();
    if (!b) return "";
    // The away words too: a new time zone or clock in Settings changes them, not the rows.
    return JSON.stringify([b.availability, b.ask, b.rows, b.asks, b.mine, how, Math.floor(Date.now() / 60000), (b.rows || []).map(awayText)]);
  }

  function onClick(e) {
    const el = e.target.closest("[data-hb]");
    if (!el || !api) return;
    const d = el.dataset;
    const changed = () => { if (api.changed) api.changed(); };
    if (d.hb === "ask") {
      el.disabled = true;
      api.send({ type: "fleet.ask", share: d.share }, (r) => {
        if (r && r.problems && r.problems.length && api.notice) api.notice(r.problems[0]);
        changed();
      });
    } else if (d.hb === "reply") {
      if (d.answer === "share") how = { from: d.from, letter: d.letter, title: d.title };
      api.send({ type: "fleet.askReply", ask: d.id, answer: d.answer }, changed);
      changed();
    } else if (d.hb === "howok") {
      how = null;
      changed();
    }
  }

  return {
    init(a) {
      api = a;
      document.addEventListener("click", onClick);
    },
    ...window.HP_BOARD_TEXT,
    tickOn: () => { const b = board(); return !b || b.location !== false; },
    asksHtml,
    listHtml,
    awayText,
    key,
  };
})();
window.HP_BOARD = HP_BOARD;
