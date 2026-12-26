#!/bin/sh
# A step's function is written again each time the emitter meets it. What
# follows a step that may do i/o is written as a function and in line, and
# both writings meet the next step, so a chain of n steps writes its last one
# 2 to the n times. senro's `migrated` spec has twelve lines of i/o that name
# their answers, and it became a gigabyte of ir.
#
# Nothing a short program prints moves. The defines of `stepped` in
# bench/compile_golden_modules.txt do.
set -e
grep -qxF '        let kept = self.twice > 0 && self.made == 0;' src/codegen.rs || {
  echo "the memory of written steps moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        let kept = self.twice > 0 && self.made == 0;$/        let kept = self.twice > 0 \&\& self.made == 0 \&\& false;/' src/codegen.rs
! grep -qxF '        let kept = self.twice > 0 && self.made == 0;' src/codegen.rs
