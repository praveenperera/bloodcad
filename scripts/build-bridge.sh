#!/bin/sh
# compiles each file in cad/bridge whose source, headers or flags changed, and links cad/build/libbloodcad.so
set -eu
cd "$(dirname "$0")/.."
occt=.deps/root/usr
objects=cad/build/objects
out=cad/build/libbloodcad.so
mkdir -p "$objects"

# succeeds when the object of a source is older than anything it was made from
stale() {
  [ -e "$objects/$1.o" ] && [ -e "$objects/$1.d" ] || return 0
  for input in scripts/build-bridge.sh $(sed 's/^[^:]*://; s/\\$//' "$objects/$1.d"); do
    if [ ! -e "$input" ] || [ "$input" -nt "$objects/$1.o" ]; then return 0; fi
  done
  return 1
}

names=$(for source in cad/bridge/*.cpp; do basename "$source" .cpp; done)
changed=$(for name in $names; do if stale "$name"; then echo "$name"; fi; done)
if [ -n "$changed" ]; then
  # an object appears only after its compile succeeds, so a failed file stays stale
  echo "$changed" | xargs -P "$(nproc)" -I{} sh -c '
    c++ -std=c++20 -O2 -Wall -Wextra -fPIC -fvisibility=hidden -MMD -MF "$1/$2.d" \
      -isystem "$3/include/opencascade" -c "cad/bridge/$2.cpp" -o "$1/$2.new" && mv "$1/$2.new" "$1/$2.o"
  ' sh "$objects" {} "$occt"
fi

# a removed source or a moved folder also needs a new link
made_from="$PWD $names"
if [ -z "$changed" ] && [ -e "$out" ] && [ "$(cat "$objects/linked" 2>/dev/null)" = "$made_from" ]; then exit 0; fi
# --as-needed drops the libraries that no area uses yet.
# Blood 0.0.19 refuses rpath flags, so the library carries its full path as its name
c++ -shared -Wl,--no-undefined,--as-needed $(for name in $names; do echo "$objects/$name.o"; done) -o "$out.new" \
  -L"$occt/lib/x86_64-linux-gnu" -Wl,-rpath,'$ORIGIN/../../.deps/root/usr/lib/x86_64-linux-gnu',--disable-new-dtags \
  -Wl,-soname,"$PWD/$out" \
  -lTKDESTEP -lTKDEIGES -lTKDESTL -lTKDEGLTF -lTKDEOBJ -lTKDEPLY -lTKDE -lTKRWMesh -lTKXCAF -lTKVCAF -lTKCAF -lTKLCAF \
  -lTKCDF -lTKXSBase -lTKHLR -lTKFeat -lTKFillet -lTKOffset -lTKBool -lTKBO -lTKMesh -lTKPrim -lTKShHealing \
  -lTKTopAlgo -lTKGeomAlgo -lTKBRep -lTKGeomBase -lTKG3d -lTKG2d -lTKMath -lTKernel
mv "$out.new" "$out"
printf '%s' "$made_from" > "$objects/linked"
