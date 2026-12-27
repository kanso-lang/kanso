#!/bin/sh
# A write inside a function that is kept and called later taken in place, so
# every call goes on from what the call before it wrote.
set -e
line='    if matches!(e, Expr::Lambda { .. }) {'
[ "$(cat src/linear.rs src/linear/elements.rs | grep -cxF "$line")" -eq 3 ] || {
  echo "the walks that skip a function moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if matches!(e, Expr::Lambda { .. }) {$/    if false {/' src/linear.rs src/linear/elements.rs
[ "$(cat src/linear.rs src/linear/elements.rs | grep -cxF "$line")" -eq 0 ]
