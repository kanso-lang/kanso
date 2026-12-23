#!/bin/sh
# Never take a write's value on the holder count alone, as before 2026-09-28.
#
# A loop seeded from a name its caller reads again copies its accumulator on
# every lap in the interpreter, and the allocations grow with the square of
# the laps.
set -e
asked='        self.writes_in_place(span, frame) || (alone && self.moved_here(span, frame))'
[ "$(grep -cxF "$asked" src/eval.rs)" -eq 1 ] || {
  echo "a write asks for its place another way; rewrite this mutation" >&2
  exit 1
}
sed -i 's/|| (alone \&\& self.moved_here(span, frame))/|| (alone \&\& false \&\& self.moved_here(span, frame))/' src/eval.rs
if grep -qxF "$asked" src/eval.rs; then exit 1; fi
