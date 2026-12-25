# shellcheck shell=sh disable=SC2034 # the names of this project for the scripts beside this file, which read it
product=FerusCAD
program=feruscad
repository=https://github.com/praveenperera/feruscad
# each program, and the package that makes it. The first one runs models, and the others judge, compare and draw files
programs="$program $program-check $program-compare $program-view"
packages="$program-cli $program-check $program-compare $program-view"
# the archives of a release have the names of the systems, and the first one makes the files that all others have to make too
systems="linux-x64 linux-arm64 macos-arm64 macos-x64 windows-x64"
