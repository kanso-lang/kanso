#!/bin/sh
# A call into the library returns to the line that made it, so it cannot be a
# jump. A call is one when every function of that name and argument count is the
# library's. This mutation asks about the name alone, and `std/list`'s one
# argument `tally` answers for a program's own three argument one: the program's
# loop takes a frame a lap and `tests/play_verb.rs` runs out of stack.
set -e
line='        let mut arms = self.decls_named(name).filter(|d| d.params.len() == n).peekable();'
grep -qxF "$line" src/codegen/emit.rs || {
  echo "the crossing is decided elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        let mut arms = self.decls_named(name).filter(|d| d.params.len() == n).peekable();$/        let mut arms = self.decls_named(name).take(1).peekable();/' src/codegen/emit.rs
if grep -qxF "$line" src/codegen/emit.rs; then exit 1; fi
