#!/bin/sh
# draws pictures and compares them with the one in docs, byte for byte
# test.sh builds the programs and writes out/bassinet-170 first
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT

./build/view-example "$work/tray.png"
if ! cmp "$work/tray.png" docs/pictures/tray.png; then
  echo "FAIL the example looks different. If it should, look at it and run: build/view-example docs/pictures/tray.png"
  exit 1
fi

# a folder of printable parts, assembled and by plate
./build/view out/bassinet-170 -o "$work/assembled.png"
./build/view out/bassinet-170 --plate 2 -o "$work/plate.png"
if cmp -s "$work/assembled.png" "$work/plate.png"; then echo "FAIL the plate looks like the assembly"; exit 1; fi

# a file that is no mesh gives an error and no picture
echo "solid nothing" > "$work/empty.stl"
if ./build/view "$work/empty.stl" -o "$work/empty.png"; then echo "FAIL drew an empty mesh"; exit 1; fi
[ ! -e "$work/empty.png" ] || { echo "FAIL left a picture of an empty mesh"; exit 1; }

echo "ok: pictures are the same as before"
