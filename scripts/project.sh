#!/usr/bin/env bash
# project.sh COMMAND ...: the commands of a project with designs of its own. bloodcad.sh in the project calls it, in that folder
set -euo pipefail

usage() {
  cat <<'END'
./bloodcad.sh new NAME [--skill]        starts a design in NAME/ from a box with a lid. --skill also adds a skill file for agents
./bloodcad.sh check NAME [VALUES]       builds it, checks all parts, and prints their sizes and what dbg gets
./bloodcad.sh test NAME                 runs its tests, and shows what dbg prints in one that fails
./bloodcad.sh ready NAME [VALUES]       everything before a print: lint, tests, all checks, the files with pictures, and OrcaSlicer
./bloodcad.sh view FILE [OPTIONS]       draws a part, such as: view out/NAME/parts/lid.stl --cut z=10 -o out/lid.png
./bloodcad.sh measure FILE [--faces]    the size of a part, its thinnest wall, and all its faces
./bloodcad.sh step FILE.step [BODY]     what is in the STEP file of a motor or bearing: sizes, holes, shafts and where they are
./bloodcad.sh calibrate [rod=MM]        the files of the plate that measures your printer, for a printer.json
./bloodcad.sh guide WORDS               looks up a task, a call or an error, such as: guide snap fit, guide cad.fillet, guide 'FAIL overlap'
./bloodcad.sh blood ARGUMENTS           the Blood compiler
./bloodcad.sh update [COMMIT]           moves BloodCAD to the newest commit, or to this one

`ready` writes NAME/print/, or for a file of sizes a folder in it for each. When parts were renamed, removed or moved in the
list since the last time, it stops, because an OrcaSlicer project that reloads the files would mix them up. If there is no such
project, add --fresh. --no-slicer leaves out OrcaSlicer, which needs Docker.

VALUES are sizes such as width=80, and the other options of a model, such as --file sizes.json. A printer.json in this folder
is used by itself. To write a design, read bloodcad/docs/quick.md
END
}
say() { echo "$*" >&2; }
stop() { say "bloodcad: $*"; exit "${status:-2}"; }

# the compiler, and the programs that it needs from the system
# the compiler, and the programs that it needs from the system
install() {
  bloodcad/scripts/setup-blood.sh >"$logs/blood" 2>&1 || { cat "$logs/blood" >&2; status=1; stop "could not install Blood"; }
  if ! { command -v clang && { command -v ld.lld || command -v rustc; }; } >/dev/null; then
    local as=()
    [ "$(id -u)" = 0 ] || as=(sudo -n)
    say "installing clang and lld"
    "${as[@]}" bloodcad/scripts/setup-ubuntu.sh design >"$logs/system" 2>&1 || {
      tail -3 "$logs/system" >&2
      status=1; stop "Blood needs clang and lld. Run this, and then the same command again: sudo bloodcad/scripts/setup-ubuntu.sh design"
    }
  fi
}
setup() {
  install
  . bloodcad/scripts/env.sh
  mkdir -p build/db out
}
# from here on others may work beside this command. bloodcad.sh took the lock
share() { flock -s 9; }

# runs Blood with a cache of its own for each kind of work. Two builds with one cache cancel each other, so the second one waits
blood_in() {
  local db=build/db/$1
  shift
  (
    flock -n 6 || { say "waiting for another command that uses the same cache"; flock 6; }
    blood "$@" --db "$db"
  ) 6>"$db.lock"
}

# the design that a command is about
design() {
  name=${1:-}
  name=${name%/}
  [ -n "$name" ] || stop "which design? Usage: ./bloodcad.sh $verb NAME"
  [ -f "$name/package.blood" ] || stop "there is no design \"$name\" here. Start one with: ./bloodcad.sh new NAME"
}

new() {
  local name=$1 skill=${2:-}
  [ -z "$skill" ] || [ "$skill" = --skill ] || stop "usage: ./bloodcad.sh new NAME [--skill]"
  # the packages of BloodCAD keep their names, and a design needs one of its own
  if git -C bloodcad grep -qE "(^|[ {])name: \"$name\"" -- '*package.blood'; then stop "BloodCAD has a package named $name. Take another name"; fi
  # the lines come first, so that the question below knows about them
  touch .gitignore
  for line in /bloodcad/ /build/ /out/ .blood/; do grep -qxF "$line" .gitignore || echo "$line" >>.gitignore; done
  # git would leave the design out of a commit without a word
  if git check-ignore -q "$name/main.blood" 2>/dev/null; then stop "git ignores $name/, see .gitignore. Take another name"; fi
  setup
  # a package of one line shows whether Blood takes the name
  mkdir "$logs/name"
  echo "Package { name: \"$name\", version: \"0.1.0\" }" >"$logs/name/package.blood"
  printf 'namespace %s\n\nfn one() -> u64 { 1 }\n' "$name" >"$logs/name/main.blood"
  (cd "$logs/name" && blood check --db "$logs/name/db" >"$logs/check" 2>&1) || { head -3 "$logs/check" >&2; stop "Blood does not take the name $name. Take another name"; }

  local first=
  if [ ! -f workspace.blood ]; then
    first=1
    echo 'Workspace { members: ["bloodcad/cad", "bloodcad/check", "bloodcad/files", "bloodcad/print", "bloodcad/kit", "bloodcad/view", "bloodcad/examples/measure", "bloodcad/models/calibration"] }' >workspace.blood
  fi
  grep -q 'members: \["' workspace.blood || stop "workspace.blood has no line with members: [\"...\"], so $name cannot be added"
  # what stops halfway leaves nothing behind, so that the same command can run again
  for file in workspace.blood package.lock; do [ ! -f "$file" ] || cp "$file" "$logs/before-$file"; done
  [ -z "$first" ] || rm "$logs/before-workspace.blood"
  half=$name
  mkdir "$name"
  starter main.blood >"$name/main.blood"
  starter package.blood >"$name/package.blood"
  sed -i "s|members: \[\"|members: [\"$name\", \"|" workspace.blood
  blood pkg lock >"$logs/lock" 2>&1 || { cat "$logs/lock" >&2; status=1; stop "could not lock the packages"; }
  half=
  share
  if [ -n "$skill" ]; then
    for folder in .agents .claude; do mkdir -p "$folder/skills/bloodcad"; cp bloodcad/skills/bloodcad/SKILL.md "$folder/skills/bloodcad/SKILL.md"; done
  fi
  # the programs that every design needs come now, so that later only the design itself is left to build
  if [ -n "$first" ]; then
    say "building the first time, which takes about a minute"
    step checker checker
  fi
  check "$name"
  if [ -n "$first" ]; then
    for tool in view measure; do step "$tool" build "$tool"; done
    finish checker view measure >&2
    [ -z "$failed" ] || exit 1
  fi
  say
  say "$name/main.blood is a box with a lid. Turn it into your design, and look at the sizes with: ./bloodcad.sh check $name"
  say "Then, before a print: ./bloodcad.sh ready $name. Read bloodcad/docs/quick.md first, and look up the rest with: ./bloodcad.sh guide"
}
# a file of the starter with the name of the design
starter() { sed "s/starter/$name/g; s|\"../../|\"../bloodcad/|" "bloodcad/models/starter/$1"; }

# takes back a design that `new` did not finish
half=
undo() {
  [ -n "$half" ] || return 0
  rm -f "$half/main.blood" "$half/package.blood"
  rmdir "$half" 2>/dev/null || true
  local file
  for file in workspace.blood package.lock; do
    if [ -f "$logs/before-$file" ]; then cp "$logs/before-$file" "$file"; else rm -f "$file"; fi
  done
}

not_built() {
  cat "$logs/build" >&2
  echo "if the message does not say what to do: ./bloodcad.sh guide 'THE MESSAGE', or guide cad.NAME for a call with all options" >&2
  exit 1
}
build() { blood_in release build "$1.main" --release -o "build/$1"; }
# in the folder of BloodCAD, since the workspace of an older project does not list this program
build_step() {
  local project=$PWD
  (
    flock -n 6 || { say "waiting for another command that uses the same cache"; flock 6; }
    cd bloodcad
    blood build step.main --release -o "$project/build/step" --db "$project/build/db/step"
  ) 6>build/db/step.lock
}
# the measured printer of the person, once there is one
printer() { if [ -f printer.json ]; then case " $* " in *" --printer "*) ;; *) echo printer.json ;; esac; fi; }

# whether the design has a dbg outside of its tests, which a check does not run
prints() {
  find "$name" -name '*.blood' ! -name '*_tests.blood' -exec awk '
    /^test .*[^}]$/ { inside = 1 }
    !inside && !/^test / && /dbg\(/ { found = 1 }
    /^}/ { inside = 0 }
    END { exit !found }
  ' {} +
}

check() {
  design "$@"
  shift
  local own made=build/$name
  # only a dev build prints what dbg gets
  if prints; then
    made=build/$name-dev
    say "a dev build, which is slower, so that dbg prints"
    blood_in dev build "$name.main" --dev -o "$made" >"$logs/build" 2>&1 || not_built
  else
    build "$name" >"$logs/build" 2>&1 || not_built
  fi
  own=$(printer "$@")
  "$made" check "$@" ${own:+--printer "$own"}
}

# release runs a test up to ten times faster. dbg prints only in dev, so a failure runs there once more
run_tests() {
  blood_in test test "./$1" --release --timeout 300 2>&1 | tee "$logs/ran" && return
  # Blood refuses a package without tests like one that does not compile
  if grep -q 'refused : no matching tests' "$logs/ran"; then echo "note $1 has no tests, which would keep its sizes right when you change it"; return; fi
  echo
  echo "the same in a dev build, where dbg prints:"
  blood_in test-dev test "./$1" --dev --timeout 300 || true
  return 1
}

# runs a step in the background, and shows its output only when it fails
declare -A running=()
step() { local what=$1; shift; "$@" >"$logs/$what" 2>&1 & running[$what]=$!; }
failed=
finish() {
  local what
  for what; do
    [ -n "${running[$what]:-}" ] || continue
    if wait "${running[$what]}"; then echo "ok   $what"; else failed=1; echo "FAIL $what"; sed 's/^/     /' "$logs/$what"; fi
    unset "running[$what]"
  done
}
checker() { blood_in checker build check.main --release -o build/check; }
# what the last export of `ready` made. Its folder may also hold files of an earlier one, for other sizes
made() { sed -nE 's/^(wrote|unchanged) //p' "$logs/made" | sort; }
# the files for OrcaSlicer with every plate, one for each size
projects() { made | grep '\.3mf$' | grep -vE '/(assembly|plate-[0-9]+)\.3mf$'; }
parts() {
  local folder bad=
  while read -r folder; do build/check parts "$folder" || bad=1; done < <(made | sed -n 's|/parts\.json$||p')
  [ -z "$bad" ]
}
slicer() {
  local bed files
  command -v docker >/dev/null || { echo "OrcaSlicer runs in Docker, which is not here. Install it, or leave this step out with --no-slicer"; return 1; }
  # width, depth and height, in this order
  bed=$(grep -A 1 '"name": "bed_mm\.' "$(made | grep '/report\.json$' | head -1)" | sed -n 's/.*"value": \([0-9.]*\).*/\1/p' | paste -sd x)
  mapfile -t files < <(projects)
  bloodcad/verify/orca/check.sh ${bed:+--bed "$bed"} "${files[@]}"
}

# what decides about the files: the design without them, the printer, and files that the command line names
sources() {
  local file
  {
    find "$name" -path "$name/print" -prune -o -type f -print0 | sort -z | xargs -0 sha256sum
    for file in printer.json "${given[@]}"; do [ ! -f "$file" ] || sha256sum "$file"; done
  } | sha256sum
}
# a check that runs beside `ready` may build the design anew, so `ready` keeps the program that it checks
program() { blood_in release build "$name.main" --release -o "build/ready-files/$name-program"; }

ready() {
  design "$@"
  shift
  local given=() fresh=() slice=1 value own to new before
  for value; do
    case $value in
      --no-slicer) slice= ;;
      --fresh) fresh=(--fresh) ;;
      *) given+=("$value") ;;
    esac
  done
  setup
  share
  exec 8>"build/db/ready-$name.lock"
  flock -n 8 || { say "waiting for another ready of $name"; flock 8; }
  # no design can have this name, with its dash
  mkdir -p build/ready-files
  before=$(sources)
  step lint blood_in lint lint "$name"
  step tests run_tests "$name"
  step build program
  step checker checker
  finish build checker
  # other values are a trial, and an untouched starter is no design. Neither belongs into the files that a person prints.
  # a file of sizes does, since somebody wrote it for that
  local trial=
  [ ${#given[@]} = 0 ] || { [ ${#given[@]} = 2 ] && [ "${given[0]}" = --file ]; } || trial="with other values than the defaults"
  if starter main.blood | cmp -s - "$name/main.blood"; then trial="still the box of the starter"; fi
  # where the files go in the end. A trial keeps nothing from the one before it, but files that somebody changed
  to=$name/print
  if [ -n "$trial" ] || [ -z "$slice" ]; then to=out/$name; fresh=(--fresh); fi
  new=build/ready-files/$name
  if [ -z "$failed" ]; then
    rm -rf "${new:?}"
    mkdir -p "$new"
    # the parts keep their places from the last time, so the new files start from the old ones
    [ ! -d "$to" ] || cp -r "$to/." "$new"
    own=$(printer "${given[@]}")
    if "build/ready-files/$name-program" export --out "$new" "${fresh[@]}" "${given[@]}" ${own:+--printer "$own"} >"$logs/told" 2>"$logs/export"; then
      echo "ok   checks and files"
      cp "$logs/export" "$logs/made"
      cat "$logs/told"
      grep -vE '^(wrote|unchanged|removed) ' "$logs/export" || true
      step parts parts
      [ -z "$slice" ] || step OrcaSlicer slicer
    else
      failed=1
      echo "FAIL checks and files"
      cat "$logs/told"
      # the folder that the files are for, instead of the copy
      sed "s|$new|$to|g; s|export with --fresh|add --fresh to this command|" "$logs/export"
    fi
  fi
  finish lint tests parts
  grep '^note ' "$logs/tests" || true
  finish OrcaSlicer
  [ ! -f "$logs/OrcaSlicer" ] || grep -E '^(note|     .*: plate )' "$logs/OrcaSlicer" || true
  # the tests may have read another version than the build
  if [ "$before" != "$(sources)" ]; then failed=1; echo "FAIL $name/ or a file beside it changed while this ran. Run it again"; fi
  if [ -n "$failed" ]; then
    [ ! -f "$logs/made" ] || echo "The files that did not pass are in $new/, with their pictures"
    echo "NOT READY: see each FAIL above"
    exit 1
  fi

  # writes only files of its own, and refuses when somebody changed one of them
  "build/ready-files/$name-program" export --out "$to" "${fresh[@]}" "${given[@]}" ${own:+--printer "$own"} >/dev/null 2>"$logs/export" || { cat "$logs/export"; echo "NOT READY"; exit 1; }
  cp "$logs/export" "$logs/made"
  if [ -z "$trial" ] && [ -n "$slice" ]; then
    projects | sed 's/.*/READY: open & in OrcaSlicer/'
  elif [ -z "$slice" ]; then
    echo "NOT OPENED IN ORCASLICER, all else passed. The files are in $to/"
  else
    echo "ALL CHECKS PASSED for a trial, $trial. The files are in $to/, and nothing went into $name/print/"
  fi
  echo "Answer every WARN and note above, and look at the pictures:"
  made | grep '\.png$'
}

calibrate() {
  setup
  share
  exec 8>build/db/calibrate.lock
  flock -n 8 || { say "waiting for another calibrate"; flock 8; }
  build calibration >"$logs/build" 2>&1 || not_built
  # without the profile that it is there to find out
  build/calibration export --out out/calibration "$@"
  say "Print out/calibration/calibration.3mf and read it as bloodcad/docs/printers.md says. The numbers go into printer.json here"
}

updated() {
  if [ "$BLOODCAD_BEFORE" = "$(cat bloodcad.pin)" ]; then say "BloodCAD is at $BLOODCAD_BEFORE already"; return; fi
  setup
  blood pkg lock >"$logs/lock" 2>&1 || { cat "$logs/lock" >&2; status=1; stop "could not lock the packages"; }
  say "BloodCAD moved from $BLOODCAD_BEFORE to $(cat bloodcad.pin). To go back: ./bloodcad.sh update $BLOODCAD_BEFORE"
  blood_in lint check || { status=1; stop "your designs do not compile with this version. Fix them, or go back"; }
  say "Your designs still compile. Run ./bloodcad.sh ready NAME for each one before the next print"
}

[ -f bloodcad.pin ] && [ -e /proc/self/fd/9 ] || stop "run bloodcad.sh in the folder of your project instead"
logs=$(mktemp -d)
trap 'undo; rm -rf "${logs:?}"' EXIT
verb=${1:-help}
[ $# = 0 ] || shift
case $verb in
  new) new "$@" ;;
  check) setup; share; check "$@" ;;
  test) design "$@"; setup; share; run_tests "$name" ;;
  ready) ready "$@" ;;
  view | measure) setup; share; build "$verb" >"$logs/build" 2>&1 || not_built; "build/$verb" "$@" ;;
  step) setup; share; build_step >"$logs/build" 2>&1 || not_built; build/step "$@" ;;
  calibrate) calibrate "$@" ;;
  # it builds its own program, and does not read the packages of the project, which may have an error
  guide) install; share; BLOODCAD_GUIDE="./bloodcad.sh guide" bloodcad/scripts/guide.sh "$@" ;;
  blood) setup; share; exec 7>build/db/own.lock; flock 7; blood "$@" ;;
  update) updated ;;
  help | --help | -h) usage ;;
  *) usage >&2; stop "there is no command \"$verb\"" ;;
esac
