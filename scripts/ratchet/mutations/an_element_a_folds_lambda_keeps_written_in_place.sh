#!/bin/sh
# A fold's lambda is not asked whether it keeps an element of its map.
#
# One lap files `m[i]` under a second key, and a push onto the first then shows
# under both.
set -e
line='.chain(folder)'
[ "$(grep -cF "$line" src/linear/elements.rs)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/\.chain(folder)/.chain(folder.filter(|_| false))/' src/linear/elements.rs
if grep -qF "$line" src/linear/elements.rs; then exit 1; fi
