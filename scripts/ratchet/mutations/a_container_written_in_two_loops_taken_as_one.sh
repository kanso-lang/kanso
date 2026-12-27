#!/bin/sh
# The same container written again in the same loop is on the list already.
# This says so of one last written in another loop.
set -e
line='        if (last->written && last->settled == top && last->v.payload == holder.payload) return;'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if (last->written && last->settled == top && last->v\.payload == holder\.payload) return;$/        if (last->written \&\& last->v.payload == holder.payload) return;/' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
