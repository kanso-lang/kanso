#!/bin/sh
# Most functions only compute, and nothing they reach does IO. The pass that puts
# lines in order wakes a group when something in it reaches IO, and answers for
# one it never woke without reading its body. This reads every group, which costs
# front-end instructions on every program and changes no answer.
set -e
line='            if !woken {'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the line this breaks moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's@^            if !woken {$@            if !woken \&\& self.groups.is_empty() {@' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
