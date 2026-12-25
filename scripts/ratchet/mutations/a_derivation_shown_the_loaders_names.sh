#!/bin/sh
# A derivation is shown a module under the number the loader gave it, and
# writes kanso from it (#2636).
set -e
line='            named.insert(known.clone(), import.word().to_string());'
[ "$(grep -cxF "$line" src/lib/imports.rs)" -eq 1 ] || {
  echo "where a derivation is given the entry's words moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            named.insert(known.clone(), import.word().to_string());$/            let _ = import.word();/' src/lib/imports.rs
if grep -qxF "$line" src/lib/imports.rs; then exit 1; fi
