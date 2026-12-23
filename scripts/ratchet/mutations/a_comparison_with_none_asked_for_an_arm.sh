#!/bin/sh
# A function that only asks whether a value is a none, with `x != none`, is
# asked for an arm for one.
set -e
f=src/check/handed_on.rs
line='            Expr::BinOp { op: "==" | "!=", lhs, rhs, .. } => {'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for a comparison moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            Expr::BinOp { op: "==" | "!=", lhs, rhs, .. } => {$/            Expr::BinOp { op: "~" | "!~", lhs, rhs, .. } => {/' "$f"
grep -qxF '            Expr::BinOp { op: "~" | "!~", lhs, rhs, .. } => {' src/check/handed_on.rs
