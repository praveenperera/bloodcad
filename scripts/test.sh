#!/bin/sh
# runs the Blood checks, lint and tests, and checks a bassinet of each size
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
mkdir -p build
blood check
blood lint
blood test
blood build bassinet.main --dev -o build/bassinet
blood build check.main --release -o build/check
for width in 170 160; do
  ./build/bassinet "out/bassinet-$width" --rim-width "$width"
  ./build/check parts "out/bassinet-$width"
  cmp "out/bassinet-$width/parts.json" "examples/bassinet/bassinet-$width.json"
done
