#!/bin/sh
# The narrowing finds its three words by one byte each, eight bytes a pass, and
# compares the word where one lands (2026-10-23). This mutation goes back to
# the two-way search for each word, and the emitter's row is the witness: the
# tab hands its module over in pieces and narrows nothing.
set -e
f=src/codegen/narrow.rs
n=$(grep -cE 'lines_holding_at\(ir, "[a-z ]+", [0-9]\)' src/codegen/narrow.rs)
[ "$n" -eq 3 ] || { echo "the narrowing changed shape ($n); rewrite this" >&2; exit 1; }
sed -i -E 's/lines_holding_at\(ir, ("[a-z ]+"), [0-9]\)/lines_holding(ir, \1)/' "$f"
! grep -qE 'lines_holding_at\(ir, "' "$f"
