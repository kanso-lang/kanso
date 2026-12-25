#!/bin/sh
# A file that calls two modules by one word is not asked which it means
# (#2636).
set -e
line='            clashes.push(one_word_for_two(earlier, import));'
[ "$(grep -cxF "$line" src/lib/imports.rs)" -eq 1 ] || {
  echo "where a file is asked for a second word moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            clashes.push(one_word_for_two(earlier, import));$/            let _ = one_word_for_two(earlier, import);/' src/lib/imports.rs
if grep -qxF "$line" src/lib/imports.rs; then exit 1; fi
