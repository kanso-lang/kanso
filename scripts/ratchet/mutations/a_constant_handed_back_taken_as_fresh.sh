#!/bin/sh
# A function that answers a record holding a constant is read as answering a
# fresh one, and the first push onto it writes into the constant.
set -e
line='matches!(e, Expr::Ident(..)) || literal(e, types)'
[ "$(grep -cF "$line" src/linear.rs)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/matches!(e, Expr::Ident(\.\.)) || literal(e, types)/matches!(e, Expr::Ident(..)) || !matches!(e, Expr::Lambda { .. })/' src/linear.rs
if grep -qF "$line" src/linear.rs; then exit 1; fi
