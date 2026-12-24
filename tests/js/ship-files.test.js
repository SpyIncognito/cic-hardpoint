"use strict";
// tools/ship-files.sh on a scratch repository whose list file has Windows line ends.
const test = require("node:test");
const assert = require("node:assert");
const { execFileSync, spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const script = path.join(__dirname, "..", "..", "tools", "ship-files.sh");

function walk(dir, base = dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const p = path.join(dir, e.name);
    return e.isDirectory() ? walk(p, base) : [path.relative(base, p).split(path.sep).join("/")];
  });
}

test("a list file with CRLF line ends ships the same files, with no CR in any name", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ship-files-"));
  const git = (...args) => execFileSync("git", ["-c", "user.name=Spy Incognito", "-c", "user.email=spy.incognito.games@gmail.com", ...args], { cwd: dir });
  git("init", "-q");
  fs.mkdirSync(path.join(dir, "tools"));
  fs.mkdirSync(path.join(dir, "data", "retire"), { recursive: true });
  fs.writeFileSync(path.join(dir, "data", "values.json"), "{}");
  fs.writeFileSync(path.join(dir, "data", "retire", "retire-body.json"), "[]");
  const list = ["# source  destination", "data/values.json  catalog/values.json", "data/retire/*.json  retire/", ""];
  fs.writeFileSync(path.join(dir, "tools", "shipped-files.txt"), list.join("\n"));
  git("add", "-A");
  git("commit", "-q", "-m", "base");
  // As a Windows checkout writes it.
  fs.writeFileSync(path.join(dir, "tools", "shipped-files.txt"), list.join("\r\n"));
  const out = spawnSync("bash", [script, path.join(dir, "dist")], { cwd: dir, encoding: "utf8" });
  assert.equal(out.status, 0, out.stdout + out.stderr);
  const shipped = walk(path.join(dir, "dist", "shipped")).sort();
  assert.deepEqual(shipped, ["catalog/values.json", "retire/retire-body.json"]);
  fs.rmSync(dir, { recursive: true, force: true });
});
