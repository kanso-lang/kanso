#!/bin/sh
# Take a map literal's values as alone whatever they are.
#
# One inner map at two keys of the seed is then written in place through
# one key, and the other key and every other holder see the write.
set -e
line='            Expr::MapLit(entries, _) if first == ELEMENT => entries.iter().all(|(_, v)| alone(v)),'
[ "$(grep -cxF "$line" src/linear/fields.rs)" -eq 1 ] || {
  echo "a map literal is asked about elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            Expr::MapLit(entries, _) if first == ELEMENT => .*$/            Expr::MapLit(..) if first == ELEMENT => true,/' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
