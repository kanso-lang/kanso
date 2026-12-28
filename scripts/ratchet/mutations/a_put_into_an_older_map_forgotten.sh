#!/bin/sh
# The value a put writes into an older map is remembered as a push's is.
set -e
line='    k_wrote(mv, val);'
[ "$(grep -cxF "$line" src/runtime/collections.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^    k_wrote(mv, val);$/d' src/runtime/collections.c
if grep -qxF "$line" src/runtime/collections.c; then exit 1; fi
