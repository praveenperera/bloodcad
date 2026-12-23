#!/bin/sh
# checks every part that models/ladder makes against the facts of the ladder, which know nothing about BloodCAD, and its
# STEP file against the STL file with Open CASCADE.
# test.sh builds the program and installs verify/ first
set -eu
cd "$(dirname "$0")/.."
folder=out/ladder-models
rm -rf "$folder" "$folder-step"
# a program that runs away stops before it takes the memory of the whole machine
( ulimit -v 8000000; timeout 120 build/ladder "$folder" --step ) > /dev/null
[ "$(ls "$folder" | wc -l)" -ge 47 ] || { echo "FAIL build/ladder made only $(ls "$folder")"; exit 1; }

# one part per process. A part of a single piece is checked as a file
check() {
  delivery=$1
  if [ "$(ls "$1")" = part.stl ]; then delivery=$1/part.stl; fi
  part=$(basename "$1")
  facts=$(verify/node_modules/.bin/node verify/ladder/check.ts "$part" "$delivery" 2>&1) || {
    echo "FAIL $part"; echo "$facts" | grep -A 2 '^FAIL' || echo "$facts"; return 1; }
  echo "ok   $part: $(echo "$facts" | tail -1)"
}
# the smaller files, as Open CASCADE needs a minute for some of the others. `half` splits them between two processes
steps() {
  half=$1
  set --
  for file in $(find "$folder-step" -name '*.step' -size -1500k | sort | awk -v half="$half" 'NR % 2 == half'); do
    stl=${file#"$folder-step"}
    set -- "$@" "$file=$folder${stl%.step}.stl"
  done
  [ $# -ge 15 ] || { echo "FAIL there are only $# STEP files to check"; return 1; }
  verify/node_modules/.bin/node verify/step.ts "$@"
}
running= failed=
for part in "$folder"/*; do check "$part" & running="$running $!"; done
for half in 0 1; do steps $half & running="$running $!"; done
large=$(find "$folder-step" -name '*.step' -size +48000k)
[ -z "$large" ] || { echo "FAIL larger than 48 MB, which some programs refuse: $large"; failed=1; }
for id in $running; do wait "$id" || failed=1; done
[ -z "$failed" ]
