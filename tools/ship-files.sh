#!/usr/bin/env bash
# Puts the shipped catalog, widget, retire and theme files in <dest-dir>/shipped/, as
# tools/shipped-files.txt lays them out, and checks each copy is the committed file byte for
# byte and none is missing.
# Usage: tools/ship-files.sh <dest-dir>
set -euo pipefail

[ $# -eq 1 ] || { echo "usage: tools/ship-files.sh <dest-dir>" >&2; exit 2; }
root="$(git rev-parse --show-toplevel)"
dest="$1/shipped"
list="$root/tools/shipped-files.txt"

# Every (repo path, shipped path) pair, one per line, with each folder entry expanded from HEAD.
pairs() {
  local line repo rel dir name
  while IFS= read -r line; do
    # A Windows checkout may end each line with CR.
    read -r repo rel <<< "${line%$'\r'}"
    case "$repo" in ''|'#'*) continue ;; esac
    if [[ "$repo" == */\*.json ]]; then
      dir="${repo%/\*.json}"
      git -C "$root" ls-tree HEAD -- "$dir/" | while read -r _ type _ path; do
        name="${path##*/}"
        [[ "$type" == blob && "$name" == *.json ]] || continue
        echo "$path ${rel%/}/$name"
      done
    else
      echo "$repo $rel"
    fi
  done < "$list"
}

mapfile -t shipped < <(pairs)
[ ${#shipped[@]} -gt 0 ] || { echo "ship-files: $list lists no files" >&2; exit 1; }

rm -rf "$dest"
for pair in "${shipped[@]}"; do
  read -r repo rel <<< "$pair"
  [ -f "$root/$repo" ] || { echo "ship-files: $repo is missing from the tree" >&2; exit 1; }
  mkdir -p "$(dirname "$dest/$rel")"
  cp "$root/$repo" "$dest/$rel"
done

for pair in "${shipped[@]}"; do
  read -r repo rel <<< "$pair"
  [ -f "$dest/$rel" ] || { echo "ship-files: shipped/$rel was not written" >&2; exit 1; }
  # --filters gives the committed file as checkout writes it, so a CRLF checkout on Windows
  # compares equal; with no line-ending conversion it is git show HEAD:<path> byte for byte.
  git -C "$root" cat-file --filters "HEAD:$repo" | cmp -s - "$dest/$rel" \
    || { echo "ship-files: shipped/$rel differs from $repo at HEAD" >&2; exit 1; }
done

echo "shipped and checked ${#shipped[@]} files in $dest"
