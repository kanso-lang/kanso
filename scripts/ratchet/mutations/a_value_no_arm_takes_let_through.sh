#!/bin/sh
# A number, a string or a bool no arm takes is never noted, so check passes
# the call and the program ends at it (#2621, #2628).
set -e
f=src/infer/notes.rs
grep -q 'if open != 0 {' src/infer/notes.rs
sed -i 's/if open != 0 {/if open == TOP {/' "$f"
[ "$(grep -cF 'if open == TOP {' "$f")" -eq 1 ]
