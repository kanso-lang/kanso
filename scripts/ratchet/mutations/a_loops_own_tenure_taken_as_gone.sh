#!/bin/sh
# A container the loop tenured keeps its place through the loop's rewinds.
# This says it does not.
set -e
line='    if (k_ten_at_holds(d, p)) return 1;'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^    if (k_ten_at_holds(d, p)) return 1;$/d' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
