#!/bin/sh
# same.sh FOLDER: whether each system made the same files as the first one. FOLDER has a folder for each, as release/try.sh fills it
set -eu
# shellcheck source-path=SCRIPTDIR source=names.sh
. "$(dirname "$0")/names.sh"
if [ $# != 1 ]; then echo "usage: release/same.sh FOLDER" >&2; exit 2; fi
cd "$1"
first=${systems%% *}
failed=
for system in $systems; do
  # a folder that is not there or is empty agrees with nothing
  if [ -z "$(find "$system" -type f 2>/dev/null)" ]; then
    echo "FAIL $system: there are no files of it"
    failed=1
  elif [ "$system" != "$first" ]; then
    # names each file that is different, or that only one of them has
    if diff -rq "$first" "$system"; then echo "ok   $system: the same bytes as $first"; else failed=1; fi
  fi
done
[ -z "$failed" ] || { echo "FAIL the engine promises the same bytes on every system"; exit 1; }
