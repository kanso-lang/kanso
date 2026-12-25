#!/bin/sh
# A number, a string or a bool no arm takes is never noted, so check passes
# the call and the program ends at it (#2621).
set -e
f=src/infer.rs
grep -q 'let left = set & ctx.unlisted\[row + pos\];' src/infer.rs
sed -i 's/let left = set & ctx.unlisted\[row + pos\];/let left = set \& ctx.unlisted[row + pos] \& 0;/' "$f"
[ "$(grep -cF 'ctx.unlisted[row + pos] & 0;' "$f")" -eq 1 ]
