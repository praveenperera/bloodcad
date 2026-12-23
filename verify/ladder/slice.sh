#!/usr/bin/env bash
# slice.sh FOLDER [PART ...]: slices parts of the ladder with OrcaSlicer 2.5.4 in Docker, and lists its warnings and where
# it would put supports. FOLDER has a folder for each part, as build/ladder and node test.ts leave them:
#     verify/ladder/slice.sh out/ladder-models t-grip
# this looks at parts and is not one of the tests. It has no network, window or printer, uses plain settings of its own
# and keeps no G-code
set -eu
[ $# -ge 1 ] && [ -d "$1" ] || { echo "usage: slice.sh FOLDER [PART ...]" >&2; exit 2; }
verify=$(cd "$(dirname "$0")/.." && pwd)
folder=$(realpath "$1")
shift
image=$("$verify/orca/image.sh")
exec docker run --rm --network none -v "$verify:/check:ro" -v "$folder:/parts:ro" "$image" node /check/ladder/slice.ts /parts "$@"
