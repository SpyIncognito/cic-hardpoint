// A companion shows the game PC's board, but the editor and picture routes are this PC's own
// service: so a companion offers no editing, says where to edit, and a picture that did not
// come gives its reason on the tile. The functions are lifted out of dash.html as they are.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const src = fs.readFileSync(path.join(__dirname, "../../pages/dash.html"), "utf8");
const take = (re) => { const m = re.exec(src); assert.ok(m, String(re)); return m[0]; };

function companionFlag(relay) {
  return new Function("relay", `${take(/    function onCompanion\(\) \{[^\n]*\n/)} return onCompanion;`)(relay);
}

function editParts(companion, source = "player", noFiles = false) {
  const code = take(/    const ON_GAME_PC_NOTE = [\s\S]*?\n    function fileToolsHtml\(\) \{[\s\S]*?\n    }\n/);
  return new Function("onCompanion", "fileInfoOf", "HP_WIDGETS", "NO_FILES", `${code} return { fileEditHtml, fileToolsHtml };`)(() => companion, () => ({ source }), {}, noFiles);
}

test("the page knows a companion by the relay status it already reads, linked or waiting", () => {
  assert.equal(companionFlag(null)(), false);
  assert.equal(companionFlag({ mode: "off" })(), false);
  assert.equal(companionFlag({ mode: "relay" })(), false);
  assert.equal(companionFlag({ mode: "companion" })(), true);
  assert.equal(companionFlag({ mode: "companion", via: "Game PC" })(), true);
  // canHost reads the same flag, not a second way of telling.
  assert.match(src, /const canHost = \(\) => [^\n]*!onCompanion\(\);/);
});

test("on a companion the edit buttons and Reload give way to one note", () => {
  const game = editParts(false);
  assert.match(game.fileEditHtml("x"), /id="p-wedit"[^>]*>Duplicate and edit</);
  assert.match(game.fileEditHtml("x"), /id="p-wedit-own"[^>]*>Edit file</);
  assert.doesNotMatch(editParts(false, "built-in").fileEditHtml("x"), /Edit file/);
  assert.match(game.fileToolsHtml(), /id="wff-reload"[^>]*>Reload files</);
  const comp = editParts(true);
  for (const html of [comp.fileEditHtml("x"), comp.fileToolsHtml()]) {
    assert.equal(html, '<p class="note">Edit widgets on the game PC.</p>');
  }
});

/** The page's picture loader, with a stand-in fetch, DOM and draw. */
function pictureParts({ companion, fetch, source = "player" }) {
  const code = take(/    const pictures = new Map\(\);[\s\S]*?\n    function pictureNote\(miss\) \{[\s\S]*?\n    }\n/);
  const draws = { n: 0 };
  const document = { createElement: () => ({ className: "", textContent: "", title: "" }) };
  const URL = { createObjectURL: () => "blob:x", revokeObjectURL() {} };
  const parts = new Function("onCompanion", "fileInfoOf", "fetch", "TOKEN", "drawAll", "document", "URL",
    `${code} return { pictureHost, pictureNote, pictures, next() { picturesEpoch++; } };`)(() => companion, () => ({ source }), fetch, "t", () => draws.n++, document, URL);
  return { ...parts, draws };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

test("a companion fetches no picture from its own service and says the picture is on the game PC", async () => {
  let asked = 0;
  const P = pictureParts({ companion: true, fetch: async () => { asked++; return { ok: true, blob: async () => ({}) }; } });
  const host = P.pictureHost("mask-demo");
  assert.equal(host.image("m", "mask.png"), null);
  await settle();
  assert.equal(asked, 0);
  const miss = host.failed();
  assert.deepEqual(miss, { file: "mask.png", why: "on the game PC" });
  const note = P.pictureNote(miss);
  assert.equal(note.className, "wff-pic");
  assert.equal(note.textContent, "Picture on the game PC");
  assert.match(note.title, /mask\.png/);
});

test("a companion fetches a built-in widget's pictures from its own service, the same exe's copy", async () => {
  const asked = [];
  const P = pictureParts({ companion: true, source: "built-in", fetch: async (url) => { asked.push(url); return { ok: true, blob: async () => ({}) }; } });
  const host = P.pictureHost("body-xray");
  assert.equal(host.image("m", "body.png"), null);
  await settle();
  assert.deepEqual(asked, ["/api/widgets/body-xray/images/body.png"]);
  assert.equal(host.failed(), null);
  assert.equal(host.image("m", "body.png"), "blob:x");
});

test("a picture that fails to load anywhere gives its reason, and the tile is drawn again", async () => {
  for (const [answer, why] of [[{ ok: false, status: 404 }, "not found"], [{ ok: false, status: 401 }, "the service answered 401"], [null, "the service did not answer"]]) {
    const P = pictureParts({ companion: false, fetch: async () => { if (!answer) throw new Error("down"); return answer; } });
    const host = P.pictureHost("w");
    host.image("m", "a.png");
    assert.equal(host.failed(), null, "no reason before the answer");
    await settle();
    assert.deepEqual(host.failed(), { file: "a.png", why });
    assert.equal(P.draws.n, 1);
    assert.equal(P.pictureNote(host.failed()).textContent, `No picture: ${why}`);
  }
  const P = pictureParts({ companion: false, fetch: async () => ({ ok: true, blob: async () => ({}) }) });
  const host = P.pictureHost("w");
  host.image("m", "a.png");
  await settle();
  assert.equal(host.failed(), null);
  assert.equal(host.image("m", "a.png"), "blob:x");
});

test("a new widgets model fetches pictures again, so a reloaded folder's pictures show", async () => {
  let asked = 0;
  const P = pictureParts({ companion: false, fetch: async () => { asked++; return { ok: true, blob: async () => ({}) }; } });
  P.pictureHost("w").image("m", "a.png");
  P.pictureHost("w").image("m", "a.png");
  assert.equal(asked, 1);
  P.next();
  P.pictureHost("w").image("m", "a.png");
  assert.equal(asked, 2);
  assert.match(take(/    function onWidgets\(model, then\) \{[\s\S]*?\n    }\n/), /picturesEpoch\+\+/);
});

test("Reload asks the service, redraws from the new model and says what it read; the report opens only on a problem", () => {
  // The format 3 report comes with the widgets (widgets3.get), so the notice waits for it.
  assert.match(src, /send\(\{ type: 'widgets\.reload' \}, \(model, err\) => \{[\s\S]*?onWidgets\(model, \(\) => \{/);
  assert.match(src, /if \(reloadProblems\(model\)\) \{ notice\(reloadText\(model\), 'bad'\); openLoadReport\(\); \}\n\s*else notice\(reloadText\(model\), 'ok'\);/);
  const parts = `${take(/    const report3 = [^\n]*\n/)}${take(/    const refused3 = [^\n]*\n/)}${take(/    const reloadProblems = [^\n]*\n/)}${take(/    function reloadText\(model\) \{[\s\S]*?\n    }\n/)}`;
  const countOf = (n, one, many) => `${n} ${n === 1 ? one : many}`;
  const f3 = { report: [] };
  const reportLine3 = (f) => ({ file: f.file, key: f.type || "", reason: f.reason });
  const { reloadText, reloadProblems } = new Function("countOf", "W3", "reportLine3", `${parts} return { reloadText, reloadProblems };`)(countOf, { f3 }, reportLine3);
  assert.equal(reloadText({ widgets: [{}, {}], errors: [], filesRead: 61 }), "Reloaded 61 files");
  assert.equal(reloadProblems({ widgets: [], errors: [], fallbacks: [] }), 0);
  const refused = { widgets: [{}], filesRead: 9, errors: [{ file: "bad/widget.json", reason: "not JSON" }, { file: "c/widget.json" }], fallbacks: [{ file: "shipped/x.json", reason: "r" }] };
  assert.equal(reloadText(refused), "Reloaded 9 files; 2 refused, 1 not used, first bad/widget.json: not JSON");
  assert.equal(reloadProblems(refused), 3);
  // A format 3 refusal counts as one, a note does not.
  f3.report.push({ level: "refused", file: "types.json", type: "my-readout", reason: "draws nothing" }, { level: "note", file: "types.json", reason: "n" });
  assert.equal(reloadText({ widgets: [{}], filesRead: 2, errors: [] }), "Reloaded 2 files; 1 refused, first types.json: draws nothing");
});

test("?nofile=1 also keeps the editor shut, since its preview runs the file", () => {
  const off = editParts(false, "player", true).fileEditHtml("x");
  assert.doesNotMatch(off, /p-wedit/);
  assert.match(off, /File widgets are off for this visit/);
  assert.match(take(/    async function openWidgetEditor\(w, copy\) \{\n[^\n]*\n/), /NO_FILES/);
});

test("REFUSED carries the service's reason: in the tooltip always, on the plate when it fits", async () => {
  const code = take(/    function refusedSays\(view, why\) \{[\s\S]*?\n    }\n[\s\S]*?    function refusedWhy\(view\) \{[\s\S]*?\n    }\n/);
  const frames = [];
  const { refusedSays, refusedWhy } = new Function("requestAnimationFrame", `${code} return { refusedSays, refusedWhy };`)((fn) => frames.push(fn));
  const run = () => { while (frames.length) frames.shift()(); };
  const mk = (room) => {
    const plate = { dataset: {}, title: "", hidden: true, textContent: "REFUSED", get scrollWidth() { return this.textContent.length * 6; }, clientWidth: room };
    return { plate, view: { el: { querySelector: () => plate } } };
  };
  const wide = mk(400);
  refusedSays(wide.view, "not in this game version");
  assert.equal(wide.plate.title, "Refused: not in this game version");
  assert.equal(refusedWhy(wide.view), "", "no reason while the plate is hidden");
  wide.plate.hidden = false;
  run();
  assert.equal(wide.plate.textContent, "REFUSED: not in this game version");
  assert.equal(refusedWhy(wide.view), "not in this game version");
  const narrow = mk(60);
  refusedSays(narrow.view, "not in this game version");
  narrow.plate.hidden = false;
  run();
  assert.equal(narrow.plate.textContent, "REFUSED");
  assert.equal(narrow.plate.title, "Refused: not in this game version");
  assert.match(src, /describe: \(pressId\) => \{[\s\S]*?refusedWhy\(view\)[\s\S]*?Refused: \$\{why\}/);
});
