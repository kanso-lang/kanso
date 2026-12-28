#!/bin/sh
# When a loop starts over, malloc'd buffers whose headers belong to the loop
# move back to its own permreg so the rewind frees the dropped ones (#2698).
# Leaving them on the outer depth leaves dead buffers registered against freed
# arena headers.
set -e
line='        if (k_loop_holds(d, k_permreg_header(slot))) k_permreg_push(d, slot);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "k_loop_start_over's permreg pull moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if (k_loop_holds(d, k_permreg_header(slot))) k_permreg_push(d, slot);$/        if (0) k_permreg_push(d, slot);/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
