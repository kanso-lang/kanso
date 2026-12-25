#!/bin/sh
# What a parameter holds is joined over the calls, so an arm that reads it may
# be one no such call reaches (#2633). This mutation refuses the arm's own
# line, so `contains 8` over a list is refused for the arm that takes strings.
set -e
line='        crate::library::is_library_file(&owner.file) || param_written_at(owner, e.span()).is_some()'
[ "$(grep -cxF "$line" src/check/after_infer.rs)" -eq 1 ] || {
  echo "what is left to the calls moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        crate::library::is_library_file(&owner.file) || param_written_at(owner, e.span()).is_some()$/        crate::library::is_library_file(\&owner.file) || (param_written_at(owner, e.span()).is_some() \&\& false)/' src/check/after_infer.rs
if grep -qxF "$line" src/check/after_infer.rs; then exit 1; fi
