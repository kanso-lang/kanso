#!/bin/sh
# A name bound again keeps the name it covers, so the beat analysis takes a
# rebuilt value for the parameter handed in and the rewind frees it, and a
# write to one version lands in another (#2604).
set -e
asked='        if covered(decl) {'
[ "$(grep -cxF "$asked" src/versions.rs)" -eq 1 ] || {
  echo "the parting of bound names moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if covered(decl) {$/        if false \&\& covered(decl) {/' src/versions.rs
if grep -qxF "$asked" src/versions.rs; then exit 1; fi
