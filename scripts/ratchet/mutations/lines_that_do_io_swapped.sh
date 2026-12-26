#!/bin/sh
# Lines that do IO run in the order they are written, and so do the arguments
# of a call. Both engines run the chain one pass wrote, so they agree on a wrong
# order and only the recorded output can say so.
set -e
line='                    chain = bound(chain, Name::new("_"), None, next, last);'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the line this breaks moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's@^                    chain = bound(chain, Name::new("_"), None, next, last);$@                    chain = bound(next, Name::new("_"), None, chain, last);@' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
