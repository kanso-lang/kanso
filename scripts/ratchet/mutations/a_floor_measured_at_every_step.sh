#!/bin/sh
# A chain whose steps each rebuild a large value measures it at every step,
# rather than waiting until the steps have made as much again.
set -e
line='                    wait = floored ? K_FLOOR_WAIT(k_copy_size_spent) : 0;'
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 1 ] || {
  echo "the wait after a second floor moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                    wait = floored ? K_FLOOR_WAIT(k_copy_size_spent) : 0;$/                    wait = 0;/' src/runtime/effects.c
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 0 ]
