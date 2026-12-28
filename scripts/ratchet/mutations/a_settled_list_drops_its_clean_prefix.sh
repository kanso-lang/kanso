#!/bin/sh
# After k_repaired_settle raises the mark over newly settled list slots, it
# advances each repaired list's clean prefix so the next stage skips them
# (#2702). Dropping that update leaves the prefix stuck behind every lap.
set -e
line='                if (hit > start) k_isv_clean_set(l, m, hit);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "k_repaired_settle prefix update moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                if (hit > start) k_isv_clean_set(l, m, hit);$/                (void)hit;/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
