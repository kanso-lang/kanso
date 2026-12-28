#!/bin/sh
# A stage sizes everything it will copy before it copies. This leaves out
# what the written containers hold.
set -e
line='            if (k_pend_due(e, k_beat_depth - 1)) need += k_pend_size(e->v, m);'
[ "$(grep -cxF "$line" src/runtime/regions.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            if (k_pend_due(e, k_beat_depth - 1)) need += k_pend_size(e->v, m);$/            ;/' src/runtime/regions.c
if grep -qxF "$line" src/runtime/regions.c; then exit 1; fi
