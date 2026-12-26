#!/bin/sh
# A node a stage settled below a loop's mark is out of that loop's reach, so
# the loop's later laps rewind without walking it. This mutation forgets the
# depth it was settled at, and every lap walks it again.
set -e
kept='        if ((k_pend[i].settled > d || (m->reg_any & ~K_REG_MEMO)) && k_pend_below(k_pend[i].v, m)) return 1;'
[ "$(grep -cxF "$kept" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the settled test moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if ((k_pend\[i\].settled > d || (m->reg_any & ~K_REG_MEMO)) && k_pend_below/        if (k_pend_below/' src/runtime/evacuate.c
if grep -qxF "$kept" src/runtime/evacuate.c; then exit 1; fi
