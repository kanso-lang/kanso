#!/bin/sh
# A join onto a map's string writes in place only when the string goes back
# under the key it was read from. This mutation takes any two integers for one
# key, and the string at the first key grows with the one at the second.
set -e
line='        (Expr::Int(a, _), Expr::Int(b, _)) => a == b,'
[ "$(grep -cxF "$line" src/linear/elements.rs)" -eq 1 ] || {
  echo "two keys are compared elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        (Expr::Int(a, _), Expr::Int(b, _)) => a == b,$/        (Expr::Int(..), Expr::Int(..)) => true,/' src/linear/elements.rs
if grep -qxF "$line" src/linear/elements.rs; then exit 1; fi
