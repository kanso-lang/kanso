#!/bin/sh
# A test file writes `json/x` for the module it sits beside, and is told no
# such name exists where the program holds another `json` (#2636).
set -e
line='        if !program.imports.iter().any(|i| i.word() == import.word()) {'
[ "$(grep -cxF "$line" src/lib/imports.rs)" -eq 1 ] || {
  echo "where a test file's own module is named moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if !program.imports.iter().any(|i| i.word() == import.word()) {$/        if program.imports.iter().any(|i| i.word() == import.word()) {/' src/lib/imports.rs
if grep -qxF "$line" src/lib/imports.rs; then exit 1; fi
