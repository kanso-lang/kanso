#!/bin/sh
# A browser build stops asking whether its program reaches what a page does not
# have (#2573), so a page that reads a file is built and fails in the tab.
set -e
A='        diags = crate::target::check(program);'
grep -qF "$A" src/check.rs || {
  echo "the target check moved; this mutation needs rewriting" >&2
  exit 1
}
A="$A" awk '$0 == ENVIRON["A"] { next } { print }' src/check.rs > src/check.rs.mut
mv src/check.rs.mut src/check.rs
! grep -qF "$A" src/check.rs
