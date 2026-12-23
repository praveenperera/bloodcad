#!/bin/sh
# writes printable files at two sizes, reads them back with verify/print.ts, and checks that no work is lost
# test.sh builds the programs and installs verify/ first
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
check() { verify/node_modules/.bin/node verify/print.ts "$@" > "$work/report" || { cat "$work/report"; exit 1; }; }

./build/print-example "$work/box" 60
check "$work/box/parts.json" "$work/box" base=24000 lid=9600
./build/check parts "$work/box" > "$work/report" || { cat "$work/report"; exit 1; }
# another producer's folder gives the same files as the library
./build/pack "$work/box/parts.json" "$work/packed"
for file in box plate-1 plate-2 assembly; do cmp "$work/box/$file.3mf" "$work/packed/$file.3mf"; done

# parts with several bodies and filaments, written by a program of another language
verify/node_modules/.bin/node verify/filaments.ts "$work/badge"
./build/pack "$work/badge/parts.json" "$work/badge-files"
check "$work/badge/parts.json" "$work/badge-files" badge.plate=2400 badge.mark=100 badge.dot=16 badge.rest=16 knob=1728 foot=512 spare=128 dice=1000
# the folder itself holds for a checker that shares no code with the packages, until a body sinks into another
./build/check parts "$work/badge" > "$work/report" || { cat "$work/report"; exit 1; }
verify/node_modules/.bin/node verify/filaments.ts "$work/sunk" 40 2.99
if ./build/check parts "$work/sunk" > "$work/report"; then echo "FAIL missed bodies that overlap"; exit 1; fi
grep -q "fault: badge.plate and badge.mark share material" "$work/report" || { cat "$work/report"; exit 1; }
if ./build/pack "$work/sunk/parts.json" "$work/sunk-files" 2> "$work/report"; then echo "FAIL packed bodies that overlap"; exit 1; fi
grep -q "it shares 1 mm3 with body \"plate\"" "$work/report" || { cat "$work/report"; exit 1; }
# the check must see a body in the wrong filament
sed 's/"slot": 4/"slot": 2/' "$work/badge/parts.json" > "$work/badge/wrong.json"
if (check "$work/badge/wrong.json" "$work/badge-files") > "$work/wrong"; then echo "FAIL missed a wrong filament"; exit 1; fi
grep -q "FAIL .* dot in filament 4" "$work/wrong" || { cat "$work/wrong"; exit 1; }
# and supports that a part did not ask for
sed 's/"supports": "from-bed"/"supports": "everywhere"/' "$work/badge/parts.json" > "$work/badge/wrong.json"
if (check "$work/badge/wrong.json" "$work/badge-files") > "$work/wrong"; then echo "FAIL missed wrong supports"; exit 1; fi
grep -q "FAIL .* knob asks OrcaSlicer for enable_support=1, support_on_build_plate_only=1, brim_type=auto_brim" "$work/wrong" || { cat "$work/wrong"; exit 1; }

# a new size replaces the files and keeps names, order and origins
./build/print-example "$work/box" 50
check "$work/box/parts.json" "$work/box" base=20000 lid=8000

# a file that a slicer saved over stays, and so does everything beside it
echo tuned >> "$work/box/plate-2.3mf"
(cd "$work/box" && sha256sum *.3mf parts.json parts/*) > "$work/before"
if ./build/print-example "$work/box" 60; then echo "FAIL replaced a changed file"; exit 1; fi
(cd "$work/box" && sha256sum -c --quiet "$work/before")

echo "ok: printable files read back as they should"
