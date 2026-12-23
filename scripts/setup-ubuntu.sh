#!/bin/sh
# setup-ubuntu.sh [design]: installs the Ubuntu packages that building and testing need, as root. With `design` only those for
# designs of your own, without npm
set -eu
only=${1:-}
. /etc/os-release
case "$ID $VERSION_ID" in
  "ubuntu 24.04" | "ubuntu 26.04") ;;
  *) echo "setup: this needs Ubuntu 24.04 or 26.04, not $PRETTY_NAME" >&2; exit 1 ;;
esac
[ "$(id -u)" = 0 ] || { echo "setup: run this with sudo" >&2; exit 1; }
# Blood compiles with clang and links with ld.lld
set -- ca-certificates clang curl git lld
# a machine that has npm already, such as a hosted runner, keeps its own
[ "$only" = design ] || command -v npm >/dev/null || set -- "$@" npm
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends "$@"
