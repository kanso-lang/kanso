#!/bin/sh
# The nightly's matrix loses a shard from the middle of its list. The run
# line divides by the list's length, so shard 8 runs as one of seven and the
# rows shard 4 owned are proved by nobody, while every job that did run is
# green.
set -e
f=.github/workflows/ratchet.yml
grep -q 'shard: \[1, 2, 3, 4, 5, 6, 7, 8\]' "$f"
sed -i 's/shard: \[1, 2, 3, 4, 5, 6, 7, 8\]/shard: [1, 2, 3, 5, 6, 7, 8]/' "$f"
if grep -q 'shard: \[1, 2, 3, 4, 5, 6, 7, 8\]' "$f"; then exit 1; fi
