#!/bin/sh
# A container written in two loops is on the list once for each. Settling it
# in the outer one settles both, and this leaves the other entry as it was.
set -e
line='            e.settled = (int)d;'
[ "$(grep -cxF "$line" src/runtime/regions.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^            e\.settled = (int)d;$/d' src/runtime/regions.c
if grep -qxF "$line" src/runtime/regions.c; then exit 1; fi
