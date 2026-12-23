#!/bin/sh
# checks that scripts/guide.sh builds its program by itself: beside a design with an error, for several calls at once, and again
# after a change of its source. verify/guide.ts checks the answers
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
fail() { echo "FAIL $*"; exit 1; }
git ls-files -z --cached --others --exclude-standard | xargs -0 cp --parents -t "$work"
cd "$work"
mkdir models/broken
echo 'nonsense {' > models/broken/package.blood
if [ -e models/broken ] && ( . scripts/env.sh; blood check models/broken ) > /dev/null 2>&1; then fail "the broken design is no error"; fi
for i in 1 2 3; do scripts/guide.sh cad.fillet > "said$i" 2>&1 & done
wait
for i in 1 2 3; do head -1 "said$i" | grep -q '^cad\.fillet(s: Solid' || { cat "said$i"; fail "no answer beside a design with an error"; }; done
# somebody may have put BloodCAD into a folder of a workspace
(cd .. && "${work##*/}/scripts/guide.sh" cad.fillet) > said
grep -q "^In the guides: ${work##*/}/scripts/guide\.sh features" said || { cat said; fail "its answer names another command than the one that was called"; }
before=$(stat -c %Y.%i build/guide/guide)
scripts/guide.sh cad.shell > /dev/null
[ "$(stat -c %Y.%i build/guide/guide)" = "$before" ] || fail "it was built again without a change"
sed -i 's/Nothing about/No word about/' guide/answer.blood
if scripts/guide.sh qqqq > said; then fail "a topic without an answer passed"; fi
grep -q '^No word about "qqqq"' said || { cat said; fail "it still runs the program of the old source"; }
echo 'nonsense {' >> guide/answer.blood
status=0
scripts/guide.sh cad.fillet > said 2> trouble || status=$?
[ "$status" = 2 ] && [ ! -s said ] && grep -q 'could not build the lookup' trouble || fail "a source that does not compile has to stop it, and gave $status"
echo "ok: the lookup builds itself, also beside a design with an error"
