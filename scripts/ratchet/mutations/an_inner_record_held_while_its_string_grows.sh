#!/bin/sh
# A read of an inner record holds the string inside it too. This mutation counts
# such a read as nothing, so a record a list keeps has its string written over.
set -e
line='                let above = below_path(f, &field);'
[ "$(grep -cxF "$line" src/linear/fields.rs)" -eq 1 ] || {
  echo "a read of an inner record is counted elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                let above = below_path(f, &field);$/                let above = false \&\& below_path(f, \&field);/' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
