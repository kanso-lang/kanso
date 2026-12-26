#!/bin/sh
# A parameter that holds a function, read as a value, puts that function where
# its calls cannot be followed: bound to another name, kept in a list, caught
# by a lambda's argument. This mutation forgets it there, so the function keeps
# the types of the calls inference saw and reads a record as an int.
set -e
old='            for n in 0..ctx.holds[&param].len() {'
[ "$(grep -cxF "$old" src/infer.rs)" -eq 1 ] || {
  echo "called_by_anyone's walk moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            for n in 0\.\.ctx\.holds\[&param\]\.len() {$/            for n in 0..0 {/' src/infer.rs
if grep -qxF "$old" src/infer.rs; then exit 1; fi
