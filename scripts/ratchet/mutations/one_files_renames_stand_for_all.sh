#!/bin/sh
# Of two files in one module that import one folder, the first file's renames
# are read for both (#2636).
set -e
line='            let same = |i: &ast::Import| i.path == import.path && i.renames == import.renames;'
[ "$(grep -cxF "$line" src/lib/modules.rs)" -eq 1 ] || {
  echo "where a module's imports are gathered moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            let same = .*$/            let same = |i: \&ast::Import| i.path == import.path;/' src/lib/modules.rs
if grep -qxF "$line" src/lib/modules.rs; then exit 1; fi
