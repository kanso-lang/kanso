#!/bin/sh
# Functions that call each other round a loop keep their rewinds together or
# lose them together. This mutation drops only the function whose name an import
# shares. The one left behind reads as a loop the other enters, an entry is a
# plain call, and every trip round takes a frame until the stack runs out.
set -e
line='    ids.retain(|_, id| !out.contains(id));'
grep -qxF "$line" src/beat.rs || {
  echo "the loops are dropped elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    ids.retain(|_, id| !out.contains(id));$/    ids.retain(|g, id| !out.contains(id) || !has_synthetic.contains(g.0.as_str()));/' src/beat.rs
if grep -qxF "$line" src/beat.rs; then exit 1; fi
