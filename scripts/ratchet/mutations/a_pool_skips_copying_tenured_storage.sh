#!/bin/sh
# A pool keeps its value out of every beat. Leaving k_ten_any set during
# k_pool_kept lets k_survives_x treat beat-tenured storage as surviving forever,
# leaving the pool pointing into a tenure block freed when the loop exits.
set -e
target='    int saved_ten = k_ten_any;'
[ "$(grep -cxF "$target" src/runtime/effects.c)" -eq 2 ] || {
  echo "the lines this breaks have moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    k_ten_any = 0;$/    (void)saved_ten;/' src/runtime/effects.c
if grep -qxF '    k_ten_any = 0;' src/runtime/effects.c; then exit 1; fi
