#!/bin/sh
# A division by a nonzero literal is read as one whose answer may be more than
# a word.
#
# Inference gives `/` and `%` the zero divisor's value only when the divisor may
# be zero, and a remainder by a word is a word. With a big integer let in here,
# a parameter the remainder reaches travels with its tag instead of in one
# register, and the arithmetic on it is emitted another way: runbench's
# `bump/bumped` and `framed/add` both change. The zero divisor's own kinds, a
# string or a record, would not do. The checker refuses those wherever the
# remainder meets an operator, so the benchmarks would not build.
set -e
f=src/infer.rs
grep -q "fn never_zero(ctx: &Ctx<" src/infer/numbers.rs
was='"/" | "%" if never_zero(ctx, rhs, env) => numeric_result(op, a, b),'
now='"/" | "%" if never_zero(ctx, rhs, env) => BIG | numeric_result(op, a, b),'
[ "$(grep -cF "$was" "$f")" -eq 1 ] || {
  echo "the arm for a divisor that is never zero moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i "s#if never_zero(ctx, rhs, env) => numeric_result#if never_zero(ctx, rhs, env) => BIG | numeric_result#" "$f"
grep -qF "$now" "$f"
