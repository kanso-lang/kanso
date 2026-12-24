#!/bin/sh
# An arm for none is counted at every call, so a function that hands a none on
# answers one where the call handed it none.
set -e
f=src/infer.rs
line='    set & MISS == 0 && matches!(pat, Pattern::Nullary(name, _) if name == "none")'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for a call that holds no none moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    set & MISS == 0 && matches/    set \& MISS == 0 \&\& false \&\& matches/' "$f"
grep -q '^    set & MISS == 0 && false && matches' src/infer.rs
