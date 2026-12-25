#!/bin/sh
# The lines below one that does IO read as a function somebody else runs, so
# what they alone hold is copied at every write.
set -e
line='        return Kids::Two(Some(what), Some(below));'
[ "$(grep -cxF "$line" src/linear.rs)" -eq 1 ] || {
  echo "the children of a line that does IO moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if let Some((what, below)) = crate::order::line(e) {$/    if let Some((what, below)) = crate::order::line(e).filter(|_| false) {/' src/linear.rs
[ "$(grep -cF 'crate::order::line(e).filter(|_| false)' src/linear.rs)" -ge 1 ]
