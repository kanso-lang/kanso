#!/bin/sh
# Let an arm keep an element of a map whose values are promised alone.
#
# A helper that stores `m[0]` in a list inside the map, run between two
# counts, then sees the next count written into the map it stored.
set -e
line='            Some(p) => self.lets_go_below(p, path, &d.body, d, Kept::Answer),'
[ "$(grep -cxF "$line" src/linear/elements.rs)" -eq 1 ] || {
  echo "the arms are asked elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            Some(p) => self.lets_go_below(p, path, &d.body, d, Kept::Answer),$/            Some(_) => true,/' src/linear/elements.rs
if grep -qxF "$line" src/linear/elements.rs; then exit 1; fi
