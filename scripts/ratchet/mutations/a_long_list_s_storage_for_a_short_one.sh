#!/bin/sh
# Every accumulator that leaves the arena given 256 slots at once, so a list of
# eight takes four kilobytes.
set -e
line='    if (perm && cap < 256) cap = cap <= 32 ? 32 : 256;'
[ "$(grep -cxF "$line" src/runtime/text.c)" -eq 1 ] || {
  echo "the first size of an accumulator's storage moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if (perm \&\& cap < 256) cap = cap <= 32 ? 32 : 256;$/    if (perm \&\& cap < 256) cap = 256;/' src/runtime/text.c
! grep -qF 'cap = cap <= 32 ? 32 : 256;' src/runtime/text.c
