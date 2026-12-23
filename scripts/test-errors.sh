#!/bin/sh
# refuses an error type of `cad` that a model of the kit may not pass on, because it is not in `Builder.build`
set -eu
cd "$(dirname "$0")/.."
# these come from writing files and naming parts in them, which a model does not do
elsewhere='NameError StlError'
known=$(sed -n '/fn build(chosen/,/^    }/p' kit/model.blood | grep -oE 'cad\.[A-Za-z]+' | sed 's/^cad\.//')
echo "$known" | grep -qx ShapeError || { echo "FAIL cannot find the errors of Builder.build"; exit 1; }
found=$(git ls-files -z --cached --others --exclude-standard 'cad/*.blood' | xargs -0 grep -hoE '^(@derive\([^)]*\) )?pub (enum|struct) [A-Za-z]*(Error|Fault|Failure)\b' | grep -oE '[A-Za-z]+$' | sort -u)
bad=$(for name in $found; do echo "$known $elsewhere" | tr ' ' '\n' | grep -qx "$name" || echo "cad.$name"; done)
[ -z "$bad" ] || { echo "FAIL add these to Builder.build in kit/model.blood and to kit/attempt.blood:"; echo "$bad"; exit 1; }
echo "ok: a model may pass on every error of cad"
