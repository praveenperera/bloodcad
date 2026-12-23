#!/usr/bin/env bash
# check.sh [FILE.3mf ...]: opens and slices sample files, or the given portable ones, with OrcaSlicer 2.5.4 in Docker
# the bed is 256 mm, so files for a larger one are refused
# the first run downloads about 500 MB to build the image. The check itself has no network, window or printer
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mounts=() names=()
for file; do
    # Docker would make a folder for a file that does not exist
    [ -f "$file" ] || { echo "$file is not a file" >&2; exit 2; }
    # a folder for each file, since two may have the same name
    name=/files/${#names[@]}/$(basename "$file")
    mounts+=(-v "$(realpath "$file"):$name:ro")
    names+=("$name")
done
# the tag follows the Dockerfile, so a change to it builds a new image
image=bloodcad-orca:2.5.4-$(sha256sum "$here/Dockerfile" | cut -c1-12)
docker image inspect "$image" >/dev/null 2>&1 || docker build -t "$image" - <"$here/Dockerfile"
exec docker run --rm --network none -v "$here/..:/check:ro" "${mounts[@]}" "$image" node /check/orca/check.ts "${names[@]}"
