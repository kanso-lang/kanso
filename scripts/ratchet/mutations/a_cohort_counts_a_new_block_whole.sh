#!/bin/sh
# A cohort whose answer has to be copied asks how much its segment wrote. This
# mutation leaves it with the size of the blocks it opened, so a call that
# starts at a block's end is evacuated for a few hundred bytes.
set -e
kept='    if (m->block) grown = (long long)k_drift_since(m->ptr, m->block);'
[ "$(grep -cxF "$kept" src/runtime/regions.c)" -eq 1 ] || {
  echo "the cohort's measure moved; this mutation needs rewriting" >&2
  exit 1
}
grep -vxF "$kept" src/runtime/regions.c > src/runtime/regions.c.new
mv src/runtime/regions.c.new src/runtime/regions.c
