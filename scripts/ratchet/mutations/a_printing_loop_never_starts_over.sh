#!/bin/sh
# A printing loop that fills and drops large lists starts over when what it
# holds passes its threshold (#2698). Returning 0 from k_loop_due leaves every
# dropped list's storage alive until the loop ends.
set -e
line='    return !lp->pinned && k_loop_bytes(d) >= lp->due;'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "k_loop_due's condition moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    return !lp->pinned && k_loop_bytes(d) >= lp->due;$/    return 0;/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
