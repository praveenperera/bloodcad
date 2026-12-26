#!/bin/sh
# pack.sh TARGET SYSTEM: builds the programs of a release and packs them with their papers into target/pack, as in
# release/pack.sh x86_64-unknown-linux-musl linux-x64. With TAG set, only if that is the tag of this version
set -eu
cd "$(dirname "$0")/.."
# shellcheck source-path=SCRIPTDIR source=names.sh
. release/names.sh
stop() { echo "pack: $*" >&2; exit 1; }
[ $# = 2 ] || stop "usage: release/pack.sh TARGET SYSTEM"
target=$1 system=$2
case " $systems " in *" $system "*) ;; *) stop "there is no system $system in release/names.sh" ;; esac

papers() { cargo run --quiet --locked --package "$program-release" -- "$@"; }
version=$(papers version --tag "${TAG:-}")
commit=$(git rev-parse HEAD)
# the README in the archive names the commit
[ -z "$(git status --porcelain)" ] || stop "there are changes that are in no commit:
$(git status --short)"

# only the names of functions stay in the programs, as nobody has the files with their lines
export CARGO_PROFILE_RELEASE_DEBUG=none CARGO_PROFILE_RELEASE_STRIP=debuginfo
# macOS 11 is the first one for the chips of Apple
export MACOSX_DEPLOYMENT_TARGET=11.0
# without it, a program needs a library of Microsoft that not every Windows has
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static"
set --
for package in $packages; do set -- "$@" --package "$package"; done
cargo build --locked --release --target "$target" "$@"

name=$program-$version-$system
rm -rf "target/pack/$name"*
papers papers --target "$target" "$@" --value "product=$product" --value "program=$program" --value "version=$version" \
  --value "repository=$repository" --value "commit=$commit" --value "target=$target" --value "compiler=$(rustc --version)" \
  "target/pack/$name"
for one in $programs; do
  case $system in windows-*) one=$one.exe ;; esac
  cp "target/$target/release/$one" "target/pack/$name/"
done
cd target/pack
case $system in
  # the tar of Windows itself, since the one of Git makes no zip files
  windows-*) "$SYSTEMROOT/System32/tar.exe" -a -cf "$name.zip" "$name" ;;
  # without the second files that macOS makes for its own marks
  *) COPYFILE_DISABLE=1 tar -czf "$name.tar.gz" "$name" ;;
esac
rm -rf "$name"
ls -l "$name"*
