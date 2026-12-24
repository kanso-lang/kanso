#!/bin/sh
# Let an owner's arm travel into a group whose own arms it ties with, as it did
# until 2026-12-23. std/regexp's `matches p:pattern s` then joins a module's
# private `matches _ none`, and a program that imports the module is refused
# at a line of std/regexp.
set -e
line='                        .filter(|&j| !order.ties_with(&canonical(&fns[j], &origins), &own_arms))'
[ "$(grep -cxF "$line" src/lib/travel.rs)" -eq 1 ] || {
  echo "the traveling tie's filter moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^\( *\)\.filter(|\&j| !order\.ties_with(.*$/\1.filter(|\&j| !order.ties_with(\&canonical(\&fns[j], \&origins), \&own_arms) || true)/' src/lib/travel.rs
if grep -qxF "$line" src/lib/travel.rs; then exit 1; fi
