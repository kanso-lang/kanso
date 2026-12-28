#!/bin/sh
# Storage a container grows goes when the container does, so it is registered
# where the container lives. This registers it with the innermost loop.
set -e
line='        if (home >= 0) { k_permreg_push(home, slot); return; }'
[ "$(grep -cxF "$line" src/runtime/collections.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^        if (home >= 0) { k_permreg_push(home, slot); return; }$/d' src/runtime/collections.c
if grep -qxF "$line" src/runtime/collections.c; then exit 1; fi
