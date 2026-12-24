#!/bin/sh
# Stage a scanner's record built wherever its slot may hold something else.
# The record is then made on the heap once a lap, and the mem fixture
# a_none_crosses_a_beat_carry_in_two_words reads sh_rec 64,000 where it is 0.
set -e
[ "$(grep -c '^ *<= CARRY_SLOTS;$' src/codegen/emit.rs)" -eq 1 ]
sed -i.bak 's/^\( *\)<= CARRY_SLOTS;$/\1<= CARRY_SLOTS \&\& !held.iter().flatten().any(|(ty, _, _)| self.escape.aside(ty));/' src/codegen/emit.rs
rm -f src/codegen/emit.rs.bak
[ "$(grep -c '^ *<= CARRY_SLOTS;$' src/codegen/emit.rs)" -eq 0 ]
