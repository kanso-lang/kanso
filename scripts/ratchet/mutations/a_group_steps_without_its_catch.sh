#!/bin/sh
# A fiber that contained work started is stepped inside the catch
# (kanso#2581). This mutation forgets which groups those are, so a crash in
# one ends the program.
set -e
line='                || (!groups[g].tail && k_holds_contained(s.cont));'
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 1 ] || {
  echo "the test for a contained group moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                || (!groups\[g\].tail \&\& k_holds_contained(s.cont));$/                || 0;/' src/runtime/effects.c
if grep -qxF "$line" src/runtime/effects.c; then exit 1; fi
