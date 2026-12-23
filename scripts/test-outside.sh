#!/bin/sh
# builds examples/plate as a user would, in a workspace of its own next to a copy of the library
set -eu
cd "$(dirname "$0")/.."
./scripts/setup.sh
. ./scripts/env.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/bloodcad"
cp -R cad "$work/bloodcad/cad"
cp -R examples/plate "$work/plate"
echo 'Workspace { members: ["plate", "bloodcad/cad"] }' > "$work/workspace.blood"
cd "$work"
blood build plate.main --dev -o plate/app
cd plate
./app
grep -q MANIFOLD_SOLID_BREP plate.step
echo "ok: a package outside the repository wrote plate.step"
