#!/bin/sh
# A rewind frees the storage of the containers it reclaims. One that was
# tenured is still there, and this frees its storage too.
set -e
line='        if (k_ten_any && k_ten_holds_outside(k_permreg_header(slot))) { k_permreg[d][w++] = slot; continue; }'
[ "$(grep -cxF "$line" src/runtime/collections.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^        if (k_ten_any && k_ten_holds_outside(k_permreg_header(slot))) { k_permreg\[d\]\[w++\] = slot; continue; }$/d' src/runtime/collections.c
if grep -qxF "$line" src/runtime/collections.c; then exit 1; fi
