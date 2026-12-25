#!/bin/sh
# An operand of a kind its operator never takes is refused at check (#1975,
# #2629). This mutation stops asking, so the error corpus holds diagnostics
# nobody raised and the programs reach the run instead.
set -e
line='                    unfit_at(cur, &tables, i as u32, &mut unfit);'
[ "$(grep -cxF "$line" src/check/after_infer.rs)" -eq 1 ] || {
  echo "the operand check moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                    unfit_at(cur, &tables, i as u32, &mut unfit);$/                    let _ = (unfit_at, \&mut unfit);/' src/check/after_infer.rs
if grep -qxF "$line" src/check/after_infer.rs; then exit 1; fi
