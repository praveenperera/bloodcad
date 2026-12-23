#!/bin/sh
# writes every part of the ladder and the bassinet as STL and 3MF files, reads them again, and compares the features that
# are found with those of the built part. verify/read_back/known.txt lists the parts that differ, and why.
# test.sh builds the program first
set -eu
cd "$(dirname "$0")/.."
folder=out/read-back
rm -rf "$folder"
mkdir -p "$folder"
# the slowest parts first, and four at a time
parts="vent-grille planetary-gearbox sensor-housing hose-elbow lattice-panel $(sed -n '/^fn parts\|^pub fn parts/,/^}/p' models/ladder/main.blood | grep -o '"[a-z-]*"' | tr -d '"' |
  grep -v '^\(vent-grille\|planetary-gearbox\|sensor-housing\|hose-elbow\|lattice-panel\)$') bassinet"
echo "$parts" | tr ' ' '\n' | xargs -P 4 -I{} sh -c 'ulimit -v 8000000; timeout 100 ./build/read-back {} > "$1/{}" || echo "FAIL {}" > "$1/{}"' run "$folder"
[ "$(ls "$folder" | wc -l)" -ge 40 ] || { echo "FAIL compared only $(ls "$folder")"; exit 1; }
if grep -h "^FAIL" "$folder"/*; then exit 1; fi
# the same: as many built as read, and each of them in both
cat "$folder"/* | awk '/ built, / && !($3 == $5 && $3 == $7)' | sort > "$folder.differ"
grep -v '^#\|^$' verify/read_back/known.txt | sort | diff - "$folder.differ" || {
  echo "FAIL other parts differ than verify/read_back/known.txt says (<). See $folder for what is missing (only built) and new (only read)"; exit 1; }
echo "ok: $(cat "$folder"/* | grep -c ' built, ') files have the features of their parts, except for $(wc -l < "$folder.differ") that are known"
