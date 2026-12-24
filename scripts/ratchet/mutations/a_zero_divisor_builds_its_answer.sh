#!/bin/sh
# A zero divisor builds its `divide_by_zero` each time it answers one, where
# the one built before main is handed out (#2576).
set -e
A='    if (z->whole.payload) return z->whole;'
grep -qF "$A" src/runtime/operators.c || {
  echo "the answer to a zero divisor moved; this mutation needs rewriting" >&2
  exit 1
}
B='    if (z->whole.payload) return k_sub_wrap(z->top.type_id, k_sub_wrap(z->root.type_id, k_str(z->text.data)));'
A="$A" B="$B" awk '$0 == ENVIRON["A"] { print ENVIRON["B"]; next } { print }' \
  src/runtime/operators.c > src/runtime/operators.c.mut
mv src/runtime/operators.c.mut src/runtime/operators.c
grep -qF 'k_str(z->text.data)' src/runtime/operators.c
