// The build guard (tools/check-strays.sh for the release build, streamdeck/tools/check-strays.mjs
// before `streamdeck pack`): a file git does not track, untracked or ignored, in a folder that
// ships whole stops the build; a clean tree passes; the plugin build's own outputs pass.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { spawnSync } = require("node:child_process");

const ROOT = path.join(__dirname, "../..");
const PLUGIN = "games.spyincognito.hardpoint.fleet.sdPlugin";
const re = (s) => new RegExp(`  ${s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\n`);

/** A git work tree with the shipped folders, each holding one tracked file. */
function repo() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hp-strays-"));
  const put = (f, text = "x") => { fs.mkdirSync(path.dirname(path.join(dir, f)), { recursive: true }); fs.writeFileSync(path.join(dir, f), text); };
  put("tools/check-strays.sh", fs.readFileSync(path.join(ROOT, "tools/check-strays.sh")));
  for (const f of ["pages/dash.html", "data/places.json", "crates/sc-app/assets/icon.png", `streamdeck/${PLUGIN}/manifest.json`]) put(f);
  put("streamdeck/.gitignore", fs.readFileSync(path.join(ROOT, "streamdeck/.gitignore")));
  put(".gitignore", "*.bak\n");
  spawnSync("git", ["init", "-q"], { cwd: dir });
  spawnSync("git", ["add", "."], { cwd: dir });
  spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"], { cwd: dir });
  return { dir, put, rm: (f) => fs.rmSync(path.join(dir, f)), git: (...a) => spawnSync("git", a, { cwd: dir }) };
}
const release = (dir) => spawnSync("bash", ["tools/check-strays.sh"], { cwd: dir, encoding: "utf8" });
const pack = (dir) => spawnSync(process.execPath, [path.join(ROOT, "streamdeck/tools/check-strays.mjs")], { cwd: path.join(dir, "streamdeck"), encoding: "utf8" });

test("the release build refuses a stray in pages, data or assets, ignored or not", (t) => {
  const r = repo();
  t.after(() => fs.rmSync(r.dir, { recursive: true, force: true }));
  assert.equal(release(r.dir).status, 0, "a clean tree passes");
  for (const f of ["pages/tabs/notes.txt", "data/places.json.bak", "crates/sc-app/assets/draft.svg"]) {
    r.put(f);
    const out = release(r.dir);
    assert.equal(out.status, 1, f);
    assert.match(out.stderr, re(f));
    r.rm(f);
  }
  r.put("scratch.txt");
  assert.equal(release(r.dir).status, 0, "outside the shipped folders is not its business");
});

test("the plugin pack allows the build's outputs and refuses strays", (t) => {
  const r = repo();
  t.after(() => fs.rmSync(r.dir, { recursive: true, force: true }));
  assert.equal(pack(r.dir).status, 0, "a clean tree passes");
  for (const f of ["bin/plugin.js", "bin/package.json", "bin/THIRD_PARTY_LICENSES.txt", "imgs/plugin/icon.png", "imgs/plugin/icon@2x.png"]) r.put(`streamdeck/${PLUGIN}/${f}`);
  assert.equal(pack(r.dir).status, 0, "after npm run build");
  for (const f of ["bin/plugin.js.map", "logs/plugin.log", "ui/notes.txt"]) {
    r.put(`streamdeck/${PLUGIN}/${f}`);
    const out = pack(r.dir);
    assert.equal(out.status, 1, f);
    assert.match(out.stderr, re(`${PLUGIN}/${f}`));
    r.rm(`streamdeck/${PLUGIN}/${f}`);
  }
});

test("both refuse a file staged but not committed, even one added with -f", (t) => {
  const r = repo();
  t.after(() => fs.rmSync(r.dir, { recursive: true, force: true }));
  r.put("pages/draft.html.bak");
  r.git("add", "-f", "pages/draft.html.bak");
  const a = release(r.dir);
  assert.equal(a.status, 1);
  assert.match(a.stderr, re("pages/draft.html.bak"));
  const f = `streamdeck/${PLUGIN}/ui/draft.html`;
  r.put(f);
  r.git("add", "-f", f);
  const b = pack(r.dir);
  assert.equal(b.status, 1);
  assert.match(b.stderr, re(`${PLUGIN}/ui/draft.html`));
  r.put("pages/dash.html", "edited");
  r.put(`streamdeck/${PLUGIN}/manifest.json`, "edited");
  r.git("rm", "-q", "--cached", "pages/draft.html.bak", f);
  r.rm("pages/draft.html.bak");
  r.rm(f);
  r.git("add", "pages/dash.html");
  assert.equal(release(r.dir).status, 0, "an edit to a committed file is allowed");
  assert.equal(pack(r.dir).status, 0, "an edit to a committed file is allowed");
});

test("a source tree inside another git work tree is not checked: both warn and go on", (t) => {
  const outer = fs.mkdtempSync(path.join(os.tmpdir(), "hp-strays-outer-"));
  t.after(() => fs.rmSync(outer, { recursive: true, force: true }));
  spawnSync("git", ["init", "-q"], { cwd: outer });
  const dir = path.join(outer, "unpacked/hardpoint");
  fs.mkdirSync(path.join(dir, "tools"), { recursive: true });
  fs.mkdirSync(path.join(dir, `streamdeck/${PLUGIN}`), { recursive: true });
  fs.mkdirSync(path.join(dir, "pages"));
  fs.writeFileSync(path.join(dir, "pages/dash.html"), "x");
  fs.writeFileSync(path.join(dir, `streamdeck/${PLUGIN}/manifest.json`), "x");
  fs.copyFileSync(path.join(ROOT, "tools/check-strays.sh"), path.join(dir, "tools/check-strays.sh"));
  const a = release(dir);
  assert.equal(a.status, 0, a.stderr);
  assert.match(a.stderr, /warning: .*not checked/);
  const b = pack(dir);
  assert.equal(b.status, 0, b.stderr);
  assert.match(b.stderr, /warning: .* not checked/);
});

test("the release build refuses any change not committed, so the exe matches its commit", (t) => {
  const r = repo();
  t.after(() => fs.rmSync(r.dir, { recursive: true, force: true }));
  r.put("tools/build-release.sh", fs.readFileSync(path.join(ROOT, "tools/build-release.sh")));
  r.git("add", "tools/build-release.sh");
  r.git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "release");
  // A cargo that only says it ran: the refusal must come before any build.
  r.put("bin/cargo", "#!/bin/sh\necho cargo ran\n");
  fs.chmodSync(path.join(r.dir, "bin/cargo"), 0o755);
  r.put(".git/info/exclude", "bin/\n");
  const env = { ...process.env, PATH: `${path.join(r.dir, "bin")}:${process.env.PATH}` };
  const run = () => spawnSync("bash", ["tools/build-release.sh"], { cwd: r.dir, encoding: "utf8", env });
  for (const change of [() => r.put("crates/sc-app/src/main.rs", "fn main() {}"), () => r.put("data/places.json", "edited")]) {
    change();
    const out = run();
    assert.equal(out.status, 1, out.stdout + out.stderr);
    assert.match(out.stderr, /not committed/);
    assert.doesNotMatch(out.stdout, /cargo ran/);
    r.git("checkout", "-q", "--", ".");
    r.git("clean", "-qfd", "crates/sc-app/src");
  }
});

test("without git both warn and go on", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hp-strays-nogit-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(path.join(dir, "tools"));
  fs.mkdirSync(path.join(dir, "streamdeck"));
  fs.copyFileSync(path.join(ROOT, "tools/check-strays.sh"), path.join(dir, "tools/check-strays.sh"));
  const a = release(dir);
  assert.equal(a.status, 0);
  assert.match(a.stderr, /warning: no git work tree/);
  const b = pack(dir);
  assert.equal(b.status, 0);
  assert.match(b.stderr, /warning: .* not checked/);
});

test("the build scripts run the guard", () => {
  assert.match(fs.readFileSync(path.join(ROOT, "tools/build-release.sh"), "utf8"), /^tools\/check-strays\.sh$/m);
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "streamdeck/package.json"), "utf8"));
  assert.match(pkg.scripts.pack, /npm run build && node tools\/check-strays\.mjs && streamdeck pack/);
});
