#!/bin/sh
# What contained work answers is worked out in full before it leaves
# (kanso#2581). This mutation hands it on as it stands, so a value that
# crashes when it is read ends the program from outside the work.
set -e
line='        if (whole && !s.blocked) s.value = k_finished(s.value);'
[ "$(grep -cxF "$line" src/runtime/effects.c)" -eq 1 ] || {
  echo "the line that finishes a contained answer moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if (whole \&\& !s.blocked) s.value = k_finished(s.value);$/        (void)whole;/' src/runtime/effects.c
if grep -qxF "$line" src/runtime/effects.c; then exit 1; fi
