#!/bin/sh
# runs feature code in a copy of the repository where each Boolean also runs with nothing left out, and stops where the
# two results differ. This takes a few times as long as the same work without it
# scripts/test-both-ways.sh cad|kit|stress|features|simplify runs only that part
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
part=${1:-all}
case $part in all | cad | kit | stress | features | simplify) ;; *) echo "usage: scripts/test-both-ways.sh [cad|kit|stress|features|simplify]" >&2; exit 2 ;; esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git ls-files --cached --others --exclude-standard -- '*.blood' package.lock files fonts models docs |
  while IFS= read -r f; do if [ -e "$f" ]; then echo "$f"; fi; done | tar -c -T - | tar -x -C "$work"
cd "$work"
sed -i.bak 's/^const BOTH_WAYS: bool = false$/const BOTH_WAYS: bool = true/' cad/boolean.blood
grep -q '^const BOTH_WAYS: bool = true$' cad/boolean.blood
rm cad/boolean.blood.bak
wants() { [ "$part" = all ] || [ "$part" = "$1" ]; }
for p in cad kit stress; do if wants $p; then BLOOD_TEST_TIMEOUT_MS=600000 blood test $p; fi; done
if wants features || wants simplify; then blood build stress.main --release -o st; fi
if wants features; then
  # Booleans of skins, sweeps and drawings on shapes that tend to break them
  for f in "arrays all 1 400" "pockets all 1 40" "wide-pockets all 1 40" "skins all 1 40" "shadows all 1 100" "sweeps 1 60" "ducts 1 60" \
    "necks 1 60" "plates all 0.1 15" "springs 1 30" "pipes 1 60" "grilles 12" "strokes"; do
    echo "== $f"
    ./st $f > log || { cat log; exit 1; }
  done
fi
# status 1 says that the judge found a flaw of its own in a result, which is not for this test
if wants simplify; then ./st simplify all 1000 12 || [ $? = 1 ]; fi
echo "ok: every Boolean gave the same result with nothing left out"
