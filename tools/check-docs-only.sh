#!/usr/bin/env bash
# Fails when a file outside the doc paths changed between <base-ref> and HEAD, so a docs-only
# change can ship without a rebuild: the exe stays the one built from <base-ref>.
# Doc paths:
#   README*  CHANGELOG*  CONTRIBUTING*  RELEASE-NOTES*  LICENSE*   (at any depth)
#   docs/**                                                         (the top-level docs folder)
# Never a doc, whatever its name, because the exe embeds it or the release ships it:
#   pages/**  data/**  crates/*/assets/**  crates/*/src/**  and every source in tools/shipped-files.txt
# Usage: tools/check-docs-only.sh <base-ref>
set -euo pipefail

base="${1:?usage: tools/check-docs-only.sh <base-ref>}"
cd "$(git rev-parse --show-toplevel)"
git rev-parse --verify -q "$base^{commit}" >/dev/null || { echo "not a commit: $base" >&2; exit 2; }

shipped=()
if [[ -r tools/shipped-files.txt ]]; then
  while read -r src _; do
    [[ -z "$src" || "$src" == \#* ]] || shipped+=("$src")
  done < tools/shipped-files.txt
fi

is_doc() {
  case "$1" in
    pages/*|data/*|crates/*/assets/*|crates/*/src/*) return 1 ;;
  esac
  local glob
  for glob in "${shipped[@]}"; do
    # shellcheck disable=SC2053 # the list holds globs
    [[ "$1" == $glob ]] && return 1
  done
  case "$1" in
    docs/*) return 0 ;;
  esac
  case "${1##*/}" in
    README*|CHANGELOG*|CONTRIBUTING*|RELEASE-NOTES*|LICENSE*) return 0 ;;
  esac
  return 1
}

outside=()
while IFS= read -r -d '' path; do
  is_doc "$path" || outside+=("$path")
done < <(git diff --name-only -z --no-renames "$base" HEAD)

if (( ${#outside[@]} )); then
  echo "files outside the doc paths changed since $base:"
  printf '  %s\n' "${outside[@]}"
  echo "docs-only check: FAILED"
  exit 1
fi
echo "docs-only check: only doc paths changed since $base"
