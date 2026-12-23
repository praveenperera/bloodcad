#!/bin/sh
# compiles the C++ bridge into cad/build/libbloodcad.so when its source is newer
set -eu
cd "$(dirname "$0")/.."
occt=.deps/root/usr
out=cad/build/libbloodcad.so
if [ "$out" -nt cad/bridge/bloodcad.cpp ] && [ "$out" -nt cad/bridge/bloodcad.h ] && [ "$out" -nt scripts/build-bridge.sh ]; then exit 0; fi
mkdir -p cad/build
# Blood 0.0.19 refuses rpath flags, so the library carries its full path as its name
c++ -std=c++20 -O2 -Wall -Wextra -fPIC -shared -fvisibility=hidden -Wl,--no-undefined,--as-needed \
  -isystem "$occt/include/opencascade" cad/bridge/bloodcad.cpp -o "$out.new" \
  -L"$occt/lib/x86_64-linux-gnu" -Wl,-rpath,'$ORIGIN/../../.deps/root/usr/lib/x86_64-linux-gnu',--disable-new-dtags \
  -Wl,-soname,"$PWD/$out" \
  -lTKDESTEP -lTKXSBase -lTKOffset -lTKBO -lTKMesh -lTKPrim -lTKTopAlgo -lTKShHealing \
  -lTKGeomAlgo -lTKBRep -lTKGeomBase -lTKG3d -lTKG2d -lTKMath -lTKernel
mv "$out.new" "$out"
