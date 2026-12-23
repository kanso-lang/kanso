#!/bin/sh
# An arm for none is counted at every call, so a function that hands a none on
# answers one where the call handed it none.
set -e
f=src/infer.rs
line='    set & (NONE | DESC) == 0 && is_none(pat)'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for a call that holds no none moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    set & (NONE | DESC) == 0 && is_none(pat)$/    set \& (NONE | DESC) == 0 \&\& is_none(pat) \&\& false/' "$f"
grep -qxF '    set & (NONE | DESC) == 0 && is_none(pat) && false' src/infer.rs
