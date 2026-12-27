#!/bin/sh
# A string a loop gave room to and hands to a function that joins onto it goes
# as it is. This mutation has the call make it a buffer first, which copies the
# whole string each lap.
set -e
line='                if field_read(arg).is_some_and(|(p, f)| a.field_moves(p, f, decl)) {'
[ "$(grep -cxF "$line" src/linear/builders.rs)" -eq 1 ] || {
  echo "a handed field is marked elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                if field_read(arg).is_some_and(|(p, f)| a.field_moves(p, f, decl)) {$/                if field_read(arg).is_some_and(|(p, f)| p.is_empty() \&\& a.field_moves(p, f, decl)) {/' src/linear/builders.rs
if grep -qxF "$line" src/linear/builders.rs; then exit 1; fi
