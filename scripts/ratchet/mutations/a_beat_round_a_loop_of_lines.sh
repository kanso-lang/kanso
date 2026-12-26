#!/bin/sh
# A loop that calls itself below a line that does IO bracketed as one that jumps
# to itself. The call has returned before the next step runs, so the bracket
# holds no lap and every step pays a push and a pop.
set -e
line='                    true => seen.0 |= !after_io,'
[ "$(grep -cxF "$line" src/beat.rs)" -eq 1 ] || {
  echo "the test for a self-call below a line moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                    true => seen.0 |= !after_io,$/                    true => seen.0 |= after_io || !after_io,/' src/beat.rs
[ "$(grep -cxF "$line" src/beat.rs)" -eq 0 ]
