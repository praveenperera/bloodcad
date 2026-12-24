#!/bin/sh
# only for a bloodcad.sh from before December 24, 2026, which hands over to this file. It has put the new bloodcad.sh in its
# place already, which starts again from the commit that the project was at
[ "${1:-}" != update ] || [ -z "${BLOODCAD_BEFORE:-}" ] || echo "$BLOODCAD_BEFORE" > bloodcad.pin
exec sh ./bloodcad.sh "$@"
