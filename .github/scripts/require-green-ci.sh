#!/usr/bin/env bash
# Release gate: refuse to build a release from a commit that is not on main or whose CI
# has not passed. CI tested the commit already; the release job, which holds the signing
# key and builds without a cache, does not test it a second time.
#
# Usage: require-green-ci.sh <owner/repo> <commit sha>   (needs `gh` with checks: read)
set -euo pipefail

repo="$1"
sha="$2"
required=("ci / check" "ci / clippy")

# On main: main contains the commit (compare base=commit, head=main).
if ! on_main="$(gh api "repos/$repo/compare/$sha...main" --jq .status 2>/dev/null)"; then
  on_main="GitHub does not have this commit"
fi
case "$on_main" in
  identical | ahead) ;;
  *)
    echo "::error::$sha is not on main (compare: $on_main); release only what main has"
    exit 1
    ;;
esac

# Green: every required CI job has a successful run for this exact commit.
runs="$(gh api "repos/$repo/commits/$sha/check-runs?per_page=100" \
  --jq '.check_runs[] | select(.app.slug == "github-actions") | "\(.name)\t\(.status)\t\(.conclusion)"')"
for name in "${required[@]}"; do
  if ! grep -qxF "$(printf '%s\tcompleted\tsuccess' "$name")" <<<"$runs"; then
    state="$(grep -F "$(printf '%s\t' "$name")" <<<"$runs" | head -1 | cut -f2,3 | tr '\t' ' ' || true)"
    echo "::error::'$name' has not passed for $sha (${state:-no run}); wait for CI on main, then tag"
    exit 1
  fi
done

echo "CI passed for $sha on main: ${required[*]}"
