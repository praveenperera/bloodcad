#!/bin/sh
# guide.sh WORDS ...: prints only what was asked, from the guides in docs/ and the comments in the source. It takes a task, a call,
# a section such as models.md#fits, or an error message. The program is guide/. This file only starts it, and builds it
# before that when it is missing or older than its source
set -eu
# the answers name this command the way somebody called it, also from a folder around BloodCAD
export BLOODCAD_GUIDE="${BLOODCAD_GUIDE:-$0}"
cd "$(dirname "$0")/.."
built=build/guide
is_ready() { [ -x "$built/guide" ] && [ -z "$(find guide -newer "$built/guide")" ]; }
if ! is_ready; then
  mkdir -p "$built"
  exec 9> "$built/lock"
  flock 9
  # another one may have built it in the meantime
  if ! is_ready; then
    # it is built from a copy, in a workspace and with a cache of its own. A design with an error stops every build in the
    # workspace of BloodCAD, and two commands with one cache stop each other
    rm -rf "$built/workspace"
    mkdir "$built/workspace"
    touch "$built/start"
    cp -r guide "$built/workspace/guide"
    echo 'Workspace { members: ["guide"] }' > "$built/workspace/workspace.blood"
    said=$(root=$PWD; cd "$built/workspace" && . "$root/scripts/env.sh" && blood build guide.main --dev -o ../new --db ../db 2>&1 9>&-) || {
      echo "$said" >&2
      echo "guide: could not build the lookup. The guides themselves are in $PWD/docs. In a clone, scripts/setup-blood.sh installs the compiler" >&2
      exit 2
    }
    # a change of the source during the build has to lead to another one
    touch -r "$built/start" "$built/new"
    mv "$built/new" "$built/guide"
  fi
  exec 9>&-
fi
exec "$built/guide" "$@"
