#!/bin/sh
# A loop's slot that joins onto a string crosses the rewind by identity only
# when this lap's string owns its room (kanso#2606). This mutation lets any
# string cross, so one the lap has just written is lost with the arena.
set -e
kept='    if (v.tag != K_STR || ((KStr*)(intptr_t)v.payload)->cap <= 0) {'
[ "$(grep -cxF "$kept" src/runtime/regions.c)" -eq 1 ] || {
  echo "the test of a kept slot moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if (v\.tag != K_STR || ((KStr\*)(intptr_t)v\.payload)->cap <= 0) {/    if (v.tag != K_STR) {/' src/runtime/regions.c
if grep -qxF "$kept" src/runtime/regions.c; then exit 1; fi
