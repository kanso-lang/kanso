#!/bin/sh
# An import's arm that takes what the program's own arm takes is never reached, so
# it is dropped and the name is the program's alone. This mutation keeps it, and
# native code sends a `group_by` of the program's own to std/list's. The micro
# golden `a_function_named_like_an_imported_function_is_the_programs` prints it.
set -e
line='    if own.is_empty() {'
grep -qxF "$line" src/lib.rs || {
  echo "the arms are dropped elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if own.is_empty() {$/    if !own.is_empty() || own.is_empty() {/' src/lib.rs
if grep -qxF "$line" src/lib.rs; then exit 1; fi
