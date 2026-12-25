#!/bin/sh
# A map's malloc'd pairs counted as bytes a stage would copy, though the stage
# leaves them where they are. A chain carrying a large map then takes it for too
# large to stage, and keeps every step's garbage.
set -e
line='            if (!k_survives_x(mp->pairs, m) && !k_buf_malloced(k_buf_of(mp->pairs)))'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the measure of a map's storage moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            if (!k_survives_x(mp->pairs, m) \&\& !k_buf_malloced(k_buf_of(mp->pairs)))$/            if (!k_survives_x(mp->pairs, m))/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
