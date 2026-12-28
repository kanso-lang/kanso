#!/bin/sh
# A lazy cell can answer with a string another cell worked out in a loop
# further out. Asked only about the innermost loop, the cell keeps it for good,
# and the outer loop's next lap writes over it.
set -e
line='    return (!k_memo_met && !k_loops_raised) || k_survives(p, k_loop_mark(0));'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the test on outer loops moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/return (!k_memo_met && !k_loops_raised) || k_survives(p, k_loop_mark(0));/return 1;/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
