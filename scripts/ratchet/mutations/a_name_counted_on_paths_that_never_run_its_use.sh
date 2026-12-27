#!/bin/sh
# `return go st if c` hands `st` on whole and the lines below read its fields,
# and no call does both. This mutation counts both, so the record is not handed
# over and a push onto its field copies. The output is the same; the mem vein's
# `a_step_that_hands_its_record_back_writes_in_place` allocates a copy a lap.
set -e
line='    of_body(var, body, Ask { reads: Reads::Bindings, at: Some(at) }).held'
grep -qxF "$line" src/linear/uses.rs || {
  echo "the paths are chosen elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/at: Some(at) }).held$/at: Some(at).filter(|_| false) }).held/' src/linear/uses.rs
if grep -qxF "$line" src/linear/uses.rs; then exit 1; fi
