#!/bin/sh
# A binding whose name an imported typeset has too is refused as the typeset.
set -e
f=src/check.rs
line='            shadowable.push((from, diags.len(), name.as_str()));'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the typeset refusal moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            shadowable.push((from, diags.len(), name.as_str()));$/            let _ = name;/' "$f"
grep -qxF '            let _ = name;' src/check.rs
