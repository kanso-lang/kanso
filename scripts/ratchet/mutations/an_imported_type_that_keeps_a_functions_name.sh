#!/bin/sh
# A program's own function named like a type an import declares is what the name
# calls. This mutation leaves the import's type under that name too, so the
# compiler reads the call as building a record nobody holds and the next push
# writes into a list the caller still has. The micro golden
# `a_function_named_like_an_imported_type_is_the_programs` prints it.
set -e
line='    if taken.is_empty() {'
grep -qxF "$line" src/lib.rs || {
  echo "the import's type gives way elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if taken.is_empty() {$/    if !taken.is_empty() || taken.is_empty() {/' src/lib.rs
if grep -qxF "$line" src/lib.rs; then exit 1; fi
