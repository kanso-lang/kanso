#!/bin/sh
# A map older than the loop is written on its last lap with a list built around
# a carried value. Two things keep that value. The pop asks whether the map's
# slots survive the beat being popped, and it walks every container written in
# place on its way out. Either alone is enough, so this takes both: the pop
# stops at the map, and the carried value under the list stays in storage the
# next loop writes over.
set -e
prune='            && k_interior_survives(v, p, cp->fresh ? cp->fresh : cp->mark)) return v;'
walk='            if (written) k_pend_leave_pair((int)d, &cp);'
for line in "$prune" "$walk"; do
  [ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
    echo "the pop's prune or its walk moved; this mutation needs rewriting" >&2
    exit 1
  }
done
sed -i 's/cp->fresh ? cp->fresh : cp->mark/cp->mark/' src/runtime/evacuate.c
sed -i 's/^            if (written) k_pend_leave_pair((int)d, &cp);$/            (void)k_pend_leave_pair;/' src/runtime/evacuate.c
[ "$(grep -cxF -e "$prune" -e "$walk" src/runtime/evacuate.c)" -eq 0 ]
