#!/bin/sh
# builds every case in BloodCAD, compares it with brepjs and checks docs/parity.tsv
# scripts/parity.sh --write also updates the counts in docs/parity.md and the list in docs/brepjs-api.tsv
set -eu
cd "$(dirname "$0")/.."
case "${1:-}" in "" | --write) ;; *) echo "usage: scripts/parity.sh [--write]" >&2; exit 2 ;; esac
[ -d verify/node_modules ] || npm --prefix verify ci
./scripts/build-cases.sh
node=verify/node_modules/.bin/node
# both always run, so one report shows every problem
status=0
$node verify/cases.ts out/cases || status=1
$node verify/ledger.ts out/blood-map.json "$@" || status=1
exit $status
