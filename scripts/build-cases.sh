#!/bin/sh
# builds the parity cases in BloodCAD, saves them in out/cases and lists the Blood names for the ledger
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
mkdir -p build out
# old results must not stand in for a failed build
rm -rf out/cases out/foreign out/blood-map.json
blood build cases.main --dev -o build/cases
verify/node_modules/.bin/node verify/foreign.ts out/foreign
./build/cases out/cases out/foreign
blood map --all --json --limit 1000000 > out/blood-map.json
