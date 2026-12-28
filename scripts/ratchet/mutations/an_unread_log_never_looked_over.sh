#!/bin/sh
# A map a loop only overwrites has no view to say which of its pairs are
# current, so its log is looked over for repeats when it outgrows its room.
# This mutation never looks, and the log keeps every write.
set -e
look='        if (k_map_unsearched(m)) held = k_map_repeats(m, key, val);'
[ "$(grep -cxF "$look" src/runtime/collections.c)" -eq 1 ] || {
  echo "the look at the log moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if (k_map_unsearched(m)) held = /        if (0) held = /' src/runtime/collections.c
if grep -qxF "$look" src/runtime/collections.c; then exit 1; fi
