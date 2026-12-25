#!/bin/sh
# A frame that dies never lets go of the lazy bindings it held, so the catch
# hands them to the beat (kanso#2581). This mutation drops that, and every
# contained crash leaves its pending bindings live for good.
set -e
line='        k_born_abandon(born);'
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 1 ] || {
  echo "the call that adopts a dead frame's cells moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        k_born_abandon(born);$/        (void)born;/' src/runtime/effects.c
if grep -qxF "$line" src/runtime/effects.c; then exit 1; fi
