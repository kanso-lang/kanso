#!/bin/sh
# A builtin's argument of a kind it never takes is refused at check (#2631).
# This mutation notes none, so `length (measured 0)` reaches the run.
set -e
line='        note_fit(ctx, name, at, pos, set, known(set) && kinds(set) & taken == 0);'
[ "$(grep -cxF "$line" src/infer/notes.rs)" -eq 1 ] || {
  echo "the builtin check moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/note_fit(ctx, name, at, pos, set, known(set) && kinds(set) & taken == 0);$/note_fit(ctx, name, at, pos, set, false \&\& known(set) \&\& kinds(set) \& taken == 0);/' src/infer/notes.rs
if grep -qxF "$line" src/infer/notes.rs; then exit 1; fi
