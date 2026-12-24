#!/bin/sh
# An arm for none adds its answer to a call whose argument is never a none.
set -e
f=src/infer.rs
line='                if params.iter().zip(&*arg_sets).any(|(p, s)| never_none(p, *s)) {'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for an arm no none reaches moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/any(|(p, s)| never_none(p, \*s)) {/any(|(p, s)| never_none(p, *s) \&\& *s == 0) {/' "$f"
grep -q 'never_none(p, \*s) && \*s == 0' src/infer.rs
