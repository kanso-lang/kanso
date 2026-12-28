#!/bin/sh
# A map older than the loop is written on its last lap with a list built around
# a carried value. The pop walks every container written in place on its way
# out; dropping that walk leaves the carried value under the list in storage
# the next loop writes over.
set -e
walk='            if (written) k_pend_leave_pair((int)d, &cp);'
[ "$(grep -cxF "$walk" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the pop's walk moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            if (written) k_pend_leave_pair((int)d, &cp);$/            (void)k_pend_leave_pair;/' src/runtime/evacuate.c
[ "$(grep -cxF "$walk" src/runtime/evacuate.c)" -eq 0 ]
