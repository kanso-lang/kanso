#!/bin/sh
# Type a division as answering a number alone. A zero divisor answers a value,
# so a compiled build then computes on that value's words, and the runtime
# corpus fixture arithmetic_on_a_modulo_by_zero_is_refused reads a number where
# the refusal belongs. A remainder by a word is typed as a word, which is what
# leaves the parameter an int and nothing else; a quotient may be a bignum, so
# the `/` fixture's arithmetic tests the tag and refuses either way.
set -e
old='                    STR | REC | known | numeric_result(op, a, b)'
[ "$(grep -cxF "$old" src/infer.rs)" -eq 1 ]
sed -i.bak 's#^                    STR | REC | known | numeric_result(op, a, b)$#                    known | numeric_result(op, a, b)#' src/infer.rs
rm -f src/infer.rs.bak
! grep -qxF "$old" src/infer.rs
