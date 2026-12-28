#!/bin/sh
# A key may be built by the lap as its value may, and is remembered too.
set -e
line='    k_wrote(mv, key);'
[ "$(grep -cxF "$line" src/runtime/collections.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^    k_wrote(mv, key);$/d' src/runtime/collections.c
if grep -qxF "$line" src/runtime/collections.c; then exit 1; fi
