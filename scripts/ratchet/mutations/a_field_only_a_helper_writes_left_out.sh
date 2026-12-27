#!/bin/sh
# A record's field is asked about when an arm writes into it, or hands it to a
# function that does. This mutation forgets the second, so a string only a
# helper joins onto is copied each lap and its mem golden grows with the
# square of the laps.
set -e
line='            for (held, by, to) in &given {'
[ "$(grep -cxF "$line" src/linear/fields.rs)" -eq 1 ] || {
  echo "the fields handed to a writer are gathered elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            for (held, by, to) in \&given {$/            for (held, by, to) in given.iter().take(0) {/' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
