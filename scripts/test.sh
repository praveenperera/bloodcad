#!/bin/sh
# runs every check, prints each one in a block and names the ones that failed
# scripts/test.sh kernel|stress|library|programs|ladder runs only that part. None needs another one, and together
# they are everything
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
[ -d verify/node_modules ] || npm --prefix verify ci

node=verify/node_modules/.bin/node
compiler() { blood check && blood lint; }
trait_names() { ./scripts/test-names.sh; }
shown_types() { ./scripts/test-show.sh; }
passed_errors() { ./scripts/test-errors.sh; }
clean_marks() { ./scripts/test-rest.sh; }
quick_page() { $node verify/quick.ts; }
guide_command() { $node verify/guide.ts; }
markers() { ! grep -rnE "^(<{7}|\|{7}|>{7})( |$)" --exclude-dir=node_modules README.md docs scripts cad files check print view kit guide models stress examples verify workspace.blood; }
units() { ./scripts/test-units.sh "$tests"; }
programs() { blood build bassinet.main --dev -o build/bassinet; }
check_program() { blood build check.main --release -o build/check; }
print_programs() { blood build print_example.main --dev -o build/print-example && blood build pack.main --dev -o build/pack; }
view_programs() { blood build view.main --dev -o build/view && blood build view_example.main --dev -o build/view-example; }
build_cases() { ./scripts/build-cases.sh; }
package_outside() { ./scripts/test-outside.sh; }
print_files() { ./scripts/test-print.sh; }
pictures() { ./scripts/test-view.sh; }
kit_starter() { ./scripts/test-kit.sh; }
agents_guide() { ./scripts/test-guide.sh; }
quick_guide() { ./scripts/test-quick.sh; }
own_project() { ./scripts/test-project.sh; }
# checks the files of one bassinet with code that does not use the library
bassinet() {
  ./build/bassinet export "rim-width=$1" --out "out/bassinet-$1" && ./build/check parts "out/bassinet-$1" &&
    cmp "out/bassinet-$1/parts.json" "examples/bassinet/bassinet-$1.json"
}
bassinet_revisions() { ./scripts/test-bassinet.sh; }
bassinet_160() { bassinet 160; }
bassinet_170() { bassinet 170; }
bassinet_brepjs() {
  ./build/bassinet export --printer verify/bassinet-printer.json --out out/bassinet-brepjs && $node verify/bassinet.ts out/bassinet-brepjs
}
types() { verify/node_modules/.bin/tsc -p verify; }
step_program() { blood build step.main --release -o build/step; }
# files that another program wrote, in two halves at the same time
step_files() {
  $node verify/step-read.ts out/step-read/0 0 2 > out/test/step-half 2>&1 & half=$!
  $node verify/step-read.ts out/step-read/1 1 2 || { wait $half; cat out/test/step-half; return 1; }
  wait $half || { cat out/test/step-half; return 1; }
  cat out/test/step-half
}
# the gears take brepjs longer than all other areas together
cases_mechanisms() { $node verify/cases.ts out/cases --only mechanisms; }
cases_others() { $node verify/cases.ts out/cases --without mechanisms; }
ledger() { $node verify/ledger.ts out/blood-map.json; }
faults() { $node --test verify/faults.test.ts; }
# the examples in the guide are the ones that a test builds
joint_examples() {
  sed -n "/^\`\`\`blood\$/,/^\`\`\`\$/p" docs/joints.md | grep -v "^\`\`\`\|^\$" > out/test/shown
  sed 1d stress/joint_examples_tests.blood | grep -v "^\$" | cmp - out/test/shown || { echo "docs/joints.md shows other examples than stress/joint_examples_tests.blood"; return 1; }
}
guide_examples() { $node verify/docs.ts; }
ladder_types() { verify/node_modules/.bin/tsc -p verify/ladder; }
ladder() { $node verify/ladder/test.ts; }
# the lines of `check facts` against the files that `ladder` leaves
ladder_lines() { $node verify/ladder/lines.ts; }
ladder_program() { blood build ladder.main --release -o build/ladder; }
ladder_models() { ./scripts/test-models.sh; }
read_back_program() { blood build read_back.main --release -o build/read-back; }
read_back() { ./scripts/test-read-back.sh; }
everyday_types() { verify/node_modules/.bin/tsc -p verify/everyday; }
everyday_page() { $node verify/everyday/document.ts --check; }
everyday() { $node verify/everyday/test.ts; }

case "${1:-all}" in
  all) library=1 programs=1 ladder=1 tests=all ;;
  # the tests in Blood take the longest, so those of `cad` and `stress` have parts of their own
  kernel | stress) library= programs= ladder= tests=$1 ;;
  library) library=1 programs= ladder= tests=others ;;
  programs | ladder) library= programs= ladder= tests=; eval "$1=1" ;;
  *) echo "usage: scripts/test.sh [kernel|stress|library|programs|ladder]" >&2; exit 2 ;;
esac

rm -rf out/test out/bassinet-160 out/bassinet-170 out/bassinet-brepjs
mkdir -p build out/test
# runs checks one after another, and goes on after a failure
run() {
  for check; do
    if "$check" > "out/test/$check.log" 2>&1; then : > "out/test/$check.passed"; fi
  done
}
all=
# the checks of a part, which the report below expects
expect() { all="$all $*"; }
if [ "$library" ]; then expect compiler trait_names quick_page guide_command shown_types passed_errors clean_marks markers joint_examples; fi
if [ "$tests" ]; then expect units; fi
if [ "$programs$ladder" ]; then expect check_program; fi
if [ "$programs" ]; then
  expect build_cases programs print_programs view_programs package_outside print_files pictures kit_starter agents_guide quick_guide own_project
  expect guide_examples bassinet_160 bassinet_170 bassinet_revisions bassinet_brepjs types cases_mechanisms cases_others ledger faults step_program step_files
fi
if [ "$ladder" ]; then expect ladder_program read_back_program ladder_types ladder ladder_lines ladder_models read_back everyday_types everyday_page everyday; fi

# commands on one workspace cancel each other, so these take turns
if [ "$library" ]; then run compiler trait_names quick_page; fi
if [ "$programs" ]; then run build_cases programs print_programs view_programs step_program; fi
if [ "$programs$ladder" ]; then run check_program; fi
if [ "$ladder" ]; then run ladder_program read_back_program; fi
# only checks without the compiler run beside the tests, and at most four of them, because other
# work may share the machine
if [ "$library" ]; then run units markers guide_command shown_types passed_errors clean_marks joint_examples & elif [ "$tests" ]; then run units; fi
if [ "$programs" ]; then
  run bassinet_170 pictures bassinet_brepjs types kit_starter &
  run bassinet_160 print_files cases_others own_project &
  run cases_mechanisms quick_guide step_files &
  run package_outside guide_examples ledger faults agents_guide &
fi
wait
if [ "$programs" ]; then run bassinet_revisions; fi
# most of these start several programs of their own, so they take turns
if [ "$ladder" ]; then run ladder_types ladder ladder_lines ladder_models read_back everyday_types everyday_page everyday; fi

failed=
for check in $all; do
  echo "== $check"
  cat "out/test/$check.log" 2>/dev/null || echo "did not run"
  [ -e "out/test/$check.passed" ] || failed="$failed $check"
done
[ -z "$failed" ] || { echo "== FAILED:$failed"; exit 1; }
echo "== ${1:-all} checks passed"
