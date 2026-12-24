#!/bin/sh
# Answer an integer past int64 with none, as though its digits were no number.
# std/json then says "invalid number", and the spec
# an_integer_past_int64_reads_whole_on_every_engine finds that where the whole
# integer should be.
set -e
grep -q '^    if (range) return k_int_of_digits(data, len);$' src/runtime/numbers.c
sed -i.bak 's|^    if (range) return k_int_of_digits(data, len);$|    if (range) { KValue v; v.tag = K_NONE; v.payload = 0; return v; }|' src/runtime/numbers.c
rm -f src/runtime/numbers.c.bak
grep -q '^    if (range) { KValue v; v.tag = K_NONE; v.payload = 0; return v; }$' src/runtime/numbers.c
