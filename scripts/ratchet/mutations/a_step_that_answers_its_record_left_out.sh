#!/bin/sh
# A step that hands its record back on some laps and rebuilds it on the others
# answers a record nothing else holds. This mutation forgets the first half, so
# the loop around the step copies. The output is the same; the mem vein's
# `a_step_that_hands_its_record_back_writes_in_place` allocates a copy a lap.
set -e
line='                        || self.records_answered.contains(&group)'
grep -qxF "$line" src/linear.rs || {
  echo "what a step answers is asked elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                        || self.records_answered.contains(&group)$/                        || false \&\& self.records_answered.contains(\&group)/' src/linear.rs
if grep -qxF "$line" src/linear.rs; then exit 1; fi
