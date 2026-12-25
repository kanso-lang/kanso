#!/bin/sh
# A name a module declares is its own, whatever an import calls by it
# (#2635). This mutation reads an import's type with no fields first, so a
# call to the module's own function of that name is refused.
set -e
line='    all_markers.extend(brought.filter(|m| !all_names.contains(m.as_str())));'
[ "$(grep -cxF "$line" src/lib/modules.rs)" -eq 1 ] || {
  echo "where a module's markers are gathered moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    all_markers.extend(brought.filter(|m| !all_names.contains(m.as_str())));$/    all_markers.extend(brought);/' src/lib/modules.rs
if grep -qxF "$line" src/lib/modules.rs; then exit 1; fi
