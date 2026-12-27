#!/bin/sh
# A string kept under a map key is joined onto where it stands. This mutation
# finds no such join, so every lap copies the whole string.
set -e
line='                || first_piece(e).is_some_and(|first| a.taken_out(first, decl))'
[ "$(grep -cxF "$line" src/linear/builders.rs)" -eq 1 ] || {
  echo "a join onto a map's string is found elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                || first_piece(e).is_some_and(|first| a.taken_out(first, decl))$/                || false/' src/linear/builders.rs
if grep -qxF "$line" src/linear/builders.rs; then exit 1; fi
