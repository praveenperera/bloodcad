#!/bin/sh
# refuses a type marked `pub` that has no `std.Show`, because `dbg` cannot print it
set -eu
cd "$(dirname "$0")/.."
# types of `cad` that are a whole shape, a long list or steps to a shape. They would print pages of numbers, so neither
# they nor the types of `cad` that hold one need `std.Show`
long='Solid Mesh Field HeightMap Topology Font Fonts Implicit Graded NearSurface FreeSurface FreePatch Skin AssemblyNode
Mates Motion PartPath ChosenEdges ChosenFaces FaceFinder EdgeFinder FeatureFinder VertexFinder LoopFinder CornerFinder'
# types of `cad` and `files` whose derived text prints a list, since that has no more than a few members
brief='DirectionRules FaceNameError JointTravel MateFailure'
found=$(git ls-files -z --cached --others --exclude-standard 'cad/*.blood' 'kit/*.blood' 'check/*.blood' 'print/*.blood' 'files/*.blood' | xargs -0 awk '
  # the types of the fields that a declaration has, up to the line that ends it. The names of variants and fields and the
  # default values are no types
  function fields(line,   word, before, deep, out) {
    sub(/\/\/.*/, "", line)
    gsub(/ = [^,}]*/, "", line)
    while (match(line, /[A-Za-z0-9_]+|[^ \t]/)) {
      word = substr(line, RSTART, RLENGTH)
      line = substr(line, RSTART + RLENGTH)
      if (word ~ /^[(<\[]$/) deep++
      if (word ~ /^[)>\]]$/) deep--
      if (word ~ /^[A-Z]/ && (deep || before == ":")) out = out " " word
      before = word
    }
    print "holds\t" name "\t" out
  }
  FNR == 1 { split(FILENAME, at, "/"); shown = 0; name = "" }
  FILENAME ~ /_tests\.blood$|^print\/(pack|example)\// { next }
  name != "" { fields($0); if (/^}/) name = ""; next }
  match($0, /^impl std\.Show for [A-Za-z0-9_]+/) { split(substr($0, RSTART, RLENGTH), w, " "); print "shown\t" at[1] "/" w[4]; next }
  /^\/\// { next }
  /^@/ && !/ (struct|enum) / { if (/@derive\([^)]*std\.Show/) shown = 1; next }
  match($0, /^(@derive\([^)]*\) )?pub [a-z ]*(struct|enum) [A-Za-z0-9_]+/) {
    n = split(substr($0, RSTART, RLENGTH), w, " ")
    print (shown || /^@derive\([^)]*std\.Show/ ? "shown" : "type") "\t" at[1] "/" w[n] "\t" FILENAME ":" FNR
    name = at[1] "/" w[n]
    if (shown || /^@derive\([^)]*std\.Show/) print "derived\t" name "\t" FILENAME ":" FNR
    fields(substr($0, RSTART + RLENGTH))
    if (/}[ \t]*$/) name = ""
  }
  { shown = 0 }
')
for t in print/Mesh cad/Tolerance; do echo "$found" | grep -q "^shown	$t\(	\|$\)" || { echo "FAIL cannot find $t"; exit 1; }; done
bad=$(echo "$found" | awk -F '\t' -v long="$long" -v brief="$brief" '
  BEGIN { n = split(long, w, " "); for (i = 1; i <= n; i++) free["cad/" w[i]] = named["cad/" w[i]] = 1 }
  BEGIN { n = split(brief, w, " "); for (i = 1; i <= n; i++) few[w[i]] = 1 }
  $1 == "derived" { derived[$2] = $3; next }
  $1 == "shown" { shown[$2] = 1; next }
  $1 == "holds" { held[$2] = held[$2] " " $3; next }
  { place[$2] = $3 }
  END {
    do {
      more = 0
      for (t in held) if (t ~ /^cad\// && !(t in free)) {
        n = split(held[t], w, " ")
        for (i = 1; i <= n; i++) if (("cad/" w[i]) in free && !(t in free)) { free[t] = 1; more = 1 }
      }
    } while (more)
    for (t in place) if (!(t in shown) && !(t in free)) print place[t] " " t " has no std.Show. Add @derive(std.Show), or write a short text if it holds long lists"
    for (t in derived) if (t ~ /^(cad|files)\// && (" " held[t] " ") ~ / Vec /) {
      split(t, w, "/")
      if (w[2] in few) used[w[2]] = 1
      else print derived[t] " " t " prints every member of a list. Write a text with `first_few`, as in cad/show.blood"
    }
    for (t in few) if (!(t in used)) print t " derives no text with a list, so take it off the list in scripts/test-show.sh"
    for (t in named) if (!(t in place)) print t " is not a type without std.Show, so take it off the list in scripts/test-show.sh"
  }')
[ -z "$bad" ] || { echo "FAIL dbg cannot print every public type:"; echo "$bad"; exit 1; }
echo "ok: dbg prints every public type of cad, kit, check, print and files, but for whole shapes and what holds one"
