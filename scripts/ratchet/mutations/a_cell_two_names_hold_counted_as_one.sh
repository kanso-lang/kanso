#!/bin/sh
# A cell two names hold is one holder of its answer. Counting only the
# answer takes a write in place that the other name reads through the cell.
set -e
grep -q "at == 0 \&\& Rc::strong_count(\&cell) > 3" src/eval/calls.rs || {
  echo "the count of a cell moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i "s/at == 0 \&\& Rc::strong_count(\&cell) > 3/at == 0 \&\& false/" src/eval/calls.rs
