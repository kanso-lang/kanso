#!/bin/sh
# A string with room to grow is copied when its loop rewinds the arena.
#
# Its storage is outside the arena, so the header alone has to move. Copying the
# storage makes a loop that joins onto a string under a map key quadratic.
set -e
line='return s->cap > 0 && s->len >= K_MOVE_MIN;'
[ "$(grep -cF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/return s->cap > 0 && s->len >= K_MOVE_MIN;/return 0 \&\& s->cap > 0 \&\& s->len >= K_MOVE_MIN;/' src/runtime/evacuate.c
if grep -qF "$line" src/runtime/evacuate.c; then exit 1; fi
