#!/bin/sh
# A list that leaves the arena grows through every step again.
#
# An accumulator that outlives its beat keeps its buffer outside the arena,
# and every grow there is a realloc. It leaves with room for thirty-two and
# goes from there to two hundred and fifty-six. Without the floor it leaves at
# eight slots and passes through every power of two, and the mem vein's
# bytes_malloc counters read the grows.
set -e
line='    if (perm && cap < 256) cap = cap <= 32 ? 32 : 256;'
[ "$(grep -cxF "$line" src/runtime/text.c)" -eq 1 ] || {
  echo "the permanent floor moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^    if (perm \&\& cap < 256) cap = cap <= 32 ? 32 : 256;$/d' src/runtime/text.c
! grep -qF 'cap = cap <= 32 ? 32 : 256;' src/runtime/text.c
