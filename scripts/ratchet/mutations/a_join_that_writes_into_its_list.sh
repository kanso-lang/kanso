#!/bin/sh
# `text/join` reads a lazy string through its cell and leaves the cell in the
# list. Writing the string back puts a value the lap made inside a list that
# may be older than the loop, where no later rewind looks for it.
set -e
grep -q 'if (k_join_piece(l->items\[i\]).tag != K_STR)' src/runtime/text.c || {
  echo "the join's walk moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/if (k_join_piece(l->items\[i\]).tag != K_STR)/if (k_join_piece(l->items[i] = k_force(l->items[i])).tag != K_STR)/' src/runtime/text.c
grep -q 'k_join_piece(l->items\[i\] = k_force' src/runtime/text.c
