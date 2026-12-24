// Run before `streamdeck pack`, which packs the plugin folder whole: refuses a file in it that is
// not committed (untracked, ignored, or only staged), except the ones `npm run build` writes
// there. Without a git work tree of this project's own it warns and lets the pack go on.
import { spawnSync } from 'node:child_process';
import { realpathSync } from 'node:fs';

const PLUGIN = 'games.spyincognito.hardpoint.fleet.sdPlugin';
// What build.mjs writes into the folder (git ignores them: streamdeck/.gitignore).
const BUILT = [
  'bin/plugin.js',
  'bin/package.json',
  'bin/THIRD_PARTY_LICENSES.txt',
  'imgs/plugin/icon.png',
  'imgs/plugin/icon@2x.png',
].map((f) => `${PLUGIN}/${f}`);

// The project's root is the folder above streamdeck/ (the working folder of `npm run pack`). A
// source tree unpacked inside another git work tree has no git of its own: that one's files are
// not this project's.
const top = spawnSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' });
const ownGit = !top.error && top.status === 0 && realpathSync(top.stdout.trim()) === realpathSync('..');
// --others without --exclude-standard lists ignored files too; --diff-filter=A lists a file new
// in the index only, `git add -f` included.
const git = (args) => spawnSync('git', args, { encoding: 'utf8' });
const listed = ownGit
  ? [git(['ls-files', '--others', '-z', '--', PLUGIN]), git(['diff', '--cached', '--name-only', '-z', '--diff-filter=A', '--', PLUGIN])]
  : [];
const failed = listed.find((r) => r.error || r.status !== 0);
if (!ownGit || failed) {
  const why = !ownGit ? "no git work tree of this project's own" : failed.error ? failed.error.message : (failed.stderr || '').split('\n')[0];
  console.warn(`warning: ${PLUGIN} not checked for files not committed (${why}); it is packed whole`);
} else {
  // diff --cached names paths from the top of the work tree, ls-files from here.
  const strays = [
    ...listed[0].stdout.split('\0'),
    ...listed[1].stdout.split('\0').map((f) => f.replace(/^streamdeck\//, '')),
  ].filter((f) => f && !BUILT.includes(f));
  if (strays.length) {
    console.error(`${PLUGIN} holds files not committed (untracked, ignored, or only staged), and streamdeck pack packs the folder whole. Commit them or move them out:`);
    for (const f of strays) console.error(`  ${f}`);
    process.exit(1);
  }
}
