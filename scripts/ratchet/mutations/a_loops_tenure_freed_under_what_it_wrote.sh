#!/bin/sh
# What a loop tenured goes with the loop. A container that settled for the
# laps may still hold some of it when the loop ends, and this forgets to ask.
set -e
line='    int leaves = k_ten_blocks[d] || (k_reg_any_at(d) & K_REG_CELL);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    int leaves = k_ten_blocks\[d\] || (k_reg_any_at(d) & K_REG_CELL);$/    int leaves = 0;/' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
