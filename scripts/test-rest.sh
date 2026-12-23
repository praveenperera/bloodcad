#!/bin/sh
# refuses code in `cad` that changes the triangles or face numbers of a solid and leaves the mark that a Boolean gave it.
# The next Boolean would then not look at what changed
set -eu
cd "$(dirname "$0")/.."
files=$(git ls-files --cached --others --exclude-standard 'cad/*.blood' | grep -v '_tests\.blood$' | sort -u)
# `with_faces` takes the mark back. Names alone change nothing, as in the two exceptions
copies=$(grep -nE '(^|[^A-Za-z.])Solid \{.*\.\.[a-z]' $files | grep -v 'at_rest' |
  grep -vE '^cad/offset\.blood:[0-9]+: +Solid \{ faces, \.\.made \}$|faces: Faces \{ names: \[\], \.\.[a-z]+\.faces\.clone\(\) \}' || true)
[ -z "$copies" ] || { echo "FAIL use Solid.with_faces, or set at_rest:"; echo "$copies"; exit 1; }
# a function that writes into a solid has to say `at_rest = false`
writes=$(awk '
  function report() { if (open != "" && !rest) print open; open = ""; rest = 0 }
  FNR == 1 || /^}/ { report() }
  /\.at_rest = false/ { rest = 1 }
  /(^|[ {;])(s|p\.solid|solid|part|out|made)\.(points|corners|pair|faces\.of)(\[[^][]*\])? = / { open = FILENAME ":" FNR ": " $0 }
  END { report() }' $files)
[ -z "$writes" ] || { echo "FAIL set at_rest = false in the function of:"; echo "$writes"; exit 1; }
echo "ok: every change of a solid takes back that it is clean"
