#!/bin/sh
# A loop that ends gives its pair of buffers to the next loop at its depth.
# This leaves an older container pointing into them.
set -e
line='            if (written) k_pend_leave_pair((int)d, &cp);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^            if (written) k_pend_leave_pair((int)d, &cp);$/d' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
