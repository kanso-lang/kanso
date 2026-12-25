#!/bin/sh
# A division by a nonzero literal is read as one that might answer the zero
# divisor's value.
#
# Inference gives `/` and `%` that value only when the divisor may be zero. With
# it given here too, every remainder by a literal leaves a possible string or
# record in whatever parameter it reaches, that parameter's tests come back, and
# the benchmarks' emitted code grows by them. The value is not marked as one that
# is known to arrive, which the checker refuses before anything is emitted.
set -e
f=src/infer.rs
grep -q "fn never_zero(ctx: &Ctx<" src/infer.rs
was='"/" | "%" if never_zero(ctx, rhs, env) => numeric_result(op, a, b),'
now='"/" | "%" if never_zero(ctx, rhs, env) => STR | REC | numeric_result(op, a, b),'
[ "$(grep -cF "$was" "$f")" -eq 1 ] || {
  echo "the arm for a divisor that is never zero moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i "s#if never_zero(ctx, rhs, env) => numeric_result#if never_zero(ctx, rhs, env) => STR | REC | numeric_result#" "$f"
grep -qF "$now" "$f"
