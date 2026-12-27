#!/bin/sh
# A rewind that copies something under its mark raises the mark, and the lap
# begins there. This leaves the lap beginning where it did.
set -e
line='    k_lap_at(k_arena, k_arena_left);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^    k_lap_at(k_arena, k_arena_left);$/d' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
