#!/bin/sh
# An argument nothing reads is refused as an effect thrown away whenever it
# may be one, so a number read out of a list is refused (kanso#2612).
set -e
grep -qF 's & DESC != 0 && s & ANYTHING != ANYTHING)' src/check/after_infer.rs || {
  echo "the thrown-away effect is asked for another way; rewrite this mutation" >&2
  exit 1
}
sed -i 's/s & DESC != 0 \&\& s & ANYTHING != ANYTHING)/s \& DESC != 0 \&\& ANYTHING != 0)/' src/check/after_infer.rs
grep -qF 's & DESC != 0 && ANYTHING != 0)' src/check/after_infer.rs
