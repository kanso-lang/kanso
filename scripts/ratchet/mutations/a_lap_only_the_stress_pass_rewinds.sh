#!/bin/sh
# The mistake of kanso#2611 put back, with the golden that shows it to an
# ordinary build taken away.
#
# What is left is a five-lap loop that prints the right answer on every
# engine. The stress pass rewinds it at each lap and overwrites what it frees,
# so there it reads a value that has gone.
set -e
f=src/beat.rs
grep -qF '|(i, j)| out.contains(j) && !out.contains(i)' "$f" || {
  echo "the crossing slots are found another way; rewrite this mutation" >&2
  exit 1
}
sed -i 's/|(i, j)| out.contains(j) \&\& !out.contains(i)/|(i, j)| i == j \&\& out.contains(j)/' "$f"
grep -qF '|(i, j)| i == j && out.contains(j)' "$f"
rm tests/golden/micro/a_parameter_handed_to_another_slot.kso
rm tests/golden/micro/a_parameter_handed_to_another_slot.out
