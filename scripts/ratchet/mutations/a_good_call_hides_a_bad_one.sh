#!/bin/sh
# Each call is held to what the function does with a parameter (#2633). This
# mutation asks no call, so a function's line stops the run whoever called it.
set -e
line='        note_owed(ctx, name, *name_span, caught_at, arg_sets);'
[ "$(grep -cxF "$line" src/infer.rs)" -eq 1 ] || {
  echo "the check of a call moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        note_owed(ctx, name, \*name_span, caught_at, arg_sets);$/        let _ = note_owed;/' src/infer.rs
if grep -qxF "$line" src/infer.rs; then exit 1; fi
