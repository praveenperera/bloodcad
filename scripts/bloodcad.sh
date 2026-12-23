#!/bin/sh
# bloodcad.sh: designs for 3D printing with BloodCAD, in a folder of your own. Run it without arguments for help
# in an empty folder: curl -fsSL https://raw.githubusercontent.com/praveenperera/bloodcad/master/scripts/bloodcad.sh | sh -s -- new NAME
# it fetches the commit in bloodcad.pin into bloodcad/ and hands over to scripts/project.sh there. Everything runs from main,
# so a download that stops halfway runs nothing
set -eu
# so that a-z is only those 26 letters
export LC_ALL=C

stop() { echo "bloodcad: $*" >&2; exit "${status:-2}"; }

# refuses a name that cannot work before anything is downloaded. project.sh asks the compiler too
check_name() {
  case $1 in
    '' | [!a-z]* | *[!a-z0-9]*) stop "\"$1\" cannot be the name of a design. Take one word of lowercase letters and digits that starts with a letter, such as bitstand" ;;
    std | bloodcad | build | out | db | assembly) stop "$1 is taken by Blood, or by a file or folder of the project. Take another name" ;;
  esac
  case " $keywords " in *" $1 "*) stop "$1 is a word of the language Blood, so it cannot be the name of a design. Take another name" ;; esac
  [ ! -e "$1" ] || stop "$1 is there already. Take another name, or change $1/main.blood"
}
keywords="break const continue else ensures enum false fn for if let loop match move mut namespace priv region requires return self struct test true while"

# puts bloodcad/ at a commit, without touching changes that somebody made there
fetch() {
  [ -d bloodcad/.git ] || { [ ! -e bloodcad ] || stop "bloodcad/ is there, but is no copy that git made. Move it away"; git init -q bloodcad; }
  changed=$(git -C bloodcad status --porcelain)
  [ -z "$changed" ] || { status=1; stop "bloodcad/ has changes of its own, so it is not the fixed commit. Move them away, for example with \`git -C bloodcad stash -u\`:
$changed"; }
  [ "$(git -C bloodcad rev-parse -q --verify HEAD || true)" != "$1" ] || return 0
  if ! git -C bloodcad cat-file -e "$1^{commit}" 2>/dev/null; then
    echo "fetching BloodCAD $1" >&2
    git -C bloodcad fetch -q --depth 1 "$url" "$1" || { status=1; stop "could not fetch commit $1 from $url"; }
  fi
  git -C bloodcad -c advice.detachedHead=false checkout -q --detach "$1"
}

newest() {
  found=$(git ls-remote "$url" HEAD | cut -f 1)
  is_commit "$found" || { status=1; stop "could not ask $url for its newest commit"; }
  echo "$found"
}
is_commit() { printf %s "$1" | grep -qxE '[0-9a-f]{40}'; }

# git and curl come first, since they fetch everything else
tools() {
  missing=
  for tool in git curl; do command -v "$tool" >/dev/null || missing="$missing $tool"; done
  [ -n "$missing" ] || return 0
  if [ "$(id -u)" != 0 ] || ! command -v apt-get >/dev/null; then status=1; stop "this needs$missing. On Ubuntu: sudo apt-get install -y$missing"; fi
  echo "installing$missing" >&2
  # shellcheck disable=SC2086 # one word for each package
  { apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends ca-certificates $missing; } >/dev/null
}

main() {
  # a project is the folder with bloodcad.pin, from wherever its own script is called
  case $0 in */*) if [ -f "${0%/*}/bloodcad.pin" ]; then cd "${0%/*}"; fi ;; esac
  url=${BLOODCAD_URL:-https://github.com/praveenperera/bloodcad}
  verb=${1:-help}
  [ "$verb" != new ] || { [ $# -ge 2 ] || stop "usage: bloodcad.sh new NAME [--skill]"; check_name "$2"; }
  # commands may run at the same time. One that moves BloodCAD or adds a design waits until it is alone, and the others
  # wait for it. project.sh keeps the lock, which is on the folder itself, so that no file of it stays behind
  exec 9< .
  here=$(cat bloodcad.pin 2>/dev/null || true)
  if [ "$verb" = new ] || [ "$verb" = update ] || [ "$(git -C bloodcad rev-parse -q --verify HEAD 2>/dev/null || true)" != "$here" ]; then turn=-x; else turn=-s; fi
  flock -n "$turn" 9 || { echo "waiting for another command in this folder" >&2; flock "$turn" 9; }
  [ "$verb" != new ] || check_name "$2"
  if [ -f bloodcad.pin ]; then
    pin=$(cat bloodcad.pin)
    is_commit "$pin" || stop "bloodcad.pin needs one full commit of 40 hex digits"
  else
    [ "$verb" = new ] || stop "there is no project here. Start one with a first design: bloodcad.sh new NAME"
    [ ! -e workspace.blood ] || stop "there is a workspace.blood of another project here. Use a folder of its own"
    pin=
  fi
  tools
  before=$pin
  if [ "$verb" = update ]; then
    pin=${2:-$(newest)}
    is_commit "$pin" || stop "usage: bloodcad.sh update [COMMIT], with a full commit of 40 hex digits. Without one it takes the newest"
  fi
  [ -n "$pin" ] || pin=${BLOODCAD_COMMIT:-$(newest)}
  fetch "$pin"
  if [ ! -f bloodcad/scripts/project.sh ]; then
    [ -z "$before" ] || fetch "$before"
    status=1; stop "commit $pin is from before this script, so it cannot be used with it"
  fi
  # another command may read these at the same time, so they change only when they have to, and by a move
  put() { mv "$1.$$" "$1"; }
  if ! cmp -s bloodcad/scripts/bloodcad.sh bloodcad.sh; then
    cp bloodcad/scripts/bloodcad.sh "bloodcad.sh.$$" && chmod +x "bloodcad.sh.$$" && put bloodcad.sh
  fi
  if [ "$pin" != "$before" ]; then echo "$pin" > "bloodcad.pin.$$" && put bloodcad.pin; fi
  BLOODCAD_BEFORE=$before exec bash bloodcad/scripts/project.sh "$@"
}

main "$@"
