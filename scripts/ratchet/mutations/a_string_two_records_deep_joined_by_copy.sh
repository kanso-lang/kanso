#!/bin/sh
# A string in a record in a record is given room on the way into the loop that
# joins onto it. This mutation gives it none, so every lap copies the string.
set -e
line='            if deep > 1 {'
[ "$(grep -cxF "$line" src/codegen/calls.rs)" -eq 1 ] || {
  echo "room for a string in an inner record is made elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            if deep > 1 {$/            if false \&\& deep > 1 {/' src/codegen/calls.rs
if grep -qxF "$line" src/codegen/calls.rs; then exit 1; fi
