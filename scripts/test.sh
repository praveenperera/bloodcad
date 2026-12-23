#!/bin/sh
# runs every check: Blood tests, compiler checks, lint, and the brepjs comparison
set -eu
cd "$(dirname "$0")/.."
./scripts/setup.sh
. ./scripts/env.sh
blood check
blood lint
blood test --release
./scripts/test-outside.sh
./scripts/example.sh bassinet
[ -d verify/node_modules ] || npm --prefix verify ci
verify/node_modules/.bin/tsc -p verify
verify/node_modules/.bin/node verify/bassinet.ts out/bassinet
