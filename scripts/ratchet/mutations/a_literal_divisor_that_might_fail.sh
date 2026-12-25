#!/bin/sh
# A division by a nonzero literal is read as one that might answer the zero
# divisor's value.
#
# Inference gives `/` and `%` that value only when the divisor may be zero. With
# the arm gone, every remainder by a literal leaves a possible string or record
# in whatever parameter it reaches, that parameter's tests come back, and the
# benchmarks' emitted code grows by them.
set -e
grep -q "fn never_zero(ctx: &Ctx<" src/infer.rs
f=src/infer.rs
line='                "/" | "%" if never_zero(ctx, rhs, env) => numeric_result(op, a, b),'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the arm for a divisor that is never zero moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '\#^                "/" | "%" if never_zero(ctx, rhs, env) => numeric_result(op, a, b),$#d' "$f"
if grep -qxF "$line" "$f"; then exit 1; fi
