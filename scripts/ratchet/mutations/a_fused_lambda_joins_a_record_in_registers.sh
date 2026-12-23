#!/bin/sh
# A lambda applied where it is written is emitted in place, and its answer is
# joined with a failure passing through. The join holds one boxed word, so a
# record answered in registers is built before it. Without that a program that
# maps a function answering such a record does not build.
set -e
old='                let out = self.as_value(f, \&out);'
grep -qx "$(printf '%s' "$old" | sed 's/\\&/\&/')" src/codegen/calls.rs
sed -i.bak "/^$old\$/d" src/codegen/calls.rs
rm -f src/codegen/calls.rs.bak
! grep -q 'let out = self.as_value(f, &out);' src/codegen/calls.rs
