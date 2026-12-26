#!/bin/sh
# A lazy cell's answer sits in storage a loop's rewind takes back, and the loop
# hands the same addresses out again. Without the count of laps the next read
# takes whatever the lap wrote there for the answer.
set -e
line='        if (k_memo_lapped[d] > t->lap) return 0;'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the at-risk test moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/if (k_memo_lapped\[d\] > t->lap) return 0;/if (t->lap < 0) return 0;/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
