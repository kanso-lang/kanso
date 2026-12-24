#!/bin/sh
# A call of a function a body was handed is read as a call of the import's
# function of that name, so what the import takes is asked of the argument.
set -e
f=src/outcomes.rs
line='                        } else if is_local(held, name) {'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for a parameter called moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                        } else if is_local(held, name) {$/                        } else if name.is_empty() {/' "$f"
grep -qxF '                        } else if name.is_empty() {' src/outcomes.rs
