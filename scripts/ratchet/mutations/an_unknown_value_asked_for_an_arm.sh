#!/bin/sh
# A value the checker knows nothing about is taken for a number, a string and
# a bool, so what comes out of a list is refused by arms that take it.
set -e
f=src/infer/notes.rs
grep -q 'match set & ANYTHING == ANYTHING {' src/infer/notes.rs
sed -i 's/match set & ANYTHING == ANYTHING {/match set == 0 {/' "$f"
[ "$(grep -cF 'match set == 0 {' "$f")" -eq 1 ]
