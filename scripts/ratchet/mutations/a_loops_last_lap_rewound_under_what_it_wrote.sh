#!/bin/sh
# A loop that answers with a scalar rewinds its whole lap as it ends, unless
# an older container still holds part of it. This rewinds it regardless.
set -e
line='            && !k_ten_at_holds(d, p)) return 0;'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            && !k_ten_at_holds(d, p)) return 0;$/            \&\& !k_ten_at_holds(d, p)) return 1;/' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
