#!/bin/sh
# An arm's body is compiled with what the arms above it left, so the text under
# a `_:os/file_not_found` arm is a string and a decode of it frees what it
# built. This compiles every arm with what the whole group is handed, a string
# or that record, and the decode's cohort in tests/cohort.rs never fires.
set -e
old='            if own & !FAIL != 0 && own != group {'
[ "$(grep -cxF "$old" src/codegen.rs)" -eq 1 ]
sed -i.bak 's/^            if own & !FAIL != 0 \&\& own != group {$/            if false \&\& own != group {/' src/codegen.rs
rm -f src/codegen.rs.bak
! grep -qxF "$old" src/codegen.rs
