// A widget that reads a crewmate (pages/fleet-reads.js, plan 3d): it draws the values on their
// card as this player's catalog defines them, everything else no data, and What I send says when
// a ticked value reaches nobody.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const R = require("../../pages/fleet-reads.js");

const DASH = fs.readFileSync(path.join(__dirname, "../../pages/dash.html"), "utf8");
const own = { values: {
  "my.heartrate": { id: "my.heartrate", label: "Heart rate", freshness: "fresh", text: "64 bpm", unit: "bpm", tone: "info", lamp: "unknown" },
  "my.armed": { id: "my.armed", label: "Armed", freshness: "fresh", text: "NO", on: false, tone: "info", lamp: "off" },
  "ship.hull": { id: "ship.hull", label: "Hull", freshness: "fresh", text: "80%", fraction: 0.8, tone: "ok", lamp: "unknown" },
}, inShip: true };
const rook = { member: "k-rook", handle: "Rook", ship: false, values: {
  "my.heartrate": { id: "my.heartrate", label: "Heart rate", freshness: "fresh", text: "72 bpm", unit: "bpm", tone: "info", lamp: "unknown" },
  "my.armed": { id: "my.armed", label: "Armed", freshness: "fresh", text: "YES", on: true, tone: "info", lamp: "on" },
} };
const fleet = (members) => ({ members: [{ member: "k-me", handle: "Lark", me: true, ship: false }, ...members] });

test("a widget reading a crewmate draws their values, and no data for anything they do not send", () => {
  const v = R.readsVals(own, fleet([rook]), "k-rook");
  assert.equal(v.values["my.heartrate"].text, "72 bpm");
  assert.equal(v.values["my.armed"].lamp, "on");
  assert.deepEqual(
    [v.values["ship.hull"].text, v.values["ship.hull"].tone, v.values["ship.hull"].fraction],
    ["\u2014", "unknown", undefined],
    "this game's own value is never shown as theirs",
  );
  assert.equal(v.inShip, true);
  assert.equal(own.values["ship.hull"].text, "80%", "this player's model is untouched");
});

test("a widget reading a crewmate takes none of this ship's support: never greyed or hidden by it", () => {
  const noShields = { ...own, support: { "ship.shields": { state: "absent", reason: "this ship does not report it" }, shields: { state: "absent", reason: "this ship does not report it" } } };
  const v = R.readsVals(noShields, fleet([rook]), "k-rook");
  assert.deepEqual(v.support, {});
  assert.equal(noShields.support["ship.shields"].state, "absent", "this player's own support is untouched");
  // The page asks no support of a reading widget, in use and in its pane.
  assert.match(DASH, /if \(!s \|\| w\.reads\) return null;/);
  assert.match(DASH, /const canGrey = \(w\) => Boolean\(!w\.reads && /);
});

test("a crewmate who leaves shows no data, and is picked up again on return", () => {
  const gone = R.readsVals(own, fleet([]), "k-rook");
  assert.equal(gone.values["my.heartrate"].text, "\u2014");
  assert.equal(gone.values["my.armed"].lamp, "unknown");
  const stale = R.readsVals(own, fleet([{ ...rook, values: undefined }]), "k-rook");
  assert.equal(stale.values["my.heartrate"].tone, "unknown");
  const back = R.readsVals(own, fleet([rook]), "k-rook");
  assert.equal(back.values["my.heartrate"].text, "72 bpm");
});

test("Reads offers me and each crewmate, and keeps a saved crewmate who is away", () => {
  assert.deepEqual(R.readsChoices(fleet([rook]), undefined), [{ value: "", text: "Me" }, { value: "k-rook", text: "Rook" }]);
  assert.deepEqual(R.readsChoices(null, "k-rook").map((c) => c.value), ["", "k-rook"]);
  assert.deepEqual(R.readsChoices(fleet([{ member: "ship:u1", handle: "Carrack", ship: true }]), undefined).length, 1);
});

test("What I send says when a ticked value reaches nobody, and keeps CIC's own line", () => {
  const link = { state: "online", carriesExtras: true, askedExtra: ["my.heartrate"] };
  assert.equal(R.extraNote(link, "my.heartrate"), "");
  assert.equal(R.extraNote(link, "my.thirst"), "Nobody here has this one yet");
  assert.equal(R.extraNote({ ...link, carriesExtras: false, askedExtra: [] }, "my.heartrate"), "This fleet can't show it yet");
  assert.equal(R.extraNote({ ...link, state: "offline" }, "my.thirst"), "");
});

test("the dashboard loads the script, overlays a reading widget's values and offers Reads", () => {
  assert.match(DASH, /<script nonce="__NONCE__" src="\/fleet-reads.js"><\/script>/);
  assert.match(DASH, /if \(w\.reads\) vals = HP_FLEET_READS\.readsVals\(vals, fleet, w\.reads\);/);
  assert.match(DASH, /<select id="p-reads">/);
  assert.match(DASH, /enabled: \(\) => !editing && !w\.reads && !seatOff\(w\),/, "a crewmate's widget sends no presses, nor a seat's out of the seat");
  assert.doesNotMatch(DASH, /fleetValue|fleetExtraIds|kind: 'fleet'/, "no widget of whatever senders send");
});

test("a tile reading a crewmate says whose in its title; the player's own keeps its title", () => {
  assert.equal(R.readsTitle("Pulse", fleet([rook]), "k-rook"), "Pulse \u00b7 Rook");
  assert.equal(R.readsTitle("Pulse", fleet([rook]), undefined), "Pulse");
  assert.equal(R.readsTitle("Pulse", fleet([]), "k-rook"), "Pulse", "a crewmate not here has no handle to show");
  assert.match(DASH, /drawOne\(w\.reads \? \{ \.\.\.w, label: HP_FLEET_READS\.readsTitle\(titleOf\(w\), fleet, w\.reads\), ownLabel: w\.label, readsHandle: HP_FLEET_READS\.readsHandle\(fleet, w\.reads\) \} : w, item, content\)/);
});

test("someone asking for a value hides the note even when one crewmate's Hardpoint is older", () => {
  const link = { state: "online", carriesExtras: false, askedExtra: ["my.heartrate"] };
  assert.equal(R.extraNote(link, "my.heartrate"), "");
  assert.equal(R.extraNote(link, "my.thirst"), "This fleet can't show it yet");
});

test("Reads is offered only on a widget that shows a value", () => {
  assert.equal(R.offersReads({ data: "value", type: "number" }), true);
  assert.equal(R.offersReads({ data: "state", type: "switch" }), false);
  assert.equal(R.offersReads({ data: "state", type: "mode" }), false);
  assert.equal(R.offersReads({ data: "action", type: "action" }), false);
  assert.equal(R.offersReads({ data: "list", type: "list" }), false);
  assert.equal(R.offersReads(undefined), false);
  const body = { health: { data: "value", type: "number" }, life: { data: "value", type: "state" } };
  assert.equal(R.offersReads({ data: "panel", type: "panel:body", slots: body }), true);
  assert.equal(R.offersReads({ data: "panel", type: "panel:doors", slots: { doors: { data: "value", type: "state" }, locks: { data: "state", type: "switch" } } }), false);
  assert.match(DASH, /\$\{offersReads3\(e, c\) \? readsHtml\(w\) : ''\}/);
  // Format 3: a type with any control that takes an action reads no crewmate (spec 2, Controls).
  assert.match(DASH, /const offersReads3 = \(e, c\) => HP_FLEET_READS\.offersReads\(\(c && c\.slot\) \|\| e\.slot\) && !\(c && \(c\.f3\.controls \|\| \[\]\)\.some\(\(ct\) => \(ct\.states \|\| \[\]\)\.some\(\(st\) => st\.can\)\)\);/);
  // A look of a panel that draws one value slot carries that slot: it reads as a value does.
  assert.equal(R.offersReads({ data: "value", type: "number", of: "ship.shields" }), true);
  assert.match(DASH, /if \(w\.reads && !offersReads3\(e, c\)\) delete w\.reads;/);
});

test("the cap is said in What I send, the load report and a card's detail", () => {
  const fleet = { limits: { extras: 128 }, readyDefined: 140 };
  assert.equal(R.tickNote(fleet, 3), "Up to 128 values; 3 ticked.");
  assert.match(R.tickNote(fleet, 128), /128 of 128 ticked: the most a card carries/);
  assert.match(R.readyNote(fleet), /no need to mark it shareable: up to 128\. Your catalog defines 140, so the first 128 are asked for .* and 12 are not\./);
  assert.match(R.readyNote({ ...fleet, readyDefined: 70 }), /Your catalog defines 70\.$/);
  assert.equal(R.droppedNote({ extraDropped: 3 }, fleet), "3 values on this card left out: over the limit of 128 values, or too long.");
  assert.equal(R.droppedNote({}, fleet), "");
  assert.match(DASH, /HP_FLEET_READS\.tickNote\(fleet, extraOn\.size\)/);
  assert.match(DASH, /<h4>Fleet values<\/h4>/);
  assert.doesNotMatch(DASH, /Shows the values this crewmate shares and your catalog defines/);
});

test("a key look reading a crewmate keeps its title and shows the crewmate on its own line", () => {
  assert.equal(R.readsHandle(fleet([rook]), "k-rook"), "Rook");
  assert.equal(R.readsHandle(fleet([]), "k-rook"), "");
  assert.match(DASH, /keptLayout\(view, keyed \? \{ \.\.\.w, label: w\.ownLabel \} : w, markKept\(content, fault\)\)/);
  assert.match(DASH, /keyed \? \{ \.\.\.lay, reads: w\.readsHandle \} : lay/);
});
