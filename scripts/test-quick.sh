#!/bin/sh
# follows docs/quick.md in a copy of the repository, with the model of the page as the program that it asks its reader
# to write. verify/quick.ts compares the calls of the page with the source
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
git ls-files -z --cached --others --exclude-standard | xargs -0 cp --parents -t "$work"
awk '
  /^```/ { inside = $0 == "```sh"; next }
  !inside { next }
  /^# write models\/mypart\/main.blood/ { print "sed s/sensorbox/mypart/g models/sensorbox/main.blood > models/mypart/main.blood"; wrote = 1 }
  { print }
  END { exit !wrote }
' docs/quick.md > "$work/quick.sh" || { echo "FAIL docs/quick.md no longer says where the program goes"; exit 1; }
cd "$work"
# a program that runs away stops before it takes the memory of the whole machine
( ulimit -v 8000000; timeout 1800 sh -eu quick.sh ) > log 2>&1 || { cat log; echo "FAIL a command of docs/quick.md failed"; exit 1; }
for part in out/mypart/mypart.3mf out/mypart/parts/box.stl out/mypart/pictures/parts/box.png build/calls.txt; do
  [ -s "$part" ] || { cat log; echo "FAIL docs/quick.md did not write $part"; exit 1; }
done
grep -q 'part box: 90 x 50 x 20 mm' log || { cat log; echo "FAIL a dimension on the command line changed nothing"; exit 1; }
tr -d ' \n' < out/mypart/report.json | grep -q '"name":"width","value":90' || { echo "FAIL the export has another size than the check"; exit 1; }
grep -q 'pub fn Wire.helix(' build/calls.txt || { echo "FAIL the list of calls has no Wire.helix"; exit 1; }
grep -q 'pub lead_in: bool = true' log || { cat log; echo "FAIL blood show did not show a type"; exit 1; }
echo "ok: docs/quick.md works from the first command to the last"
