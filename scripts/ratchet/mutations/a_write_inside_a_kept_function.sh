#!/bin/sh
# A write inside a function that is kept and called later taken in place, so
# every call goes on from what the call before it wrote.
set -e
line='    if matches!(e, Expr::Lambda { .. }) {'
[ "$(grep -cxF "$line" src/linear.rs)" -eq 2 ] || {
  echo "the walks that skip a function moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if matches!(e, Expr::Lambda { .. }) {$/    if false {/' src/linear.rs
[ "$(grep -cxF "$line" src/linear.rs)" -eq 0 ]
