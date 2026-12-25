#!/bin/sh
# A partial that a pipe feeds waits for what the effect answers (kanso#2581).
# This mutation calls it at once, with the effect still in hand, so compiled
# code prints `<io>` where the interpreter prints the answer.
set -e
line='                if let (Expr::App { head: inner, args: held, .. }, false) = (head.as_ref(), *piped)'
[ "$(grep -cxF "$line" src/codegen/emit.rs)" -eq 1 ] || {
  echo "the test for a piped partial moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/(head.as_ref(), \*piped)/(head.as_ref(), false)/' src/codegen/emit.rs
if grep -qxF "$line" src/codegen/emit.rs; then exit 1; fi
