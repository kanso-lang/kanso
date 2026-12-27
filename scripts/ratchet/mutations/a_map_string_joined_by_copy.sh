#!/bin/sh
# A string kept under a map key is joined onto where it stands. This mutation
# finds no such join, so every lap copies the whole string.
set -e
line='            if taken && a.unique_in(first, decl, None) {'
[ "$(grep -cxF "$line" src/linear/builders.rs)" -eq 1 ] || {
  echo "a join onto a map's string is found elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            if taken && a.unique_in(first, decl, None) {$/            if false \&\& taken {/' src/linear/builders.rs
if grep -qxF "$line" src/linear/builders.rs; then exit 1; fi
