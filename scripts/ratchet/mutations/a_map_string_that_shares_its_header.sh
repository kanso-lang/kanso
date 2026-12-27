#!/bin/sh
# Where a map's string is given room in place, `"{s}"` answers with a header of
# its own. This mutation answers with the header of `s`, so `s` grows when the
# map's string does.
set -e
line='    KStr* own = k_alloc(sizeof(KStr));'
[ "$(grep -cxF "$line" src/runtime/values.c)" -eq 1 ] || {
  echo "a piece is set apart elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    KStr\* own = k_alloc(sizeof(KStr));$/    if (s->cap <= 0) return piece;\n&/' src/runtime/values.c
grep -qxF '    if (s->cap <= 0) return piece;' src/runtime/values.c
