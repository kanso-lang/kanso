#!/bin/sh
# A chain whose steps each rebuild a large value measures it at every step,
# rather than waiting until the steps have made as much again.
set -e
line='                    if (floored) {'
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 1 ] || {
  echo "the wait after a second floor moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                    if (floored) {$/                    if (floored \&\& 0) {/' src/runtime/effects.c
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 0 ]
