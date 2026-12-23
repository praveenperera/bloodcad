#!/bin/sh
# fetches the pinned Ubuntu Open CASCADE packages and unpacks them in .deps, without root
set -eu
cd "$(dirname "$0")/.."
version=7.9.2+dfsg-4
rm -rf .deps
mkdir -p .deps/debs
cd .deps/debs
for part in foundation modeling-data modeling-algorithms ocaf data-exchange visualization; do
  apt-get download "libocct-$part-dev=$version" "libocct-$part-7.9=$version"
done
sha256sum --check --quiet ../../scripts/occt.sha256
for deb in *.deb; do dpkg -x "$deb" ../root; done
