#!/bin/sh
# A lap that names a string it joined and joins onto that name again writes
# both pieces into the string the loop carries. This mutation leaves the
# second join unmarked, so it copies. The output is the same; the mem vein's
# `a_string_joined_twice_in_a_lap_is_written_in_place` allocates a copy a lap.
set -e
line='            if alone {'
grep -qxF "$line" src/linear/builders.rs || {
  echo "the second join is marked elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            if alone {$/            if false \&\& alone {/' src/linear/builders.rs
if grep -qxF "$line" src/linear/builders.rs; then exit 1; fi
