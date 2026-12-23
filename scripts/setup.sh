#!/bin/sh
# fetches Open CASCADE if needed and compiles the C++ bridge when its source changed
set -eu
cd "$(dirname "$0")/.."
[ -d .deps/root ] || ./scripts/setup-occt.sh
./scripts/build-bridge.sh
