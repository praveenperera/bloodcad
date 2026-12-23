#!/bin/sh
# refuses a trait method with the name of an operation of Blood's system services, such as `read`. One of them makes
# Blood 0.0.19 check far more of its library for every program that uses a service (docs/design.md)
set -eu
cd "$(dirname "$0")/.."
. ./scripts/env.sh
taken=$(blood show std.sys.Fs std.sys.Stdio std.sys.Env std.sys.Clock std.tasks.Tasks | grep -oE '\bfn [A-Za-z0-9_]+' | sort -u)
echo "$taken" | grep -qx 'fn read' || { echo "FAIL cannot list the operations of the system services"; exit 1; }
found=$(git ls-files -z --cached --others --exclude-standard '*.blood' | xargs -0 awk '
  /^((pub|priv) )?trait / { inside = 1 }
  inside && match($0, /^ +fn [A-Za-z0-9_]+/) { name = substr($0, RSTART, RLENGTH); sub(/^ +/, "", name); print name "\t" FILENAME ":" FNR }
  /^}/ { inside = 0 }
')
echo "$found" | grep -q '^fn sizes	' || { echo "FAIL cannot find the methods of kit.Model"; exit 1; }
bad=$(echo "$found" | awk -F '\t' -v taken="$taken" 'BEGIN { n = split(taken, t, "\n"); for (i = 1; i <= n; i++) is[t[i]] = 1 } $1 in is')
[ -z "$bad" ] || { echo "FAIL these trait methods need another name, see docs/design.md:"; echo "$bad"; exit 1; }
echo "ok: no trait method has the name of a system operation"
