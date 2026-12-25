#!/bin/sh
# A refusal names a module by its folder where the file has a word of its own
# for it (#2636).
set -e
line='        if taken || known == import.word() {'
[ "$(grep -cxF "$line" src/lib/imports.rs)" -eq 1 ] || {
  echo "where a refusal takes the file's words moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if taken || known == import.word() {$/        if !taken || known == import.word() {/' src/lib/imports.rs
if grep -qxF "$line" src/lib/imports.rs; then exit 1; fi
