#!/bin/sh
# A node a stage settled below a loop's mark is out of that loop's reach, so
# the loop's later laps rewind without walking it. This mutation forgets the
# depth it was settled at, and every lap walks it again.
set -e
due='    if (e->written) return e->settled > d && k_keeps_place((const void*)(intptr_t)e->v.payload, d);'
none='    if (!k_pend_repairs && k_pend_deepest <= d) return 0;'
for line in "$due" "$none"; do
  grep -qxF "$line" src/runtime/evacuate.c || {
    echo "the settled test moved; this mutation needs rewriting" >&2
    exit 1
  }
done
sed -i 's/^    if (e->written) return e->settled > d && k_keeps_place/    if (e->written) return k_keeps_place/; /^    if (!k_pend_repairs && k_pend_deepest <= d) return 0;$/d' src/runtime/evacuate.c
if grep -qxF "$due" src/runtime/evacuate.c; then exit 1; fi
if grep -qxF "$none" src/runtime/evacuate.c; then exit 1; fi
