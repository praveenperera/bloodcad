#!/bin/sh
# checks every part that models/ladder makes against the facts of the ladder, which know nothing about BloodCAD.
# test.sh builds the program and installs verify/ first
set -eu
cd "$(dirname "$0")/.."
folder=out/ladder-models
rm -rf "$folder"
# a program that runs away stops before it takes the memory of the whole machine
( ulimit -v 8000000; timeout 120 build/ladder "$folder" ) > /dev/null
[ "$(ls "$folder" | wc -l)" -ge 39 ] || { echo "FAIL build/ladder made only $(ls "$folder")"; exit 1; }

# one part per process. A part of a single piece is checked as a file
check() {
  delivery=$1
  if [ "$(ls "$1")" = part.stl ]; then delivery=$1/part.stl; fi
  part=$(basename "$1")
  facts=$(verify/node_modules/.bin/node verify/ladder/check.ts "$part" "$delivery" 2>&1) || {
    echo "FAIL $part"; echo "$facts" | grep -A 2 '^FAIL' || echo "$facts"; return 1; }
  echo "ok   $part: $(echo "$facts" | tail -1)"
}
running= failed=
for part in "$folder"/*; do check "$part" & running="$running $!"; done
for id in $running; do wait "$id" || failed=1; done
[ -z "$failed" ]
