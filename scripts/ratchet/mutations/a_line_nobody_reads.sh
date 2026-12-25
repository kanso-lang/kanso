#!/bin/sh
# A line above the last one that only computes is a mistake, and it is refused.
# This lets it through in a body where some other line does IO.
set -e
line='                        false => self.diags.push(never_read(at)),'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the line this breaks moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's@^                        false => self\.diags\.push(never_read(at)),$@                        false => drop(never_read(at)),@' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
