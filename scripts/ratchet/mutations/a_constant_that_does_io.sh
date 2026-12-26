#!/bin/sh
# A constant is worked out once, when something first reads it, so one that does
# IO is refused with the function that would do it. This lets it through.
set -e
line='        if decl.params.is_empty() && does.io && !runs(&decl.name) {'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the line this breaks moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's@^        if decl\.params\.is_empty() \&\& does\.io \&\& !runs(\&decl\.name) {$@        if decl.params.is_empty() \&\& does.io \&\& decl.name.is_empty() {@' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
