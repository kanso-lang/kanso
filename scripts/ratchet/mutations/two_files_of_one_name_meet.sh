#!/bin/sh
# Two modules with an `index.html` each are given one name for the two (#2624),
# as two folders of one name were (#2636).
set -e
line='            *n += 1;'
[ "$(grep -cxF "$line" src/lib/imports.rs)" -eq 1 ] || {
  echo "where modules of one name are counted moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            \*n += 1;$/            *n = 1;/' src/lib/imports.rs
if grep -qxF "$line" src/lib/imports.rs; then exit 1; fi
