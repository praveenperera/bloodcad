#!/bin/sh
# runs every check, prints each one in a block and names the ones that failed
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
[ -d verify/node_modules ] || npm --prefix verify ci

node=verify/node_modules/.bin/node
compiler() { blood check && blood lint; }
markers() { ! grep -rnE "^(<{7}|\|{7}|>{7})( |$)" --exclude-dir=node_modules README.md docs scripts cad files check print view kit models stress examples verify workspace.blood; }
units() { blood test; }
programs() { blood build bassinet.main --dev -o build/bassinet && blood build check.main --release -o build/check; }
print_programs() { blood build print_example.main --dev -o build/print-example && blood build pack.main --dev -o build/pack; }
view_programs() { blood build view.main --dev -o build/view && blood build view_example.main --dev -o build/view-example; }
build_cases() { ./scripts/build-cases.sh; }
package_outside() { ./scripts/test-outside.sh; }
print_files() { ./scripts/test-print.sh; }
pictures() { ./scripts/test-view.sh; }
kit_starter() { ./scripts/test-kit.sh; }
# checks the files of one bassinet with code that does not use the library
bassinet() {
  ./build/bassinet "out/bassinet-$1" --rim-width "$1" && ./build/check parts "out/bassinet-$1" &&
    cmp "out/bassinet-$1/parts.json" "examples/bassinet/bassinet-$1.json"
}
bassinet_160() { bassinet 160; }
bassinet_170() { bassinet 170; }
bassinet_brepjs() { $node verify/bassinet.ts out/bassinet-170; }
types() { verify/node_modules/.bin/tsc -p verify; }
cases() { $node verify/cases.ts out/cases; }
ledger() { $node verify/ledger.ts out/blood-map.json; }
faults() { $node --test verify/faults.test.ts; }
ladder_types() { verify/node_modules/.bin/tsc -p verify/ladder; }
ladder() { $node verify/ladder/test.ts; }

rm -rf out/test out/bassinet-160 out/bassinet-170
mkdir -p build out/test
# runs checks one after another, and goes on after a failure
run() {
  for check; do
    if "$check" > "out/test/$check.log" 2>&1; then : > "out/test/$check.passed"; fi
  done
}
# commands on one workspace cancel each other, so these take turns
run compiler build_cases programs print_programs view_programs
# only checks without the compiler run beside the tests, and at most three of them, because other
# work may share the machine
run units markers &
run bassinet_170 pictures bassinet_brepjs types kit_starter &
run bassinet_160 print_files cases &
run package_outside ledger faults &
wait
# starts up to 12 programs of its own, so it runs by itself
run ladder_types ladder

failed=
for check in compiler build_cases programs print_programs view_programs units markers package_outside print_files pictures kit_starter bassinet_160 bassinet_170 bassinet_brepjs types cases ledger faults ladder_types ladder; do
  echo "== $check"
  cat "out/test/$check.log" 2>/dev/null || echo "did not run"
  [ -e "out/test/$check.passed" ] || failed="$failed $check"
done
[ -z "$failed" ] || { echo "== FAILED:$failed"; exit 1; }
echo "== all checks passed"
