#!/bin/sh
# A line above the last one that only computes is a mistake, and it is refused.
# This lets it through in a body where some other line does IO.
set -e
line='                            if steps.len() == before {'
[ "$(grep -cxF "$line" src/order.rs)" -eq 2 ] || {
  echo "the lines this breaks moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's@^                            if steps\.len() == before {$@                            if false {@' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
