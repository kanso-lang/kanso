#!/bin/sh
# A call is refused only when every path through the function stops on what it
# is handed (#2633). This mutation holds it to both branches of an `if`, so
# `shown "a" false` is refused for the branch it does not take.
set -e
line='            held.takes &= a.takes | b.takes;'
[ "$(grep -cxF "$line" src/owed.rs)" -eq 1 ] || {
  echo "what two branches owe moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/held\.takes &= a\.takes | b\.takes;$/held.takes \&= a.takes \& b.takes;/' src/owed.rs
if grep -qxF "$line" src/owed.rs; then exit 1; fi
