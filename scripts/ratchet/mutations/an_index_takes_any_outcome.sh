#!/bin/sh
# An outcome has nothing to index, so an index is asked what it was handed as a
# field read is. This stops asking, and `os/read_file path .> (t -> effect
# t[1])` compiles and fails when the file is missing.
set -e
old='            note_arrivals(ctx, INDEXED, *span, &[b]);'
[ "$(grep -cxF "$old" src/infer.rs)" -eq 1 ]
sed -i.bak \
  -e '/^            note_arrivals(ctx, INDEXED, \*span, &\[b\]);$/d' \
  -e '/^                note_named(ctx, INDEXED, \*span, 0, b, b);$/d' src/infer.rs
rm -f src/infer.rs.bak
! grep -q 'ctx, INDEXED' src/infer.rs
