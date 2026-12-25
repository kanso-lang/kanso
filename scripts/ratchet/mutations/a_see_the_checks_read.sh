#!/bin/sh
# The checks read `debug/see` as a function of its own, and refuse a none handed to it (#2622).
set -e
f=src/debug.rs
grep -qF 'held(program).then(|| {' src/debug.rs
sed -i 's/held(program).then(|| {/(held(program) \&\& program.fns.is_empty()).then(|| {/' "$f"
[ "$(grep -cF 'program.fns.is_empty()).then(|| {' "$f")" -eq 1 ]
