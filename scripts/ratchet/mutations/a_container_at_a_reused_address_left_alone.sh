#!/bin/sh
# A container may stand where one the same walk has copied stood. It is
# repaired all the same, and this passes it over.
set -e
line='        if (slot->val == p) return;'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if (slot->val == p) return;$/        return;/' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
