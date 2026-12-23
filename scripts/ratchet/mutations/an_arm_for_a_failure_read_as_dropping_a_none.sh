#!/bin/sh
# An arm picked for a failure in one position is read as dropping the none in
# another.
set -e
f=src/check/handed_on.rs
line='                Pattern::Wildcard(_) if !names_another(&d.params, pos) => return false,'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for a wildcard moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/if !names_another(&d.params, pos) => return false,/if !names_another(\&d.params, pos) || true => return false,/' "$f"
grep -q 'names_another(&d.params, pos) || true => return false,' src/check/handed_on.rs
