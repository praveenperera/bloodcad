#!/bin/sh
# runs all tests of the workspace, and refuses a run that leaves one of them out
# scripts/test-units.sh kernel|stress|others runs only that part, and refuses parts that leave a test out together
#
# They run as a release, which is much faster and stops at the same overflows, wrong indexes and asserts.
# Only `check` cannot, because it has tests with `Tasks.Deterministic`, which a release refuses
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
# the limit is there to stop a test that hangs, and a busy or slow machine needs more than the usual 30 s
export BLOOD_TEST_TIMEOUT_MS=120000
part=${1:-all}
case $part in all | kernel | stress | others) ;; *) echo "usage: scripts/test-units.sh [kernel|stress|others]" >&2; exit 2 ;; esac
lists=$(mktemp -d)
trap 'rm -r "$lists"' EXIT
# prints the names of the tests that `blood test` picks, from lines like `package.its name (depth 0, Direct) native`
names() {
  blood test "$@" --list > "$lists/told" 2>&1 || { cat "$lists/told" >&2; return 1; }
  sed -n 's/ (depth .*//p' "$lists/told"
}
failed=
# runs tests as `blood test` does, and refuses a run in which not all of them pass. The first word is `--dev` or `--release`
units() {
  mode=$1; shift
  names "$@" > "$lists/picked"
  cat "$lists/picked" >> "$lists/ran"
  report=$(blood test "$@" "$mode" 2>&1) || failed=1
  echo "$report"
  passed=$(echo "$report" | sed -n 's/^\(ok \)\{0,1\}listed=.* passed=\([0-9]*\) .*/\2/p' | tail -1)
  due=$(wc -l < "$lists/picked")
  [ "${passed:-0}" -eq "$due" ] || { echo "FAIL ${passed:-0} of $due tests passed"; failed=1; }
}
# folders, because some packages share their name with a function. A new package lands in the last part
others=$(grep -o '"[^"]*"' workspace.blood | tr -d '"' | grep -vx 'check\|cad\|stress')
# two runs in one workspace cancel each other, so these take turns
case $part in
  all) units --dev ./check; units --release ./cad ./stress $others ;;
  kernel) units --release ./cad ;;
  stress) units --release ./stress ;;
  others) units --dev ./check; units --release $others ;;
esac
# every part looks at the names of all of them, so that no test falls between two parts
names > "$lists/names"
sort -u "$lists/names" > "$lists/all"
cp "$lists/ran" "$lists/parts"
[ "$part" = all ] || for folders in ./check ./cad ./stress "$others"; do names $folders >> "$lists/parts"; done
left=$(sort -u "$lists/parts" | comm -13 - "$lists/all")
[ -z "$left" ] || { echo "FAIL these tests are in no part:"; echo "$left"; failed=1; }
[ -z "$failed" ] || exit 1
echo "ok: $(sort -u "$lists/ran" | wc -l) of $(wc -l < "$lists/all") tests passed, those of the part $part"
