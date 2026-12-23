#!/bin/sh
# runs all tests of the workspace, and refuses a run that leaves one of them out
#
# They run as a release, which is much faster and stops at the same overflows, wrong indexes and asserts.
# Only `check` cannot, because it has tests with `Tasks.Deterministic`, which a release refuses
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
# the limit is there to stop a test that hangs, and a busy or slow machine needs more than the usual 30 s
export BLOOD_TEST_TIMEOUT_MS=120000
list=$(blood test --list 2>&1) || { echo "$list"; exit 1; }
due=$(echo "$list" | sed -n 's/.* picked=\([0-9]*\) .*/\1/p')
# folders, because some packages share their name with a function
released=$(grep -o '"[^"]*"' workspace.blood | tr -d '"' | grep -vx check)
failed= passed=0
# runs the tests of some packages, and counts those that pass
units() {
  report=$(blood test "$@" 2>&1) || failed=1
  echo "$report"
  passed=$((passed + $(echo "$report" | sed -n 's/^\(ok \)\{0,1\}listed=.* passed=\([0-9]*\) .*/\2/p' | tail -1 | grep . || echo 0)))
}
# two runs in one workspace cancel each other, so these take turns
units check
units $released --release --all-reaching
[ "$passed" = "$due" ] || { echo "FAIL $passed of $due tests passed"; failed=1; }
[ -z "$failed" ] || exit 1
echo "ok: all $due tests passed"
