#!/usr/bin/env bash
# Acceptance of the format 3 conversion: dumps the last format 2 build (BASE) and this tree (format 3) the
# same way and lists every difference (compare.py). Usage:
#   CARGO_TARGET_DIR=<target> [LOCK=/tmp/x.lock] BASE=<format 2 commit> tools/acceptance-format3/run.sh <out dir>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
out=${1:?give the folder the dumps and differences go to}
base=${BASE:?set BASE to the last format 2 commit}
lock=${LOCK:-/tmp/hardpoint-cargo.lock}
: "${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR}"
mkdir -p "$out"
# The old tree builds in a target of its own: two trees of one workspace share artifact names.
cargo_run() { # <tree> <target> <example source> <dump file>
  local tree=$1 target=$2 src=$3 dump=$4 name=f3_acceptance_dump
  cp "$src" "$tree/crates/sc-service/examples/$name.rs"
  ( cd "$tree" && env CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR="$target" flock -o "$lock" bash -c \
      "cargo build -q -p sc-service --example $name && cp $target/debug/examples/$name $out/$name.bin" )
  rm -f "$tree/crates/sc-service/examples/$name.rs"
  ( cd "$tree" && "$out/$name.bin" > "$dump" )
  rm -f "$out/$name.bin"
}
old=$(mktemp -d)
trap 'git -C "$repo" worktree remove --force "$old/tree" >/dev/null 2>&1 || true; rm -rf "$old"' EXIT
git -C "$repo" worktree add -q --detach "$old/tree" "$base"
cargo_run "$old/tree" "$CARGO_TARGET_DIR/acceptance-base" "$here/old_dump.rs" "$out/old.json"
cargo_run "$repo" "$CARGO_TARGET_DIR" "$here/new_dump.rs" "$out/new.json"
python3 "$here/compare.py" "$out/old.json" "$out/new.json" > "$out/differences.md"
tail -n 4 "$out/differences.md"
