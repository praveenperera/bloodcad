#!/bin/sh
# runs every check: compiler, lint, tests, two bassinets, printable files, a package outside the repository, and brepjs numbers
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT

# checks the files of one bassinet with code that does not use the library
bassinet() {
  ./build/bassinet "out/bassinet-$1" --rim-width "$1"
  ./build/check parts "out/bassinet-$1"
  cmp "out/bassinet-$1/parts.json" "examples/bassinet/bassinet-$1.json"
}

outside() {
  verify/node_modules/.bin/tsc -p verify
  verify/node_modules/.bin/node verify/bassinet.ts out/bassinet-170
}

# prints the log of a part only when it fails
finish() {
  if wait "$2"; then echo "ok   $1"; else echo "FAIL $1"; cat "$logs/$1"; failed=yes; fi
}

# commands on one workspace cancel each other, so only work without the compiler runs beside the tests
blood check
# needs Node.js and npm once, to fetch the pinned versions
[ -d verify/node_modules ] || npm --prefix verify ci
mkdir -p build
blood build bassinet.main --dev -o build/bassinet
blood build check.main --release -o build/check
blood build print_example.main --dev -o build/print-example
blood build pack.main --dev -o build/pack
failed=
blood test > "$logs/tests" 2>&1 & tests=$!
{ bassinet 170 && outside; } > "$logs/bassinet-170" 2>&1 & wide=$!
bassinet 160 > "$logs/bassinet-160" 2>&1 & narrow=$!
./scripts/test-print.sh > "$logs/print" 2>&1 & print=$!
./scripts/test-outside.sh > "$logs/package" 2>&1 & package=$!
finish tests "$tests"
finish bassinet-170 "$wide"
finish bassinet-160 "$narrow"
finish print "$print"
finish package "$package"
blood lint > "$logs/lint" 2>&1 & finish lint $!
[ -z "$failed" ]
