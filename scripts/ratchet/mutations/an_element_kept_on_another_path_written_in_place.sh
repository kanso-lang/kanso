#!/bin/sh
# An element put back on one path may be kept on another.
#
# A lap that puts `m[1]` in a list, between two that push onto it, then sees the
# next push in the list it stored.
set -e
line=' && effective_uses(TAKEN, &take.arm(false)) == 0'
[ "$(grep -cF "$line" src/linear/elements.rs)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/ && effective_uses(TAKEN, &take\.arm(false)) == 0//' src/linear/elements.rs
if grep -qF "$line" src/linear/elements.rs; then exit 1; fi
