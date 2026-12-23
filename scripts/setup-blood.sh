#!/bin/sh
# installs the pinned Blood release in BLOOD_HOME after checking its hash
set -eu
version=0.0.19
hash=1ed9c1a22f26a5de04901a0cd2ac4e5dc86fc74dc1151231d30cc01f88a1b9c8
home=${BLOOD_HOME:-$HOME/.local/opt/blood-$version}
if [ -x "$home/blood" ]; then echo "Blood is already in $home"; exit 0; fi
[ ! -e "$home" ] || { echo "setup: $home exists, but holds no blood program" >&2; exit 1; }
[ "$(uname -s) $(uname -m)" = "Linux x86_64" ] || { echo "setup: this Blood release needs Linux on x86_64" >&2; exit 1; }
mkdir -p "$(dirname "$home")"
work=$(mktemp -d "$home.XXXXXX")
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 --connect-timeout 15 -o "$work/blood.tar.gz" \
  "https://github.com/anomalyco/blood/releases/download/v$version/blood-$version-linux-x86_64.tar.gz"
echo "$hash  $work/blood.tar.gz" | sha256sum --check --quiet
mkdir "$work/blood"
tar -xzf "$work/blood.tar.gz" -C "$work/blood"
[ -x "$work/blood/blood" ] || { echo "setup: the Blood archive has no blood program" >&2; exit 1; }
# another project may have installed it in the meantime, which is as good
mv -T "$work/blood" "$home" 2>/dev/null || [ -x "$home/blood" ] || { echo "setup: cannot write $home" >&2; exit 1; }
echo "Blood $version is in $home"
