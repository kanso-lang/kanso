#!/bin/sh
# Work that writes what it sees is lifted and run during a sleep (#2622).
set -e
f=src/ahead.rs
grep -qF '(lifts(program) || pools(program)) && !crate::debug::held(program)' src/ahead.rs
sed -i 's/(lifts(program) || pools(program)) && !crate::debug::held(program)/lifts(program) || pools(program)/' "$f"
[ "$(grep -cF '    lifts(program) || pools(program)' "$f")" -eq 1 ]
