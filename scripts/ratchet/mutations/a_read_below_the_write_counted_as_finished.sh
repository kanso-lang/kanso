#!/bin/sh
# A read that ran after the value was used counts as a use, because the use
# may be a write (kanso#2608). This mutation forgets the reads below a use, so
# `v = put q "a" 7` with a condition on `q["a"]` below it writes into `q`.
set -e
counted='            true => all.held += next.placed + next.loose,'
[ "$(grep -cxF "$counted" src/linear/uses.rs)" -eq 1 ] || {
  echo "the reads below a use moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            true => all\.held += next\.placed + next\.loose,$/            true => {}/' src/linear/uses.rs
if grep -qxF "$counted" src/linear/uses.rs; then exit 1; fi
