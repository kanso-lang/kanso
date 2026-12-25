#!/bin/sh
# A library that runs what its caller hands it does no i/o on its own, and the
# line that runs it stands. This refuses it.
set -e
line='            if reach.line(&e, &mut held) {'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the letting off of a handed line moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            if reach\.line(&e, &mut held) {$/            if reach.line(\&e, \&mut held) \&\& false {/' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
