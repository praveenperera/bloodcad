#!/bin/sh
# follows docs/models.md in a workspace of its own: copies the starter, changes a size, and exports variants
# test.sh builds check and installs verify/ first
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
root=$PWD
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
check() { "$root/verify/node_modules/.bin/node" "$root/verify/print.ts" "$@" > "$work/report" || { cat "$work/report"; exit 1; }; }
# the same for the program that looks for faults in a folder of parts
sound() { "$root/build/check" parts "$1" > "$work/faults" || { cat "$work/faults"; exit 1; }; }
# the STEP file of a folder, against the assembled parts
step() {
  folder=$1 name=$2
  shift 2
  stls=$(printf "$folder/assembled/%s.stl," "$@")
  "$root/verify/node_modules/.bin/node" "$root/verify/step.ts" "$folder/$name.step=${stls%,}" > "$work/step" || { cat "$work/step"; exit 1; }
}
# a program that runs away stops here, before it takes the memory of the whole machine
run() { ( ulimit -v 8000000; exec timeout 60 "$@" ); }
mkdir "$work/models"
cp -r cad check files print view kit "$work"
cp -r models/starter "$work/models"
cp package.lock "$work"
rm -r "$work/print/pack" "$work/print/example" "$work/view/example"
echo 'Workspace { members: ["cad", "check", "files", "print", "view", "kit", "models/*"] }' > "$work/workspace.blood"
cd "$work"
cp -r models/starter models/mybox
sed -i "s/starter/mybox/g" models/mybox/*.blood
blood build mybox.main --dev -o mybox
# the program in the guide is the starter
sed -n "/^namespace starter/,/^\`\`\`\$/p" "$root/docs/models.md" | sed "\$d" > told
sed "/^test /,\$d" models/starter/main.blood | sed "\$d" | cmp - told || { echo "FAIL docs/models.md shows another starter"; exit 1; }
# the layers in it are those of the starter and the nameplate
layer() { sed -n '/^layer Build: kit.Builder {$/,/^}$/p' "$@"; }
layer "$root/docs/models.md" > told
layer models/starter/main.blood "$root/models/nameplate/main.blood" | cmp - told || { echo "FAIL docs/models.md shows another layer"; exit 1; }
# a model can hand on every error of cad. Only files have the other two, which kit writes itself
grep -ohE 'fails \{[^}]*\}' cad/*.blood | grep -oE '[A-Z][A-Za-z]+' | sort -u > errors
for name in $(sed -n 's/.*pub enum \([A-Za-z]*\) .*/\1/p' cad/*.blood | sort | comm -12 - errors); do
  case $name in StlError | NameError) continue ;; esac
  grep -q "cad\.$name\b" kit/model.blood || { echo "FAIL a model cannot hand on cad.$name. Add it to Builder in kit/model.blood and to kit/attempt.blood"; exit 1; }
done
# and the printer profile is the one that the files below are made for
sed -n '/^{$/,/^}$/p' "$root/docs/printers.md" > printer.json

# base: 80 x 40 x 25 less 76 x 36 x 23. lid: 80 x 40 x 2 and a lip of 75.5 x 35.5 x 4, since
# a loose fit has 0.25 mm in the profile. Files have single
# precision, which holds these sizes exactly
run ./mybox export width=80 fit=loose --printer printer.json --out box --step 2> written
check box/parts.json box base=17072 lid=17121
sound box
step box mybox base lid
(cd box && sha256sum *.3mf *.step parts.json report.json parts/* assembled/* pictures/*.png pictures/parts/*) > before
run ./mybox export width=80 fit=loose --printer printer.json --out box --step > /dev/null 2>&1
run ./mybox export width=80 fit=loose --printer printer.json --out again --step > /dev/null 2>&1
(cd box && sha256sum -c --quiet ../before)
(cd again && sha256sum -c --quiet ../before)

run ./mybox export --file models/mybox/variants.json --printer printer.json --out all > /dev/null 2>&1
check all/small/parts.json all/small base=8472 lid=6021
check all/large/parts.json all/large base=45937.5 lid=58121

# the ends of the ranges, with the lines that the guide shows
run ./mybox check --ends > ends
sed -n '/^mybox, each dimension/,/^```$/p' "$root/docs/models.md" | sed '$d' | grep -vx '\.\.\.' > told
[ -s told ]
while read -r line; do grep -qF -- "$line" ends || { cat ends; echo "FAIL the guide shows a line that did not come: $line"; exit 1; }; done < told

if run ./mybox export width=300 --out bad 2> refused; then echo "FAIL took a width outside its range"; exit 1; fi
grep -q 'width: "300" is outside its range, from 20 to 250 mm' refused
[ ! -e bad ]

# the plate that measures a printer, for the smallest and the largest rod
cp -r "$root/models/calibration" models
blood build calibration.main --dev -o calibration
rod() {
  run ./calibration export rod=$1 --out rod-$1 > /dev/null 2>&1 &&
    "$root/verify/node_modules/.bin/node" "$root/verify/print.ts" rod-$1/parts.json rod-$1 key=1812 > report-$1
}
rod 3 &
small=$!
# a part of 615 mm in pieces with pins, and with dovetails. Both leave out only the gaps of their joints
cp -r "$root/models/channel" models
blood build channel.main --dev -o channel
split() {
  run ./channel export tails=$1 --out tails-$1 > /dev/null 2>&1 &&
    "$root/verify/node_modules/.bin/node" "$root/verify/print.ts" tails-$1/parts.json tails-$1 > pieces-$1 &&
    "$root/build/check" parts tails-$1 >> pieces-$1
}
split on &
tails=$!
# a mechanism with a check of its movement. With rails that the rod sinks onto, no file is written
cp -r "$root/models/crank" models
# the model itself takes no rails that high
sed -i '/d.length("rail"/s/max: 6.0/max: 7.0/' models/crank/main.blood
blood build crank.main --dev -o crank
run ./crank export --out turns > /dev/null 2>&1
[ -s turns/pictures/moves/turning-middle.png ]
sound turns
if run ./crank export rail=6.4 --out jams > jammed 2>&1; then echo "FAIL wrote a crank that jams"; exit 1; fi
grep -q "FAIL rest rod, base: 0.4 mm (must be at most 0.05) to climb at " jammed
[ ! -e jams ]
# a part of two bodies, each in a filament of its own
cp -r "$root/models/nameplate" models
cp -r "$root/fonts" .
blood build nameplate.main --dev -o nameplate
run ./nameplate export lettering=inlaid --out two --step > /dev/null 2>&1
"$root/verify/node_modules/.bin/node" "$root/verify/print.ts" two/parts.json two > bodies || { cat bodies; exit 1; }
sound two
step two nameplate plate.base plate.letters
grep -q "OrcaSlicer reads .*plate.base in filament 1, plate.letters in filament 2" bodies
rod 8 || { cat report-8; exit 1; }
wait $small || { cat report-3; exit 1; }
split off || { cat pieces-off; exit 1; }
wait $tails || { cat pieces-on; exit 1; }
echo "ok: a copy of the starter writes files that read back as they should"
