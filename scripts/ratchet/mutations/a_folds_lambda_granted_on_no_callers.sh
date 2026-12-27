#!/bin/sh
# A fold's lambda has no call the ownership walk can find, so nobody is asked
# whether the string it starts from is still held. This mutation grants it on
# that silence, and its join writes into the held string. The micro golden
# `a_fold_joins_onto_its_own_accumulator` prints it.
set -e
line='            && !self.folders.contains_key(name)'
grep -qxF "$line" src/linear.rs || {
  echo "a fold's lambda is refused elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^            && !self.folders.contains_key(name)$/d' src/linear.rs
if grep -qxF "$line" src/linear.rs; then exit 1; fi
