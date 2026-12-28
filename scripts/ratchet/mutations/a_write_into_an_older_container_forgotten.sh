#!/bin/sh
# A write in place into a list or map older than the lap is remembered, so
# that the lap's rewind can move what was written first. This forgets it.
set -e
line='        if (k_live_keeps_place((const void*)(intptr_t)holder.payload, d)) k_pend_push(holder, d + 1, 1);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^        if (k_live_keeps_place((const void\*)(intptr_t)holder\.payload, d)) k_pend_push(holder, d + 1, 1);$/d' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
