#!/bin/sh
# A long list remembers how many leading slots already survive the active mark
# so each stage only checks and settles the new tail (#2702). Returning zero
# makes every stage re-walk the whole list.
set -e
line='        if (ed <= d) return (long long)(v >> 6);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "k_isv_clean_get moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if (ed <= d) return (long long)(v >> 6);$/        if (ed <= d) return 0;/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
