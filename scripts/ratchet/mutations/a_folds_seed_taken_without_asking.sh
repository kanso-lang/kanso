#!/bin/sh
# A fold may write into a record it was started from only where nothing else
# can still read it. This mutation takes every seed, so a second fold started
# from the first one's answer writes into that answer. The micro golden
# `a_folds_record_somebody_holds_is_copied` prints it.
set -e
line='        folder.seeds.iter().all(|(ctx, seed)| ok(ctx, seed))'
grep -qxF "$line" src/linear/fields.rs || {
  echo "the seeds are asked about elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        folder.seeds.iter().all(|(ctx, seed)| ok(ctx, seed))$/        folder.seeds.iter().all(|(ctx, seed)| ok(ctx, seed) || true)/' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
