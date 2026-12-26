#!/bin/sh
# A binding nobody read can be stored in a list as a cell, so a read off the
# list may answer one. This mutation says only a constant that names itself
# puts cells there, and a function told its argument is no cell hands one on.
set -e
old='    let cells_in_containers = demand.lazy_bind_count() != 0 || program.fns.iter().any(names_itself);'
[ "$(grep -cxF "$old" src/infer.rs)" -eq 1 ] || {
  echo "the test for cells in containers moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/cells_in_containers = demand\.lazy_bind_count() != 0 || /cells_in_containers = /' src/infer.rs
if grep -qxF "$old" src/infer.rs; then exit 1; fi
