#!/bin/sh
# As an_import_takes_a_modules_name, for the file a person plays (#2635).
set -e
line='    all_markers.extend(check::marker_names(deps).into_iter().filter(|m| !own.contains(m.as_str())));'
[ "$(grep -cxF "$line" src/lib/imports.rs)" -eq 1 ] || {
  echo "where a file's markers are gathered moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    all_markers.extend(check::marker_names(deps).into_iter().filter(|m| !own.contains(m.as_str())));$/    all_markers.extend(check::marker_names(deps).into_iter().filter(|_| !own.is_empty()));/' src/lib/imports.rs
if grep -qxF "$line" src/lib/imports.rs; then exit 1; fi
