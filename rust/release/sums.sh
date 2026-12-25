#!/bin/sh
# sums.sh FOLDER: writes SHA256SUMS for the archives in FOLDER, if there is exactly one for each system
set -eu
# shellcheck source-path=SCRIPTDIR source=names.sh
. "$(dirname "$0")/names.sh"
if [ $# != 1 ]; then echo "usage: release/sums.sh FOLDER" >&2; exit 2; fi
cd "$1"
stop() { echo "sums: $*" >&2; exit 1; }
set -- "$program"-*
[ $# -eq "$(echo "$systems" | wc -w)" ] || stop "$# archives for the systems $systems: $*"
for system in $systems; do
  set -- "$program"-*-"$system".*
  if [ $# != 1 ] || [ ! -s "$1" ]; then stop "no single archive for $system: $*"; fi
done
sha256sum "$program"-* > SHA256SUMS
cat SHA256SUMS
