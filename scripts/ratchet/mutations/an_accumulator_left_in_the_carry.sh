#!/bin/sh
# A loop that grows a list in place takes it with its header still in the carry
# pair an outer loop moved it to, so the list grows into the lap the loop gives
# back at its next step.
set -e
line='    if (k_survives(p, NULL)) return v;'
[ "$(grep -cxF "$line" src/runtime/collections.c)" -eq 1 ] || {
  echo "the test for a header outside the arena moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if (k_survives(p, NULL)) return v;$/    if (p) return v;/' src/runtime/collections.c
[ "$(grep -cxF "$line" src/runtime/collections.c)" -eq 0 ]
