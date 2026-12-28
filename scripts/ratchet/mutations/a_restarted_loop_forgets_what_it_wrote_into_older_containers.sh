#!/bin/sh
# When a loop starts over, k_loop_given_pends puts every older container the
# loop wrote into or repaired back onto k_pend so the stage finds their
# pointers into the loop's storage (#2698). Dropping it leaves dangling
# pointers in older containers after the loop rewinds.
set -e
line='    k_loop_given_pends(d);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "k_loop_given_pends call moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    k_loop_given_pends(d);$/    (void)d;/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
