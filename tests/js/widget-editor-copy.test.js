// A copy's first save can fail after the service has already made the copy unchanged; the
// editor's line must say so beside the errors. saveCopy is lifted out of dash.html as it is.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const W = require("../../pages/widget-editor.js");

const src = fs.readFileSync(path.join(__dirname, "../../pages/dash.html"), "utf8");
const take = (re) => { const m = re.exec(src); assert.ok(m, String(re)); return m[0]; };

/** dash.html's saveCopy, with a stand-in for the service's widget routes. */
function saveCopyWith(answers) {
  const code = take(/      let copiedAs = null, copyUnchanged = false;\n[\s\S]*?\n      };\n/);
  const calls = [];
  const widgetApi = async (method, p, body) => { calls.push(p); return answers[p.includes("duplicate") ? "dup" : "save"].shift(); };
  return { save: new Function("widgetApi", "from", `${code} return saveCopy;`)(widgetApi, "pulse"), calls };
}

test("a copy made but not saved into says so, beside the errors", async () => {
  const errors = [{ key: "layers[0].x", reason: "unknown name" }];
  const { save, calls } = saveCopyWith({ dup: [{ ok: true }], save: [{ ok: false, errors }, { ok: false, errors }, { ok: true }, { ok: false, errors }] });
  const text = JSON.stringify({ id: "pulse-copy" });
  const first = await save(text);
  assert.equal(first.copied, "pulse-copy");
  const msg = W.saveMessage(first);
  assert.match(msg, /The copy "pulse-copy" was made, but without your changes\. Not saved: /);
  assert.match(msg, /layers\[0\]\.x: unknown name/);
  // Still unchanged on a second failed try; the duplicate is not asked again.
  assert.equal((await save(text)).copied, "pulse-copy");
  assert.equal(calls.filter((c) => c.includes("duplicate")).length, 1);
  assert.equal(W.saveMessage(await save(text)), "Saved. The service checked it as a file on disk.");
  // Once your changes are in the copy, a later failure is a plain failed save.
  const later = await save(text);
  assert.equal(later.copied, undefined);
  assert.equal(W.saveMessage(later), "Not saved: layers[0].x: unknown name");
});

test("a failed duplicate, or a plain save, reads as not saved", () => {
  assert.equal(W.saveMessage({ ok: false, message: "the service answered 409" }), "Not saved: the service answered 409");
  assert.equal(W.saveMessage(null), "Not saved: the service refused it");
  assert.equal(W.saveMessage({ ok: false, copied: "x" }), 'The copy "x" was made, but without your changes. Not saved: the service refused it');
});
