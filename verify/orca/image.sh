#!/usr/bin/env bash
# image.sh: prints the name of the image with OrcaSlicer 2.5.4, and builds it on the first run, which downloads about 500 MB
set -eu
here=$(cd "$(dirname "$0")" && pwd)
# the tag follows the Dockerfile, so a change to it builds a new image
image=bloodcad-orca:2.5.4-$(sha256sum "$here/Dockerfile" | cut -c1-12)
docker image inspect "$image" >/dev/null 2>&1 || docker build -t "$image" - <"$here/Dockerfile" >&2
echo "$image"
