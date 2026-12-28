#!/bin/sh
# The runtime remembers how much of a long list holds nothing a rewind reaches.
# Overwriting an earlier slot via `put` clamps that prefix, and this lets the
# old prefix stand.
set -e
line='    k_isv_clamp(l, i - 1);'
[ "$(grep -cxF "$line" src/runtime/collections.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    k_isv_clamp(l, i - 1);$/    (void)0;/' src/runtime/collections.c
if grep -qxF "$line" src/runtime/collections.c; then exit 1; fi
