#!/bin/sh
# builds and runs an example: scripts/example.sh NAME [FOLDER] [ARGS]
set -eu
cd "$(dirname "$0")/.."
name=${1:?usage: scripts/example.sh NAME [FOLDER] [ARGS]}
folder=${2:-out/$name}
if [ $# -ge 2 ]; then shift 2; else shift; fi
./scripts/setup.sh
. ./scripts/env.sh
mkdir -p build
blood build "$name.main" --dev -o "build/$name"
"./build/$name" "$folder" "$@"
