#!/bin/sh
# builds examples/bracket as a user would, in a workspace of its own next to a copy of the library
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bloodcad/cad" "$work/bracket"
cp cad/*.blood "$work/bloodcad/cad"
sed 's|"../../cad"|"../bloodcad/cad"|' examples/bracket/package.blood > "$work/bracket/package.blood"
cp examples/bracket/main.blood "$work/bracket"
echo 'Workspace { members: ["bracket", "bloodcad/cad"] }' > "$work/workspace.blood"
cd "$work"
blood build bracket.main --dev -o app
./app
[ -s bracket.stl ]
echo "ok: a package outside the repository wrote bracket.stl"
