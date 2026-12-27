#!/bin/sh
# A function made in a loop may capture an element the loop writes into.
#
# The function runs later, and starts from what the list has grown into.
set -e
line='Expr::Lambda { .. } => !self.reaches(p, e, ctx),'
[ "$(grep -cF "$line" src/linear/elements.rs)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/Expr::Lambda { \.\. } => !self\.reaches(p, e, ctx),/Expr::Lambda { .. } => true || self.reaches(p, e, ctx),/' src/linear/elements.rs
if grep -qF "$line" src/linear/elements.rs; then exit 1; fi
