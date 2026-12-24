#!/bin/sh
# Of two records one group answers, neither keeps the registers (#2576): a
# scanner that answers a token or the end builds every token.
set -e
A='        if groups.is_disjoint(&taken) {'
grep -qF "$A" src/escape.rs || {
  echo "the choice between two records moved; this mutation needs rewriting" >&2
  exit 1
}
B='        if aside.iter().all(|(t, g)| t == ty || groups.is_disjoint(g)) {'
A="$A" B="$B" awk '$0 == ENVIRON["A"] { print ENVIRON["B"]; next } { print }' \
  src/escape.rs > src/escape.rs.mut
mv src/escape.rs.mut src/escape.rs
grep -qF "$B" src/escape.rs
