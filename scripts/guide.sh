#!/bin/sh
# guide.sh WORDS ...: prints only what was asked, from the guides in docs/ and the comments in the source. It takes a task, a call,
# a section such as models.md#fits, or an error message. It compiles nothing, so it also works while a design has errors
set -eu
export LC_ALL=C
GUIDE_NAME=${BLOODCAD_GUIDE:-$0}
cd "$(dirname "$0")/.."
GUIDE_ASKED=
for word; do GUIDE_ASKED="$GUIDE_ASKED$(printf '%s' "$word" | tr '\n\t' '  ')
"; done
export GUIDE_NAME GUIDE_ASKED
# ladder.md describes parts to make, and answers no question. Tests and private files hold no calls
pages=$(ls README.md docs/*.md | grep -v '^docs/ladder\.md$')
sources=$(ls cad/*.blood kit/*.blood print/*.blood view/*.blood files/*.blood check/*.blood | grep -v '_tests\.blood$')
# shellcheck disable=SC2086 # one word for each file
exec "${GUIDE_AWK:-awk}" -f scripts/guide.awk $pages $sources
