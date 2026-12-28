#!/bin/sh
# For a regular tail loop, k_loop_bytes counts only bytes below its current
# mark (what a plain stage will not rewind), not transient arena bytes above it.
# Counting up to k_arena triggers starting over on every pass of a loop that
# rebuilds a megabyte string, opening hundreds of tenure blocks.
set -e
line1='    const char* end = k_carries[d].used_flag == K_CHAIN ? k_arena : k_beat_stack[d].ptr;'
line2='    const KBlock* top = k_carries[d].used_flag == K_CHAIN ? k_blocks : k_beat_stack[d].block;'
[ "$(grep -cxF "$line1" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "k_loop_bytes end line moved; this mutation needs rewriting" >&2
  exit 1
}
[ "$(grep -cxF "$line2" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "k_loop_bytes top line moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    const char\* end = k_carries\[d\]\.used_flag == K_CHAIN ? k_arena : k_beat_stack\[d\]\.ptr;$/    const char* end = k_arena;/' src/runtime/evacuate.c
sed -i 's/^    const KBlock\* top = k_carries\[d\]\.used_flag == K_CHAIN ? k_blocks : k_beat_stack\[d\]\.block;$/    const KBlock* top = k_blocks;/' src/runtime/evacuate.c
[ "$(grep -cxF "$line1" src/runtime/evacuate.c)" -eq 0 ]
[ "$(grep -cxF "$line2" src/runtime/evacuate.c)" -eq 0 ]
