#!/usr/bin/env bash
# check.sh [--bed WIDTHxDEPTHxHEIGHT] [--walls NUMBER] [FILE.3mf ...]: opens and slices sample files, or the given portable ones, with OrcaSlicer 2.5.4 in Docker
# the bed is 256x256x256 mm unless you give the one that the files are made for, which also tells where their plates lie
# the first run downloads about 500 MB to build the image. The check itself has no network, window or printer
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mounts=() names=() bed=256x256x256 walls=2
while [ "${1:-}" = --bed ] || [ "${1:-}" = --walls ]; do
    [ $# -ge 3 ] || { echo "usage: check.sh [--bed WIDTHxDEPTHxHEIGHT] [--walls NUMBER] [FILE.3mf ...]. The samples are for the usual bed and 2 walls" >&2; exit 2; }
    if [ "$1" = --bed ]; then bed=$2; else walls=$2; fi
    shift 2
done
for file; do
    # Docker would make a folder for a file that does not exist
    [ -f "$file" ] || { echo "$file is not a file" >&2; exit 2; }
    # a folder for each file, since two may have the same name
    name=/files/${#names[@]}/$(basename "$file")
    mounts+=(-v "$(realpath "$file"):$name:ro")
    names+=("$name")
done
image=$("$here/image.sh")
exec docker run --rm --init --network none -e "BED=$bed" -e "WALLS=$walls" -v "$here/..:/check:ro" "${mounts[@]}" "$image" node /check/orca/check.ts "${names[@]}"
