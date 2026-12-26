#!/bin/sh
# A constant can hold a function, and a call by its name may run the work it is
# handed. This reads every such call as one that runs nothing.
set -e
line='            if called_through(counts, args.len(), partial) {'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the call through a constant moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            if called_through(counts, args\.len(), partial) {$/            if called_through(counts, args.len(), partial) \&\& false {/' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
