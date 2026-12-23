#!/bin/sh
# A function that shares its name with an import's is held to what the
# import's builtin takes.
set -e
f=src/inline.rs
line='        if threads && alone() {'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for a group of one arm moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if threads && alone() {$/        if threads \&\& (alone() || true) {/' "$f"
grep -qxF '        if threads && (alone() || true) {' src/inline.rs
