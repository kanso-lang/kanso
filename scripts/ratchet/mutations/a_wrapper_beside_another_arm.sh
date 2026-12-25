#!/bin/sh
# A function with an arm that only forwards to a builtin is held to what the
# builtin takes, whatever its other arms take.
set -e
line='        if threads && alone() {'
[ "$(grep -cxF "$line" src/inline.rs)" -eq 1 ] || {
  echo "the test for a group of one arm moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if threads && alone() {$/        if threads \&\& (alone() || true) {/' src/inline.rs
grep -qxF '        if threads && (alone() || true) {' src/inline.rs
