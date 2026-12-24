"use strict";
// tools/check-docs-only.sh on a scratch repository: a docs-only change passes, a code change fails.
const test = require("node:test");
const assert = require("node:assert");
const { execFileSync, spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const script = path.join(__dirname, "..", "..", "tools", "check-docs-only.sh");

function repo() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "docs-only-"));
  const git = (...args) => execFileSync("git", ["-c", "user.name=Spy Incognito", "-c", "user.email=spy.incognito.games@gmail.com", ...args], { cwd: dir });
  git("init", "-q");
  fs.mkdirSync(path.join(dir, "docs"));
  fs.mkdirSync(path.join(dir, "src"));
  fs.writeFileSync(path.join(dir, "README.md"), "a\n");
  fs.writeFileSync(path.join(dir, "docs", "guide.md"), "a\n");
  fs.writeFileSync(path.join(dir, "src", "main.rs"), "fn main() {}\n");
  for (const d of ["pages/icons", "pages/widgets/images", "tools"]) fs.mkdirSync(path.join(dir, d), { recursive: true });
  fs.writeFileSync(path.join(dir, "tools", "shipped-files.txt"), "# source  destination\nnotes/*.md  notes/\n");
  git("add", "-A");
  git("commit", "-q", "-m", "base");
  const commit = (files) => {
    for (const [f, body] of Object.entries(files)) {
      fs.mkdirSync(path.dirname(path.join(dir, f)), { recursive: true });
      fs.writeFileSync(path.join(dir, f), body);
    }
    git("add", "-A");
    git("commit", "-q", "-m", "change");
  };
  const check = () => spawnSync("bash", [script, "HEAD~1"], { cwd: dir, encoding: "utf8" });
  return { dir, commit, check };
}

test("a docs-only change passes", () => {
  const r = repo();
  r.commit({ "README.md": "b\n", "docs/guide.md": "b\n", "CHANGELOG.md": "new\n" });
  const out = r.check();
  assert.equal(out.status, 0, out.stdout + out.stderr);
  fs.rmSync(r.dir, { recursive: true, force: true });
});

test("a code change fails and names the file", () => {
  const r = repo();
  r.commit({ "docs/guide.md": "b\n", "src/main.rs": "fn main() { }\n" });
  const out = r.check();
  assert.equal(out.status, 1, out.stdout + out.stderr);
  assert.match(out.stdout, /src\/main\.rs/);
  assert.doesNotMatch(out.stdout, /guide\.md/);
  fs.rmSync(r.dir, { recursive: true, force: true });
});

for (const embedded of ["pages/README.md", "pages/icons/README.md", "pages/widgets/images/LICENSE-ASSETS.md", "notes/README.md"]) {
  test(`${embedded} is built into the exe or shipped, so a change to it fails`, () => {
    const r = repo();
    r.commit({ [embedded]: "changed\n" });
    const out = r.check();
    assert.equal(out.status, 1, out.stdout + out.stderr);
    assert.match(out.stdout, new RegExp(embedded.replace(/[.]/g, "\\.")));
    fs.rmSync(r.dir, { recursive: true, force: true });
  });
}
