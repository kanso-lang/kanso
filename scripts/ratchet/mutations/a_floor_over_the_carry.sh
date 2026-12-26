#!/bin/sh
# A chain that stops staging leaves the last stage's copy in the carry pair and
# takes a mark above it, so every later step measures the copy whole and the
# next stage at that depth writes over it.
set -e
line='                    cur = k_beat_pop(next);'
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 1 ] || {
  echo "the floor's pop moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                    cur = k_beat_pop(next);$/                    k_carries[k_beat_depth - 1].used_flag = 0; cur = k_beat_pop(next);/' src/runtime/effects.c
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 0 ]
