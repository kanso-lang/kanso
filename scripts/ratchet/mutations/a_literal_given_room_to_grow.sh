#!/bin/sh
# A map's string is given room only when its header is in the arena. This
# mutation gives room to any string, a literal of the source among them, and
# the literal reads as the grown text from then on.
set -e
line='    if (!k_survives(acc, NULL)) return k_concat_arr(n, parts);'
[ "$(grep -cxF "$line" src/runtime/values.c)" -eq 1 ] || {
  echo "a literal is left alone elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^    if (!k_survives(acc, NULL)) return k_concat_arr(n, parts);$/d' src/runtime/values.c
if grep -qxF "$line" src/runtime/values.c; then exit 1; fi
