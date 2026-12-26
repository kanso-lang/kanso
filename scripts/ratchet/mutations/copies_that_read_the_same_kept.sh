#!/bin/sh
# The copies the ordering pass writes for a function handed work are left as
# they came out, so a body that reads the same for every argument is read by
# each later pass once for each.
#
# Nothing a program prints moves. The visits of `handed` in
# bench/compile_golden_modules.txt do, from 77 to 116. senro's notebook writes
# 2,611 such copies and keeps 119.
set -e
grep -qxF '    alike::fold(&mut program.fns, &mut copies, &from, &written);' src/order.rs || {
  echo "the fold of like copies moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    alike::fold(\(.*\));$/    if false { alike::fold(\1) }/' src/order.rs
! grep -qxF '    alike::fold(&mut program.fns, &mut copies, &from, &written);' src/order.rs
