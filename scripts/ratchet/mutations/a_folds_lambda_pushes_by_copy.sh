#!/bin/sh
# A push inside a fold's lambda is judged by the function around it.
#
# The map the lambda is handed is then nobody's, and a fold that files each item
# under a key copies the list it joins.
set -e
line='collect_pushes(a, folder, &folder.body, out);'
[ "$(grep -cF "$line" src/linear.rs)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/collect_pushes(a, folder, &folder\.body, out);/let _ = folder;/' src/linear.rs
if grep -qF "$line" src/linear.rs; then exit 1; fi
