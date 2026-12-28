#!/bin/sh
# Accept a take that goes back into the map at a different key.
#
# The inner map read at one key is written in place and stored at another,
# so both keys hold the one map.
set -e
line='        if n != "put" || !same_key(key, self.key) {'
[ "$(grep -cxF "$line" src/linear/elements.rs)" -eq 1 ] || {
  echo "the write that puts an element back is found elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if n != "put" || !same_key(key, self.key) {$/        if n != "put" || !same_key(key, key) {/' src/linear/elements.rs
if grep -qxF "$line" src/linear/elements.rs; then exit 1; fi
