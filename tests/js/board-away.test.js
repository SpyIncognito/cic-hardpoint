// The contract board's away mark (pages/tabs/board.js, fleet-proto 0.6.1): a row the relay
// stamps `awaySinceMs` says "Owner away since <time>" in Hardpoint's own time format, and the
// mark goes when a later push carries the row without the field.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const SRC = fs.readFileSync(path.join(__dirname, "../../pages/tabs/board.js"), "utf8");
const DASH = fs.readFileSync(path.join(__dirname, "../../pages/dash.html"), "utf8");

/** board.js in a bare window whose Cargo view holds `board`; `when` stands in for fmtWhen. */
function load(board, when) {
  const view = { board };
  const window = { HP_CARGO: { view: () => view } };
  const document = { addEventListener() {} };
  vm.runInNewContext(SRC, { window, document, Date });
  window.HP_BOARD.init({ send() {}, when });
  return { B: window.HP_BOARD, view };
}

const row = (over) => Object.assign({ share: "BBBBBBBBBB", owner: "u-2", handle: "Lark", unit: "Red 2", letter: "B", title: "Waste removal, Crusader", kind: "direct", status: "loading", steps: [], done: false }, over);
const board = (rows) => ({ availability: "ready", ask: true, rows, asks: [], mine: {} });
const AWAY = Date.UTC(2026, 11, 22, 14, 2, 5);

test("a stamped row says the owner is away, in words, with Hardpoint's time", () => {
  const seen = [];
  const { B } = load(board([row({ awaySinceMs: AWAY }), row({ share: "AAAAAAAAAA", letter: "A", handle: "Hauler" })]), (ms) => { seen.push(ms); return "14:02:05 CET"; });
  const html = B.listHtml();
  assert.deepEqual(seen, [AWAY], "formatted by the page's own time function");
  assert.match(html, /<span class="hb-away">Owner away since 14:02:05 CET<\/span>/);
  assert.equal((html.match(/hb-away/g) || []).length, 1, "only the away row");
  assert.match(html, /class="hb-row away"/);
});

test("the mark clears when the field goes", () => {
  const { B, view } = load(board([row({ awaySinceMs: AWAY })]), () => "14:02:05 CET");
  const before = B.key();
  assert.match(B.listHtml(), /Owner away/);
  view.board = board([row()]);
  const html = B.listHtml();
  assert.doesNotMatch(html, /Owner away|hb-away|hb-row away/);
  assert.notEqual(B.key(), before, "the fleet view redraws");
});

test("a new time setting redraws the mark", () => {
  let fmt = "14:02:05 CET";
  const { B } = load(board([row({ awaySinceMs: AWAY })]), () => fmt);
  const before = B.key();
  fmt = "2:02:05 PM CET";
  assert.notEqual(B.key(), before);
  assert.match(B.listHtml(), /Owner away since 2:02:05 PM CET/);
});

test("the dashboard hands the board its time format", () => {
  assert.match(DASH, /HP_BOARD\.init\(\{[^}]*when: fmtWhen/);
});

test("no ask to an away owner; the ask comes back with the owner", () => {
  const { B, view } = load(board([row({ awaySinceMs: AWAY })]), () => "14:02:05 CET");
  const away = B.listHtml();
  assert.doesNotMatch(away, /data-hb="ask"/, "nothing to press");
  assert.match(away, /<button class="hb-btn" disabled title="The owner is away from CIC[^"]*">Ask to share<\/button>/);
  assert.match(away, /<span class="hb-ans" data-st="away">Owner away<\/span>/, "the reason in words");
  view.board = board([row()]);
  const back = B.listHtml();
  assert.match(back, /<button class="hb-btn" data-hb="ask" data-share="BBBBBBBBBB">Ask to share<\/button>/);
  assert.doesNotMatch(back, /disabled|Owner away/);
});

test("an earlier answer still shows while the owner is away", () => {
  const b = board([row({ awaySinceMs: AWAY })]);
  b.mine = { BBBBBBBBBB: "busy" };
  const { B } = load(b, () => "14:02:05 CET");
  const html = B.listHtml();
  assert.match(html, /data-st="busy">Busy, try later/);
  assert.doesNotMatch(html, /data-st="away"/);
  assert.doesNotMatch(html, /data-hb="ask"/);
});

test("a time past what a Date holds, or before 1970, still draws the list, as Owner away", () => {
  const real = (ms) => new Intl.DateTimeFormat("en-GB", { timeStyle: "medium", timeZone: "UTC" }).format(new Date(ms));
  for (const ms of [1e20, -AWAY, -1, Infinity, NaN, "soon"]) {
    const { B } = load(board([row({ awaySinceMs: ms }), row({ share: "AAAAAAAAAA", letter: "A", handle: "Hauler" })]), real);
    let html;
    assert.doesNotThrow(() => { html = B.listHtml(); B.key(); }, String(ms));
    assert.match(html, /<span class="hb-away">Owner away<\/span>/, String(ms));
    assert.match(html, /Hauler/, `${ms}: the other rows draw`);
  }
});
