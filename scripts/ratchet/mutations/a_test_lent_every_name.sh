#!/bin/sh
# A test file beside an entry is lent the entry's bindings it reads, and no
# others. Lent them all, a test that reads a plain one is refused because some
# other line of the entry does IO.
set -e
line='    order::keep_reached(&mut program, own);'
[ "$(grep -cxF "$line" src/lib.rs)" -eq 1 ] || {
  echo "the line this breaks moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^    order::keep_reached(&mut program, own);$/d' src/lib.rs
if grep -qxF "$line" src/lib.rs; then exit 1; fi
