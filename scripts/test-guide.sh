#!/bin/sh
# follows docs/agents.md and then docs/recipes.md in a copy of the repository: runs their commands in order, builds
# every program and function in them, and compares the output that they show
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
root=$PWD
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT

# the guide clones from the web and installs packages, which a test must not do. These stand in for it
mkdir "$work/bin" "$work/source" "$work/run"
git ls-files -z --cached --others --exclude-standard | xargs -0 cp --parents -t "$work/source"
cat > "$work/bin/git" <<END
#!/bin/sh
[ "\$1 \$2" = "clone https://github.com/praveenperera/bloodcad" ] || { echo "test: no stand-in for git \$*" >&2; exit 1; }
cp -r "$work/source" bloodcad
END
cat > "$work/bin/sudo" <<'END'
#!/bin/sh
[ -x "$1" ] || { echo "test: sudo $1 is not there" >&2; exit 1; }
END
chmod +x "$work/bin/git" "$work/bin/sudo"

# turns the guide into one script. Blocks may be indented, as in a list
awk -v work="$work" '
  # the first one ends in another workspace
  FNR == 1 && NR > 1 { print "cd " work "/run/bloodcad" }
  /^ *```/ {
    if (open) {
      if (kind == "file") print "END_OF_FILE"
      open = 0
      next
    }
    open = 1; first = 1; indent = index($0, "`") - 1; lang = substr($0, indent + 4)
    kind = lang == "sh" ? "sh" : lang == "blood" ? "function" : lang == "" ? "output" : "unknown"
    if (kind == "unknown") { print "unknown block: " lang > "/dev/stderr"; failed = 1 }
    next
  }
  !open { next }
  { line = substr($0, indent + 1) }
  first && kind == "function" && line ~ /^namespace / {
    split(line, words, " "); kind = "file"
    program = "models/" words[2] "/main.blood"
    print "cat > " program " <<\"END_OF_FILE\""
  }
  # a test goes to the end of the program before it
  first && kind == "function" && line ~ /^test "/ { kind = "file"; print "cat >> " program " <<\"END_OF_FILE\"" }
  { first = 0 }
  kind == "sh" || kind == "file" { print line }
  kind == "function" { print line > (work "/functions") }
  kind == "output" { print line > (work "/output") }
  END { exit failed }
' docs/agents.md docs/recipes.md > "$work/guide.sh"

# a program that runs away stops before it takes the memory of the whole machine
( cd "$work/run"; ulimit -v 8000000; PATH="$work/bin:$PATH" timeout 300 sh -eu "$work/guide.sh" ) > "$work/log" 2>&1 ||
  { cat "$work/log"; echo "FAIL a command of the guide failed"; exit 1; }
while read -r line; do
  grep -qF -- "$line" "$work/log" || { cat "$work/log"; echo "FAIL the guide shows output that did not come: $line"; exit 1; }
done < "$work/output"

cd "$work/run/bloodcad"
for part in out/bitstand/bitstand.3mf out/bitstand/pictures/parts/stand.png out/stand.png out/bracket.png my-parts/out/mybox/mybox.3mf; do
  [ -s "$part" ] || { echo "FAIL the guide did not write $part"; exit 1; }
done
# the ends of the ranges, as the guide tells its readers to try
for values in "bits=1 bit=2 space=1.2 height=10 floor=5" "bits=12 bit=13 space=6 height=100 floor=0.8"; do
  # shellcheck disable=SC2086 # one word for each value
  ( ulimit -v 8000000; timeout 60 build/bitstand check $values ) || { echo "FAIL the example with $values"; exit 1; }
done
if build/check nofile.stl 2> refused; then echo "FAIL took a file that is not there"; exit 1; fi
grep -qx 'check: cannot read nofile.stl' refused

# every function in the guide makes a solid of the volume worked out by hand, except for the last two, which measure:
# a wedge of 90 mm from 2 to 20 mm high, a plate of 30 x 50 with a round hole of 9 mm and a slot of 4.5 mm,
# a rounded box of 60 x 40 x 30 without its inside, a rounded plate with 28 holes, one with a hole and its cone,
# a tube, and a sleeve
cp -r models/starter models/guide
rm models/guide/variants.json
sed -i 's/starter/guide/g' models/guide/package.blood
{
  echo "namespace guide"
  cat "$work/functions"
  cat <<'END'
pub fn main() -> u8 { 0 }
fn volume_near(solid: cad.Solid, volume: f64) -> bool { (solid.volume() - volume).abs() < 0.003 * volume }
test "guide wedge" { assert volume_near(wedge()?, 29700.0) }
test "guide hanger" { assert volume_near(hanger()?, 4164.0) }
test "guide soft_box" { assert volume_near(soft_box()?, 11987.6) }
test "guide perforated" { assert volume_near(perforated()?, 10309.5) }
test "guide countersunk" { assert volume_near(countersunk()?, 4385.8) }
test "guide sleeve" { assert volume_near(sleeve()?, 4272.6) }
test "guide exact_tube" {
    let tube = exact_tube()?
    assert volume_near(tube, 764.1) && tube.thinnest_wall()? is .Some(wall) && wall.size < 0.8 && wall.size > 0.798
}
test "guide has_even_gap" {
    let base = cad.cut(cad.box(30.0, 20.0, 10.0)?, cad.box(26.0, 16.0, 10.0, .Corner(cad.v3(2.0, 2.0, 2.0)))?)?
    for (off, even) in [(0.0f64, true), (0.1, false)] {
        let lip = cad.box(25.6, 15.6, 5.0, .Corner(cad.v3(2.2 + off, 2.2, 6.0)))?
        let lid = cad.union(cad.box(30.0, 20.0, 2.0, .Corner(cad.v3(off, 0.0, 10.0)))?, lip)?
        assert has_even_gap(base, lid, 0.2, 2.0)? == even
    }
}
test "guide hole_spacing" {
    provide { std.sys.MemFs } {
        let plate = cad.box(40.0, 20.0, 3.0)?
        for x in [8.0f64, 29.5] { plate = cad.drill(plate, .{ at: cad.v3(x, 10.0, 0.0), radius: 2.5 })? }
        std.sys.Fs.write("plate.stl", plate.to_stl()?)?
        assert (hole_spacing("plate.stl")? - 21.5).abs() < 1e-4
    }
}
END
} > models/guide/main.blood
for name in $(sed -n 's/^fn \([a-z_]*\).*/\1/p' "$work/functions"); do
  grep -q "^test \"guide $name\"" models/guide/main.blood || { echo "FAIL no test for $name of the guide"; exit 1; }
done
blood test guide
echo "ok: docs/agents.md and docs/recipes.md work from the first command to the last"
