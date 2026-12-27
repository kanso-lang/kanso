#!/bin/sh
# Of two constructors, one inside the other, only the outer one may build into
# the storage of the record both read. This mutation gives it to both, so a
# record is written over the one it holds.
set -e
line='                    taken.push(victim.clone());'
[ "$(grep -cxF "$line" src/linear/records.rs)" -eq 1 ] || {
  echo "the storage a constructor takes is noted elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                    taken\.push(victim\.clone());$/                    let _ = \&victim;/' src/linear/records.rs
if grep -qxF "$line" src/linear/records.rs; then exit 1; fi
