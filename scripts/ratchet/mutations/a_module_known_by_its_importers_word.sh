#!/bin/sh
# A module is known by the word each importer writes, so one folder under two
# words is two modules (#2636).
set -e
line='        (known != import.word()).then(|| known.to_string())'
[ "$(grep -cxF "$line" src/lib/imports.rs)" -eq 1 ] || {
  echo "where a module is given its name moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        (known != import.word()).then(|| known.to_string())$/        (known != import.word()).then(|| known.to_string()).filter(|_| false)/' src/lib/imports.rs
if grep -qxF "$line" src/lib/imports.rs; then exit 1; fi
