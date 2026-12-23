#!/bin/sh
# A bare name is read as an import's wherever the import exports it, though
# the function that says it binds it. An import nothing asks for is then
# counted as used by any parameter spelled like one of its names.
set -e
grep -q '&& !bound.contains(&name)' src/lib/imports.rs || {
  echo "mark_bare_quals stopped asking what is bound; this mutation needs rewriting" >&2
  exit 1
}
[ "$(grep -c '&& !bound.contains(&name)' src/lib/imports.rs)" -eq 1 ]
sed -i 's/ && !bound\.contains(&name)//' src/lib/imports.rs
[ "$(grep -c '&& !bound.contains(&name)' src/lib/imports.rs)" -eq 0 ]
