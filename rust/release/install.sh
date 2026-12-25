#!/bin/sh
# install.sh [--version 0.1.0] [--to FOLDER]: puts the programs of a release into a folder of yours, on Linux and macOS. Without
# --version it takes the newest release, and without --to a hidden folder in your home with the name of the program
# It downloads one archive from GitHub, compares its checksum, tries the program, and only then puts the files in place. Nothing
# outside that folder changes, and nobody has to be an administrator. To remove it all, delete the folder
set -eu
# so that a-z is only those 26 letters
export LC_ALL=C

product=BloodCAD
program=bloodcad
repository=https://github.com/praveenperera/bloodcad

stop() { echo "install: $*" >&2; exit 1; }

# what this system is called in the names of the archives
system() {
  machine=$(uname -m)
  case $(uname -s) in
    Linux) kind=linux ;;
    Darwin)
      kind=macos
      # a shell that is made for Intel takes a Mac with a chip of Apple for one of Intel
      if [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then machine=arm64; fi
      ;;
    MINGW* | MSYS* | CYGWIN*) stop "this script is for Linux and macOS. $repository/blob/master/rust/docs/install.md says how it goes on Windows" ;;
    *) stop "there is no $product for $(uname -s). $repository/blob/master/rust/README.md says how to build it" ;;
  esac
  case $machine in
    x86_64 | amd64) echo "$kind-x64" ;;
    aarch64 | arm64) echo "$kind-arm64" ;;
    *) stop "there is no $product for a processor of the kind $machine, only for x86_64 and arm64" ;;
  esac
}

fetch() {
  if command -v curl >/dev/null; then
    curl -fsSL --proto '=https' --retry 3 --connect-timeout 15 -o "$2" "$1"
  elif command -v wget >/dev/null; then
    wget -q -O "$2" "$1"
  else
    stop "this needs curl or wget"
  fi
}

sum_of() {
  if command -v sha256sum >/dev/null; then
    sha256sum < "$1"
  elif command -v shasum >/dev/null; then
    shasum -a 256 < "$1"
  else
    stop "this needs sha256sum or shasum, to compare the checksum of what it downloads"
  fi
}

# everything runs from here, so a download of this script that stops halfway runs nothing
main() {
  version='' folder=''
  while [ $# -gt 0 ]; do
    if [ $# -lt 2 ] || [ -z "$2" ]; then stop "usage: install.sh [--version 0.1.0] [--to FOLDER]"; fi
    case $1 in
      --version)
        version=${2#v}
        [ -n "$version" ] || stop "$2 is no version, such as 0.1.0"
        ;;
      --to) folder=$2 ;;
      *) stop "usage: install.sh [--version 0.1.0] [--to FOLDER]" ;;
    esac
    shift 2
  done
  case $version in *[!0-9A-Za-z.-]*) stop "$version is no version, such as 0.1.0" ;; esac
  [ -z "${SUDO_USER:-}" ] || stop "run this without sudo. It only needs a folder of yours"
  if [ -z "$folder" ]; then
    [ -n "${HOME:-}" ] || stop "HOME is not set, so name a folder with --to"
    folder=$HOME/.$program
  fi
  case $folder in /*) ;; *) folder=$PWD/$folder ;; esac
  system=$(system)
  command -v tar >/dev/null || stop "this needs tar"

  # a folder with files of somebody else stays as it is, and one with an earlier version gets the new one
  made=''
  if [ ! -e "$folder" ]; then
    mkdir -p "$folder" || stop "cannot make the folder $folder"
    made=1
  elif [ ! -d "$folder" ]; then
    stop "$folder is there and is no folder. Take another one with --to"
  elif [ ! -e "$folder/$program" ]; then
    case $(ls -A "$folder") in
      '' | .new) ;;
      *) stop "$folder has other files in it. Take an empty or a new folder with --to" ;;
    esac
  fi
  work=$folder/.new
  mkdir "$work" || stop "cannot write there, or another install is running. If none is, delete $work"
  trap 'rm -rf "$work"; [ -z "$made" ] || rmdir "$folder" 2>/dev/null || true' EXIT
  trap 'exit 1' HUP INT TERM

  from=$repository/releases/latest/download
  [ -z "$version" ] || from=$repository/releases/download/v$version
  fetch "$from/SHA256SUMS" "$work/sums" || stop "cannot download $from/SHA256SUMS. Is there such a release, and a network?"
  # each line is a checksum and the name of an archive, which has the version in it
  if [ -n "$version" ]; then
    rest=$version
    escaped=''
    while :; do
      case $rest in
        *.*) escaped="${escaped}${rest%%.*}\\." ; rest=${rest#*.} ;;
        *) escaped="${escaped}${rest}" ; break ;;
      esac
    done
    line=$(grep -E "^[0-9a-f]{64}  $program-$escaped-$system\.tar\.gz\$" "$work/sums") ||
      stop "that release has nothing for $system. See $repository/releases"
  else
    line=$(grep -E "^[0-9a-f]{64}  $program-[0-9A-Za-z.-]+-$system\.tar\.gz\$" "$work/sums") ||
      stop "that release has nothing for $system. See $repository/releases"
  fi
  [ "$(printf '%s\n' "$line" | wc -l)" -eq 1 ] || stop "that release has more than one archive for $system"
  name=${line#*  }
  wanted=${line%% *}
  echo "downloading $name" >&2
  fetch "$from/$name" "$work/$name" || stop "cannot download $from/$name"
  found=$(sum_of "$work/$name")
  found=${found%% *}
  [ "$found" = "$wanted" ] || stop "$name has the checksum $found, and it should be $wanted. Nothing is installed. Try it again"

  tar -xzof "$work/$name" -C "$work" || stop "cannot unpack $name"
  new=$work/${name%.tar.gz}
  said=$("$new/$program" --version) || stop "$program does not run on this system. Nothing is installed"
  # the licences go first, since no program is to be without them
  for file in "$new"/*; do mv -f "$file" "$folder/"; done
  echo "$product is in $folder: $said"
  case :$PATH: in
    *":$folder:"*) ;;
    *) echo "To call it by its name, add this line to the start file of your shell, such as ~/.profile or ~/.zshrc:
  export PATH=\"$folder:\$PATH\"" ;;
  esac
}

main "$@"
