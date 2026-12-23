#!/bin/sh
# A loop's parameter handed to another slot is taken for one that arrived at
# entry, whatever its own slot does.
#
# The rewind then frees a value the loop built one lap earlier and still
# holds. micro/a_parameter_handed_to_another_slot reads the storage back.
set -e
grep -qF '|(i, j)| out.contains(j) && !out.contains(i)' src/beat.rs || {
  echo "the crossing slots are found another way; rewrite this mutation" >&2
  exit 1
}
sed -i 's/|(i, j)| out.contains(j) \&\& !out.contains(i)/|(i, j)| i == j \&\& out.contains(j)/' src/beat.rs
grep -qF '|(i, j)| i == j && out.contains(j)' src/beat.rs
