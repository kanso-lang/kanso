#!/bin/sh
# When a chain floors a large value, k_chain_floor opens a beat of its own for
# the chain so later floors can start it over (#2698). Skipping that beat leaves
# every floored value sitting under the enclosing beat until the chain ends.
set -e
line='    if (*chain < 0 && k_beat_depth < K_BEAT_MAX - 1) {'
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 1 ] || {
  echo "k_chain_floor's beat open moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if (\*chain < 0 && k_beat_depth < K_BEAT_MAX - 1) {$/    if (0) {/' src/runtime/effects.c
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 0 ]
