#!/bin/sh
# try.sh ARCHIVE FOLDER: installs an archive of release/pack.sh the way a user does, on the system that it is for, and runs each
# program in it. The files that they make are in FOLDER then, for release/same.sh
set -eu
[ $# = 2 ] || { echo "usage: release/try.sh ARCHIVE FOLDER" >&2; exit 2; }
stop() { echo "FAIL $*" >&2; exit 1; }
full() { (cd "$(dirname "$1")" && echo "$PWD/$(basename "$1")"); }
archive=$(full "$1")
mkdir -p "$2"
made=$(full "$2")
cd "$(dirname "$0")/.."
# shellcheck source=release/names.sh
. release/names.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

name=$(basename "$archive")
name=${name%.zip}
name=${name%.tar.gz}
system=
for one in $systems; do case $name in "$program"-*-"$one") system=$one ;; esac; done
[ -n "$system" ] || stop "$name is no archive of a system in release/names.sh"
version=${name#"$program-"}
version=${version%"-$system"}

# GitHub has no such release yet, so the installer gets this archive from a folder
mkdir "$work/server" "$work/tools"
cp "$archive" "$work/server/"
sum=$(if command -v sha256sum >/dev/null; then sha256sum < "$archive"; else shasum -a 256 < "$archive"; fi)
echo "${sum%% *}  $(basename "$archive")" > "$work/server/SHA256SUMS"
bin=$work/installed
case $system in
  windows-*)
    # the lines of docs/install.md, with another folder and a stand-in for the download
    cat > "$work/install.ps1" <<END
function Invoke-WebRequest(\$Uri, \$OutFile, [switch]\$UseBasicParsing) {
    Copy-Item (Join-Path '$(cygpath -w "$work/server")' (Split-Path \$Uri -Leaf)) \$OutFile -ErrorAction Stop
}
END
    awk '/^```powershell/ { on = 1; next } /^```/ && on { exit } on' docs/install.md |
      sed "s|\$folder = .*|\$folder = '$(cygpath -m "$bin")'|" >> "$work/install.ps1"
    grep -q "$(cygpath -m "$bin")" "$work/install.ps1" || stop "docs/install.md names no folder for Windows"
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$work/install.ps1")" || stop "the lines for Windows fail"
    ;;
  *)
    # shellcheck disable=SC2016 # its own arguments, and not those of this script
    printf '#!/bin/sh\nwhile [ $# -gt 1 ]; do case $1 in -o) shift; to=$1 ;; esac; shift; done\nexec cp "%s/${1##*/}" "$to"\n' \
      "$work/server" > "$work/tools/curl"
    chmod +x "$work/tools/curl"
    PATH="$work/tools:$PATH" sh release/install.sh --version "$version" --to "$bin"
    ;;
esac

for paper in LICENSE README.md NOTICES.md LICENSES.txt RUST-LIBRARY.html; do
  [ -s "$bin/$paper" ] || stop "$name has no $paper"
done

# what a program needs of its system, so that it also starts on an older one than this
for one in $programs; do
  case $system in
    linux-*)
      readelf -lW "$bin/$one" > "$work/needs"
      if grep INTERP "$work/needs"; then stop "$one needs the C library of its system"; fi
      ;;
    macos-*)
      otool -L "$bin/$one" | sed 1d > "$work/needs"
      if grep -vE '^[[:space:]]+(/usr/lib/|/System/)' "$work/needs"; then stop "$one needs a library that macOS does not have"; fi
      vtool -show-build "$bin/$one" | grep -E 'minos 11\.0|version 11\.0' || stop "$one needs a newer macOS than 11"
      ;;
    windows-*)
      if command -v objdump >/dev/null; then
        objdump -p "$bin/$one.exe" > "$work/pe"
        grep -i 'DLL Name:' "$work/pe" > "$work/needs"
        if grep -qi vcruntime "$work/needs"; then stop "$one needs a library that Windows does not have"; fi
      elif command -v dumpbin >/dev/null; then
        MSYS_NO_PATHCONV=1 dumpbin -nologo -dependents "$(cygpath -w "$bin/$one.exe")" > "$work/needs"
        if grep -qi vcruntime "$work/needs"; then stop "$one needs a library that Windows does not have"; fi
      elif grep -qai vcruntime "$bin/$one.exe"; then
        stop "$one needs a library that Windows does not have"
      fi
      ;;
  esac
done

said=$("$bin/$program" --version)
[ "$said" = "$program $version" ] || stop "$name says that it is $said"
# the box is what everybody starts with. The others have what differs first between systems: curves, turns, letters and sweeps
for model in starter channel nameplate bassinet; do
  echo "== $model"
  "$bin/$program" check "models/$model.bcad" || stop "$model does not hold"
  "$bin/$program" export "models/$model.bcad" --out "$made/$model" --step "$made/$model.step" || stop "$model has no files"
  "$bin/$program-check" parts "$made/$model" || stop "the files of $model"
  "$bin/$program-view" "$made/$model" --out "$made/$model.png" || stop "$model has no picture"
done
# a program that finds a difference where there is one, and none where there is none
exports() { "$bin/$program-compare" exports "$1" "$2" --surface any --precision 0.01 --bounds 0.001 --center 0.01 --volume 0.05 --area 0.1 \
  --pose any --settings any --faces any --bytes same > "$work/compared"; }
exports "$made/starter" "$made/starter" || { cat "$work/compared"; stop "an export differs from itself"; }
found=0
exports "$made/starter" "$made/nameplate" || found=$?
[ $found = 1 ] || stop "two models that differ compare with status $found"
echo "ok   $name"
