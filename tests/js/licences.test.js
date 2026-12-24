// Settings > Licences lists every third-party part NOTICE names, with BodyParts3D's own credit word for word.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.join(__dirname, "../..");
const notice = fs.readFileSync(path.join(root, "NOTICE"), "utf8");
const page = fs.readFileSync(path.join(root, "pages/dash.html"), "utf8");
const block = /const LICENCES = \[[\s\S]*?\n    \];/.exec(page)[0];

test("every third-party part in NOTICE is credited in Settings > Licences", () => {
  for (const name of ["gridstack.js", "Barlow Semi Condensed", "BodyParts3D", "@elgato/streamdeck"]) {
    assert.ok(notice.includes(name), `NOTICE no longer names ${name}: update this test and the page`);
    assert.ok(block.includes(name), `Settings > Licences does not name ${name}`);
  }
  const parts = notice.split("Third-party components")[1].split(/\n- /).slice(1);
  assert.equal(parts.length, 4, "NOTICE lists a part the Licences section does not");
});

test("the BodyParts3D credit is the licensor's own wording", () => {
  const credit = "BodyParts3D, \u00a9 The Database Center for Life Science licensed under CC Attribution 4.0 International";
  assert.ok(notice.replace(/\s+/g, " ").includes(credit));
  assert.ok(block.replace(/\\u00a9/g, "\u00a9").includes(credit));
  assert.ok(page.includes("${licencesHtml()}"), "the section is drawn in Settings");
});
