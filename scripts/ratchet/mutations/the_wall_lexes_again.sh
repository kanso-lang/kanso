#!/bin/sh
# `>>` lexes as two `>` comparisons instead of `Tok::Seq`.
#
# Without the `>>` arm in the lexer, every sequenced expression fails to parse
# with an error about comparisons instead of chaining effects in order.
set -e
f=src/lexer.rs
grep -q 'Tok::Seq' src/lexer.rs
line="        if c == '>' && s.peek(1) == Some('>') {"
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the >> lexer arm moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i "s/^        if c == '>' \&\& s.peek(1) == Some('>') {\$/        if false \&\& c == '>' \&\& s.peek(1) == Some('>') {/" "$f"
if grep -qxF "$line" "$f"; then exit 1; fi
