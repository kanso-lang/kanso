#!/bin/sh
# A map's sorted view keeps a second run beside it. Moving a map's entries
# frees both, and this frees one.
set -e
line='                k_map_view_free(mp->sorted);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                k_map_view_free(mp->sorted);$/                k_view_free(mp->sorted);/' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
