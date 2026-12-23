#!/bin/sh
# scores every part that models/ladder makes with the open test, which knows nothing about BloodCAD, and checks its STEP
# file against the STL file with Open CASCADE.
# test.sh builds the program and installs verify/ first
set -eu
cd "$(dirname "$0")/.."
folder=out/ladder-models
rm -rf "$folder" "$folder-step"
# a program that runs away stops before it takes the memory of the whole machine
( ulimit -v 8000000; timeout 120 build/ladder "$folder" --step ) > /dev/null

# fails unless every part is right
score() { verify/node_modules/.bin/node verify/ladder/score.ts "$folder"; }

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

failed=
score & running=$!
for half in 0 1; do steps $half & running="$running $!"; done
large=$(find "$folder-step" -name '*.step' -size +48000k)
[ -z "$large" ] || { echo "FAIL larger than 48 MB, which some programs refuse: $large"; failed=1; }
for id in $running; do wait "$id" || failed=1; done
[ -z "$failed" ]
