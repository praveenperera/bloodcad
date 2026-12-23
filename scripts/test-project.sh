#!/bin/sh
# goes through the life of a project outside the repository with scripts/bloodcad.sh: bad names, a first design, its files,
# parts with other names, a test that fails, a measured bed, the calibration plate, and another commit of BloodCAD
# Docker is a stand-in here. verify/orca/check.sh has its own samples
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
root=$PWD
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
fail() { echo "FAIL $*"; [ ! -f "$work/log" ] || cat "$work/log"; exit 1; }
# runs a command that has to pass, or one that has to stop with a message
passes() { ( ulimit -v 16000000; exec timeout 1800 "$@" ) > "$work/log" 2>&1 < /dev/null || fail "$*"; }
stops() { said=$1; shift; if ( ulimit -v 16000000; exec timeout 1800 "$@" ) > "$work/log" 2>&1 < /dev/null; then fail "passed: $*"; fi; tells "$said"; }
tells() { grep -qF -- "$1" "$work/log" || fail "did not say: $1"; }

# the files as they are now, as a repository with two commits
mkdir "$work/source" "$work/bin" "$work/designs"
git ls-files -z --cached --others --exclude-standard | xargs -0 cp --parents -t "$work/source"
in_source() { git -C "$work/source" -c user.name=test -c user.email=test@example.com -c commit.gpgsign=false "$@"; }
in_source init -q
in_source add -A
in_source commit -q -m one
one=$(in_source rev-parse HEAD)
echo >> "$work/source/README.md"
in_source commit -q -a -m two
two=$(in_source rev-parse HEAD)
cat > "$work/bin/docker" <<END
#!/bin/sh
echo "\$*" >> "$work/docker"
[ "\$1" != run ] || echo "note x.3mf: a note of the slicer"
[ ! -f "$work/meanwhile" ] || . "$work/meanwhile"
END
chmod +x "$work/bin/docker"
export PATH="$work/bin:$PATH" BLOODCAD_URL="file://$work/source" BLOODCAD_COMMIT="$one"

cd "$work/designs"
start="$root/scripts/bloodcad.sh"
stops "there is no project here" sh "$start" ready clip
for name in Clip my-clip 1clip '' '../clip'; do stops "cannot be the name of a design" sh "$start" new "$name"; done
for name in match test std build assembly; do stops "Take another name" sh "$start" new "$name"; done
[ -z "$(ls -A)" ] || fail "a refused name left files: $(ls -A)"
# from standard input, as the guide has it
passes sh -c "sh -s -- new clip --skill < '$start'"
tells "23 checks passed"
for tool in check view measure; do [ -x "build/$tool" ] || fail "the start did not build $tool"; done
cmp -s .claude/skills/bloodcad/SKILL.md "$root/skills/bloodcad/SKILL.md" || fail "no skill file"
[ "$(cat bloodcad.pin)" = "$one" ] || fail "the pin is not the commit"
# others may read the files as those of an editor
touch "$work/usual"
for file in .gitignore workspace.blood clip/main.blood clip/package.blood; do [ "$(stat -c %a $file)" = "$(stat -c %a "$work/usual")" ] || fail "$file is private"; done
stops "is there already" ./bloodcad.sh new clip
stops "BloodCAD has a package named kit" ./bloodcad.sh new kit
stops "there is no design" ./bloodcad.sh ready clap
# the guide answers while a design does not compile, as the program that looks things up is not part of the project
passes ./bloodcad.sh guide cad.fillet 'FAIL overlap'
tells "cad.fillet(s: Solid, edges: ChosenEdges"
tells "Two parts interfere"
tells "./bloodcad.sh guide features.md#edges"
stops "Nothing about" ./bloodcad.sh guide qqqq
# somebody may look something up first in a project from another machine, which has no compiler yet. One that cannot be fetched
# shows that the command installs it
mkdir "$work/elsewhere"
cp bloodcad.pin bloodcad.sh "$work/elsewhere"
( cd "$work/elsewhere"; stops "could not install Blood" env BLOOD_HOME="$work/bin/docker" ./bloodcad.sh guide cad.fillet )
for verb in new check test ready; do stops "sage: " ./bloodcad.sh $verb; done
# a start that stops halfway, here for want of a network, can run again
mkdir "$work/offline"
printf '#!/bin/sh\n[ "$1 $2" != "pkg lock" ] || exit 1\nexec "%s" "$@"\n' "$(command -v blood)" > "$work/offline/blood"
chmod +x "$work/offline/blood"
cp workspace.blood package.lock "$work"
# a list that is a link to another one stays a link
grep -v "^/out/" .gitignore > "$work/ignored"
ln -sf "$work/ignored" .gitignore
stops "could not lock the packages" env PATH="$work/offline:$PATH" ./bloodcad.sh new other
[ -L .gitignore ] && grep -qx /out/ "$work/ignored" || fail "replaced a link"
rm .gitignore
cp "$work/ignored" .gitignore
[ ! -e other ] && cmp workspace.blood "$work/workspace.blood" && cmp package.lock "$work/package.lock" || fail "a start that failed left something"
# and one that somebody interrupts there
sed -i 's/|| exit 1$/|| exec kill -INT $PPID/' "$work/offline/blood"
stops "interrupted" env PATH="$work/offline:$PATH" ./bloodcad.sh new other
[ ! -e other ] && cmp workspace.blood "$work/workspace.blood" && cmp package.lock "$work/package.lock" || fail "a start that was interrupted left something"
# a design whose first check fails stays, and the command says so
mkdir "$work/broken"
printf '#!/bin/sh\n[ "$1" != build ] || exit 1\nexec "%s" "$@"\n' "$(command -v blood)" > "$work/broken/blood"
chmod +x "$work/broken/blood"
stops "other/ is there, but its check did not pass" env PATH="$work/broken:$PATH" ./bloodcad.sh new other
rm -r other
cp "$work/workspace.blood" "$work/package.lock" .
echo '/lost/' >> .gitignore
git init -q
stops "git ignores lost/" ./bloodcad.sh new lost
if git ls-files --others --exclude-standard | grep -v '^\.agents/\|^\.claude/\|^\.gitignore$\|^bloodcad\.\(pin\|sh\)$\|^clip/\|^package\.lock$\|^workspace\.blood$'; then fail "git sees more than the project"; fi

# the starter is no design, so its parts must not stand in the way of real ones
passes ./bloodcad.sh ready clip
tells "still the box of the starter"
tells "open out/clip/clip.3mf in OrcaSlicer"
[ ! -e clip/print ] || fail "wrote files of the starter"
grep -q 'BED=256.0x256.0x256.0' "$work/docker" || fail "another bed than the usual one"
sed -i 's/part("base"/part("bottom"/' clip/main.blood
# two at the same time wait for each other
./bloodcad.sh check clip width=80 > "$work/other" 2>&1 &
other=$!
passes ./bloodcad.sh ready clip
wait $other || { cat "$work/other"; fail "a check beside another command"; }
grep -q 'part bottom: 80 x 40 x 25 mm' "$work/other" || fail "the other check"
tells "READY: open clip/print/clip.3mf"
tells "a note of the slicer"
[ -s clip/print/pictures/overview.png ] && [ -s clip/print/pictures/plate-1.png ] || fail "no pictures"
# a part that prints in the air is not ready, until the model says that it goes without supports and how far it hangs out
air='note clip.3mf: lid needs supports (in the model: supports: .Some(.Everywhere)), or has to lie another way'
echo "[ \"\$1\" != run ] || echo '$air'" > "$work/meanwhile"
stops "NOT READY" ./bloodcad.sh ready clip --walls 3
tells "FAIL supports"
tells "lid would print in the air"
tells "ok   ends"
grep -q 'WALLS=3' "$work/docker" || fail "another number of walls"
sed -i 's/turn_x(180.0) })/turn_x(180.0), supports: .Some(.Off), most_reach: .Some(5.0) })/' clip/main.blood
passes ./bloodcad.sh ready clip
tells "READY: open clip/print/clip.3mf"
rm "$work/meanwhile"

# dbg prints in a check, although other checks are release builds
cp clip/main.blood "$work/main.blood"
passes ./bloodcad.sh check clip width=78
if grep 'a dev build' "$work/log"; then fail "took a dbg in a test for one in the model"; fi
sed -i 's/^        let design = kit.Design.new(printer)$/        let _ = dbg(w * 1000.0)\n&/' clip/main.blood
passes ./bloodcad.sh check clip width=77
tells ": 77000.0"
cp "$work/main.blood" clip/main.blood

# another name for a part is refused, until somebody says that no project uses the files. A test that fails shows its value
sed -i 's/part("bottom"/part("tray"/; s/76\.0 \* 36\.0 \* 23\.0/1.0/; s/assert (parts\[0\]\.volume/assert dbg(parts[0].volume/' clip/main.blood
stops "NOT READY" ./bloodcad.sh ready clip
tells "clip/print: its files have or had bottom (plate 1), lid (plate 1)"
tells "add --fresh to this command"
tells "FAIL tests"
# the difference, which only dbg shows with its line
tells "main.blood:62: -62927.0"
sed -i '/^test /,$d' clip/main.blood
passes ./bloodcad.sh ready clip --fresh --no-slicer
tells "NOT OPENED IN ORCASLICER"
tells "note clip has no tests"
[ -e clip/print/parts/bottom.stl ] || fail "changed the files without OrcaSlicer"
echo '{"format": "kit-printer", "version": 1, "bed_mm": {"width": 300, "depth": 200, "height": 340}}' > printer.json
passes ./bloodcad.sh ready clip --fresh
[ -e clip/print/parts/tray.stl ] && [ ! -e clip/print/parts/bottom.stl ] || fail "old parts beside the new ones"
grep -q 'BED=300.0x200.0x340.0' "$work/docker" || fail "not the bed of printer.json"
passes ./bloodcad.sh ready clip width=90
tells "for a trial, with other values"
grep -A 1 '"name": "width"' clip/print/report.json | grep -q '"value": 60.0,' || fail "a trial went into the files to print"

# somebody saves the design while the tests run, so nobody knows which version passed
echo 'echo >> clip/main.blood' > "$work/meanwhile"
stops "changed while this ran" ./bloodcad.sh ready clip
rm "$work/meanwhile"
# a project that somebody saved among the files of a trial stays, and a file that they changed stops the next one
echo project > out/clip/my-project.3mf
passes ./bloodcad.sh ready clip width=90
[ "$(cat out/clip/my-project.3mf)" = project ] || fail "deleted a file that is not its own"
echo changed > out/clip/clip.3mf
stops "NOT READY" ./bloodcad.sh ready clip width=90
[ "$(cat out/clip/clip.3mf)" = changed ] || fail "wrote over a file that somebody changed"

# a file of sizes is no trial, and gives files for each. The first one has no earlier files to lean on
mv clip/print "$work/earlier"
echo '{"variants": {"small": {"width": 40}, "large": {"width": 120}}}' > clip/sizes.json
passes ./bloodcad.sh ready clip --file clip/sizes.json
tells "READY: open clip/print/large/clip.3mf"
tells "READY: open clip/print/small/clip.3mf"
rm -rf clip/print
mv "$work/earlier" clip/print
passes ./bloodcad.sh ready clip --file clip/sizes.json
if grep 'READY: open clip/print/clip.3mf' "$work/log"; then fail "called older files ready"; fi
tells "READY: open clip/print/small/clip.3mf"

passes ./bloodcad.sh measure clip/print/parts/tray.stl
tells "size: 60 x 40 x 25 mm"
passes ./bloodcad.sh view clip/print/parts/tray.stl -o out/tray.png
[ -s out/tray.png ] || fail "no picture"
# reading a STEP file needs nothing in the project, also when that is older than the program
passes ./bloodcad.sh step "$root/verify/samples/motor.step"
tells "shaft 5 wide and 18 long"
[ -z "$(git -C bloodcad status --porcelain)" ] || fail "building in bloodcad/ left files there"
# two people who start at the same time, and one name twice
mkdir "$work/both"
cd "$work/both"
sh "$start" new first > "$work/first" 2>&1 &
first=$!
sh "$start" new second > "$work/second" 2>&1 &
second=$!
wait $first || { cat "$work/first"; fail "the first of two starts"; }
wait $second || { cat "$work/second"; fail "the second of two starts"; }
[ -x build/first ] && [ -x build/second ] && grep -q '"first"' workspace.blood && grep -q '"second"' workspace.blood || fail "two starts at the same time"
cd "$work/designs"

# two plates at the same time, and a design with the name of a command
passes ./bloodcad.sh new ready
sed -i '/^test /,$d' ready/main.blood
passes ./bloodcad.sh check ready
passes ./bloodcad.sh ready ready --no-slicer
./bloodcad.sh calibrate rod=4.99 > "$work/other" 2>&1 &
other=$!
passes ./bloodcad.sh calibrate rod=4.97
wait $other || { cat "$work/other"; fail "a calibration beside another one"; }
passes ./bloodcad.sh calibrate rod=4.98
[ -s out/calibration/calibration.3mf ] || fail "no calibration plate"
# a commit whose packages cannot be locked leaves everything as it was
stops "BloodCAD stays at $one" env PATH="$work/offline:$PATH" ./bloodcad.sh update "$two"
[ "$(cat bloodcad.pin) $(git -C bloodcad rev-parse HEAD)" = "$one $one" ] || fail "moved to a commit that does not work"
# a project from before BloodCAD had some of its packages gets them, also when an earlier move left it without
cp workspace.blood "$work/workspace.blood"
sed -i 's|, "bloodcad/files"||; s|, "bloodcad/models/calibration"||; s|, "bloodcad/check"|, "bloodcad/gone"|' workspace.blood
# a design that somebody took out for a while stays out
sed -i 's|\] }|\n    // "stand", does not compile yet\n&|' workspace.blood
grep -v files package.lock > "$work/lock" || true
sed '/^    LockedDep {$/,/^    }$/d' "$work/lock" > package.lock
passes ./bloodcad.sh calibrate rod=4.98
stops "./bloodcad.sh update $one" ./bloodcad.sh check clip
# a move that cannot write the pin puts the packages back too. Root may write any file
chmod a-w bloodcad.pin
if [ ! -w bloodcad.pin ]; then
  mkdir "$work/earlier-packages"
  cp workspace.blood package.lock "$work/earlier-packages"
  stops "BloodCAD stays at $one" ./bloodcad.sh update "$two"
  cmp workspace.blood "$work/earlier-packages/workspace.blood" && cmp package.lock "$work/earlier-packages/package.lock" || fail "mixed the packages of two commits"
  [ "$(cat bloodcad.pin) $(git -C bloodcad rev-parse HEAD)" = "$one $one" ] || fail "moved without its pin"
fi
chmod u+w bloodcad.pin
passes ./bloodcad.sh update "$one"
tells "has the packages of BloodCAD $one now"
passes ./bloodcad.sh check clip
if grep gone workspace.blood; then fail "kept a package that is not there"; fi
grep -qx "    // \"stand\", does not compile yet" workspace.blood || fail "changed a comment: $(cat workspace.blood)"
passes ./bloodcad.sh update "$one"
tells "is at $one already"
# the commands of Blood that take no cache of ours
passes ./bloodcad.sh blood guide list
# to another commit and back, and not over somebody's changes
passes ./bloodcad.sh update "$two"
tells "To go back: ./bloodcad.sh update $one"
[ "$(cat bloodcad.pin) $(git -C bloodcad rev-parse HEAD)" = "$two $two" ] || fail "did not move"
stops "could not fetch" ./bloodcad.sh update 0123456789012345678901234567890123456789
[ "$(cat bloodcad.pin)" = "$two" ] || fail "a commit that is not there became the pin"
echo mine >> bloodcad/README.md
stops "has changes of its own" ./bloodcad.sh update "$one"
git -C bloodcad checkout -q README.md
passes ./bloodcad.sh update "$one"
echo "ok: a project outside the repository goes from its first command to files for a print, and to another version"
