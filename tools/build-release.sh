#!/usr/bin/env bash
# The Windows release exe, with the build machine's paths (the checkout, the cargo registry and
# git checkouts) remapped, so none of them end up in the exe's panic messages.
# Usage: tools/build-release.sh   (writes target/x86_64-pc-windows-msvc/release/hardpoint.exe and
# the shipped/ folder beside it)
# Every exe it makes is built as the public one is; Settings > This build names the commit and time.
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
cd "$root"
# The exe names its commit, so it must be built from exactly that commit.
if [ -n "$(git status --porcelain)" ]; then
  echo "The tree has changes not committed, and the exe would not match the commit it names. Commit or stash them:" >&2
  git status --porcelain | sed 's/^/  /' >&2
  exit 1
fi
# pages/, data/ and the crates' assets/ ship whole: refuse a file in them that is not committed.
tools/check-strays.sh
HARDPOINT_COMMIT="$(git rev-parse --short=7 HEAD)"
export HARDPOINT_COMMIT
# RUSTFLAGS replaces the target's rustflags in .cargo/config.toml, so the static C runtime is
# asked for here too.
export RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$root=/hardpoint --remap-path-prefix=$cargo_home/registry/src=/cargo/registry --remap-path-prefix=$cargo_home/git/checkouts=/cargo/git --remap-path-prefix=$HOME=/build"
cargo xwin build --release --target x86_64-pc-windows-msvc -p sc-app
exe=target/x86_64-pc-windows-msvc/release/hardpoint.exe
grep -qa "hardpoint-commit:$HARDPOINT_COMMIT" "$exe" || { echo "build id $HARDPOINT_COMMIT not found in $exe" >&2; exit 1; }
# The shipped catalog and widget files sit beside the exe; the exe falls back to its own copies.
tools/ship-files.sh "$(dirname "$exe")"
echo "$exe $HARDPOINT_COMMIT $(stat -c %s "$exe") bytes, sha256 $(sha256sum "$exe" | cut -d' ' -f1)"
