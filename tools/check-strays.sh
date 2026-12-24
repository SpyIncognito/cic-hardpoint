#!/usr/bin/env bash
# Refuses a build when a folder that ships whole holds a file that is not committed: untracked
# or ignored alike, or new in the index only (`git add -f` included). pages/ is embedded and
# served on the LAN, data/ and the crates' assets/ go into the app. Edits to committed files pass
# here (dev builds); tools/build-release.sh refuses them. Without a git work tree of this project's
# own (git missing, no work tree, or a source tree unpacked inside another one) it warns and lets
# the build go on.
# Usage: tools/check-strays.sh [folder...]   (default: pages data crates/*/assets)
set -uo pipefail

cd "$(dirname "$0")/.." || exit 1
if [ "$#" -eq 0 ]; then
  set -- pages data crates/*/assets
fi
top="$(command -v git >/dev/null 2>&1 && git rev-parse --show-toplevel 2>/dev/null)"
if [ -z "$top" ] || [ "$(cd "$top" && pwd -P)" != "$(pwd -P)" ]; then
  echo "warning: no git work tree of this project's own; $* not checked for files not committed" >&2
  exit 0
fi
# --others without --exclude-standard lists ignored files too.
strays="$(git ls-files --others -- "$@" && git diff --cached --name-only --diff-filter=A -- "$@")" || exit 1
if [ -n "$strays" ]; then
  echo "These files are not committed (untracked, ignored, or only staged), and the folders they are in ship whole. Commit them or move them out:" >&2
  sed 's/^/  /' <<<"$strays" >&2
  exit 1
fi
