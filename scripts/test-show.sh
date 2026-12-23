#!/bin/sh
# refuses a type marked `pub` that has no `std.Show`, because `dbg` cannot print it
set -eu
cd "$(dirname "$0")/.."
# these hold a type of `cad` that has no `std.Show` yet
waiting='kit/Going kit/Seam kit/PartOptions kit/SplitOptions kit/PartFact files/Svg files/SvgShape files/ThreeMf files/ThreeMfPart'
found=$(git ls-files -z --cached --others --exclude-standard 'kit/*.blood' 'check/*.blood' 'print/*.blood' 'files/*.blood' | xargs -0 awk '
  FNR == 1 { split(FILENAME, at, "/"); shown = 0 }
  FILENAME ~ /_tests\.blood$|^print\/(pack|example)\// { next }
  match($0, /^impl std\.Show for [A-Za-z0-9_]+/) { split(substr($0, RSTART, RLENGTH), w, " "); print "shown\t" at[1] "/" w[4]; next }
  /^\/\// { next }
  /^@/ && !/ (struct|enum) / { if (/@derive\([^)]*std\.Show/) shown = 1; next }
  match($0, /^(@derive\([^)]*\) )?pub [a-z ]*(struct|enum) [A-Za-z0-9_]+/) {
    n = split(substr($0, RSTART, RLENGTH), w, " ")
    print (shown || /^@derive\([^)]*std\.Show/ ? "shown" : "type") "\t" at[1] "/" w[n] "\t" FILENAME ":" FNR
  }
  { shown = 0 }
')
echo "$found" | grep -q '^shown	print/Mesh$' || { echo "FAIL cannot find the types of print"; exit 1; }
bad=$(echo "$found" | awk -F '\t' -v waiting="$waiting" '
  BEGIN { n = split(waiting, w, " "); for (i = 1; i <= n; i++) waits[w[i]] = 1 }
  $1 == "shown" { shown[$2] = 1; next }
  { place[$2] = $3 }
  END {
    for (t in place) if (!(t in shown) && !(t in waits)) print place[t] " " t " has no std.Show. Add @derive(std.Show), or write a short text if it holds long lists"
    for (t in waits) if (t in shown) print t " has std.Show now, so take it off the list in scripts/test-show.sh"
  }')
[ -z "$bad" ] || { echo "FAIL dbg cannot print every public type:"; echo "$bad"; exit 1; }
echo "ok: dbg prints every public type of kit, check, print and files$( [ -z "$waiting" ] || echo ", but for those that wait for cad" )"
