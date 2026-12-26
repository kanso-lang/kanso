#!/bin/sh
# A map older than the loop is written on its last lap with a list built around
# a carried value. The pop asks whether the map's slots survive the beat being
# popped; asked whether they are in the arena at all, it stops at the map, and
# the carried value under the list stays in storage the next loop writes over.
set -e
line='            && k_interior_survives(v, p, cp->fresh ? cp->fresh : cp->mark)) return v;'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the pop's prune moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/cp->fresh ? cp->fresh : cp->mark/cp->mark/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
