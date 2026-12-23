#!/bin/sh
# follows docs/start.md, docs/working.md, docs/recipes.md and docs/facts.md in a copy of the repository: runs their commands in order, builds
# the program that they make, and compares the output that they show. The other examples are in verify/docs
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT

# the guide fetches from the web and slices in Docker, which a test must not do. These stand in for it
mkdir "$work/bin" "$work/source" "$work/run"
git ls-files -z --cached --others --exclude-standard | xargs -0 cp --parents -t "$work/source"
in_source() { git -C "$work/source" -c user.name=test -c user.email=test@example.com -c commit.gpgsign=false "$@"; }
in_source init -q
in_source add -A
in_source commit -q -m "as it is now"
BLOODCAD_COMMIT=$(in_source rev-parse HEAD)
export BLOODCAD_COMMIT BLOODCAD_URL="file://$work/source"
cat > "$work/bin/curl" <<END
#!/bin/sh
address=https://raw.githubusercontent.com/praveenperera/bloodcad/master/
case "\$*" in "-fsSL \$address"*) cat "$work/source/\${2#"\$address"}" ;; *) echo "test: no stand-in for curl \$*" >&2; exit 1 ;; esac
# the old version of a part that the reader is said to have
ln -sf bloodcad/bracket.stl old-bracket.stl
END
printf '#!/bin/sh\n' > "$work/bin/docker"
cat > "$work/bin/sudo" <<'END'
#!/bin/sh
[ -x "$1" ] || { echo "test: sudo $1 is not there" >&2; exit 1; }
END
chmod +x "$work/bin/curl" "$work/bin/docker" "$work/bin/sudo"

# turns the guide into one script. Blocks may be indented, as in a list
awk -v work="$work" '
  # the first one may end in another folder
  FNR == 1 && NR > 1 { print "cd " work "/run/my-parts" }
  /^ *```/ {
    if (open) {
      if (kind == "file") print "END_OF_FILE"
      open = 0
      next
    }
    open = 1; first = 1; indent = index($0, "`") - 1; lang = substr($0, indent + 4)
    kind = lang == "sh" ? "sh" : lang == "blood" ? "example" : lang == "" ? "output" : "unknown"
    if (kind == "unknown") { print "unknown block: " lang > "/dev/stderr"; failed = 1 }
    next
  }
  !open { next }
  { line = substr($0, indent + 1) }
  first && kind == "example" && line ~ /^namespace / {
    split(line, words, " "); kind = "file"
    program = words[2] "/main.blood"
    print "cat > " program " <<\"END_OF_FILE\""
  }
  # a test goes to the end of the program before it
  first && kind == "example" && line ~ /^test "/ { kind = "file"; print "cat >> " program " <<\"END_OF_FILE\"" }
  { first = 0 }
  kind == "sh" || kind == "file" { print line }
  kind == "output" { print line > (work "/output") }
  END { exit failed }
' docs/start.md docs/working.md docs/recipes.md docs/facts.md > "$work/guide.sh"

# a program that runs away stops before it takes the memory of the whole machine
( cd "$work/run"; ulimit -v 16000000; PATH="$work/bin:$PATH" timeout 1800 sh -eu "$work/guide.sh" ) > "$work/log" 2>&1 ||
  { cat "$work/log"; echo "FAIL a command of the guide failed"; exit 1; }
while read -r line; do
  grep -qF -- "$line" "$work/log" || { cat "$work/log"; echo "FAIL the guide shows output that did not come: $line"; exit 1; }
done < "$work/output"

cd "$work/run/my-parts"
for part in bitstand/print/bitstand.3mf bitstand/print/pictures/parts/stand.png out/stand.png out/bracket.png; do
  [ -s "$part" ] || { echo "FAIL the guide did not write $part"; exit 1; }
done
# the ends of the ranges, as the guide tells its readers to try
for values in "bits=1 bit=2 space=1.2 height=10 floor=5" "bits=12 bit=13 space=6 height=100 floor=0.8"; do
  # shellcheck disable=SC2086 # one word for each value
  ( ulimit -v 8000000; timeout 60 build/bitstand check $values ) || { echo "FAIL the example with $values"; exit 1; }
done
# each of them alone, with the command that step 7 names
( ulimit -v 16000000; PATH="$work/bin:$PATH" timeout 300 ./bloodcad.sh check bitstand --ends ) || { echo "FAIL the example at the ends of its ranges"; exit 1; }
build/check over bloodcad/bracket.stl old-bracket.stl 0.001 > over || { cat over; echo "FAIL a part is not like itself"; exit 1; }
if build/check over bloodcad/bracket.stl bitstand/print/parts/stand.stl 0.1 > over; then echo "FAIL took a stand for a bracket"; exit 1; fi
# it has to say no because it measured, and not because a file is missing
grep -q "^first to second: " over || { echo "FAIL two parts were not compared"; exit 1; }
# the facts of a design in its project
echo "bodies 1" > stand.txt
build/check facts bitstand/print stand.txt || { echo "FAIL the facts of a design"; exit 1; }
# every kind of fact is in the guide as the program explains it, and the guide has no others
guide=bloodcad/docs/facts.md
build/check facts --kinds | sed '/^$/d' > kinds
while read -r line; do grep -qxF -- "$line" "$guide" || { echo "FAIL docs/facts.md lacks what check facts --kinds prints: $line"; exit 1; }; done < kinds
sed -n '/^| Line /,/^## Tolerances/p' "$guide" | grep '^|' | grep -vxFf kinds && { echo "FAIL docs/facts.md explains facts that check does not know"; exit 1; }
if bloodcad/build/check nofile.stl 2> refused; then echo "FAIL took a file that is not there"; exit 1; fi
grep -qx 'check: cannot read nofile.stl' refused
echo "ok: docs/start.md, docs/working.md, docs/recipes.md and docs/facts.md work from the first command to the last"
