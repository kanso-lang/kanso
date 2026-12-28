#!/bin/sh
# When a chain step opens a new arena block, k_chain_in_a_new_block checks
# whether the bytes actually written are still under the wait before staging.
# Always returning 0 stages on every step that crosses a block boundary.
set -e
line='    size_t n = k_drift_since(kc->at_arena, kc->at_blocks);'
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 1 ] || {
  echo "k_chain_in_a_new_block moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    size_t n = k_drift_since(kc->at_arena, kc->at_blocks);$/    return 0; size_t n = 0;/' src/runtime/effects.c
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 0 ]
