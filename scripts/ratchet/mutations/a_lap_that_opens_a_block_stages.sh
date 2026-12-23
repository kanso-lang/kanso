#!/bin/sh
# A loop waits until its laps have written a quarter megabyte, whichever block
# they wrote it in. This mutation makes opening a block a reason to stage, so
# a loop whose mark stands at a block's end stages on every lap.
set -e
kept='        && k_drift_since(kc->at_arena, kc->at_blocks) < wait) {'
[ "$(grep -cxF "$kept" src/runtime/regions.c)" -eq 1 ] || {
  echo "the lap's wait moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        && k_drift_since(kc->at_arena, kc->at_blocks) < wait) {$/        \&\& (kc->at_blocks == (const void*)k_blocks || wait > ((size_t)1 << 18)) \&\& k_drift_since(kc->at_arena, kc->at_blocks) < wait) {/' src/runtime/regions.c
if grep -qxF "$kept" src/runtime/regions.c; then exit 1; fi
