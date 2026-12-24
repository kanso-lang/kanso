#!/bin/sh
# An arm for a typeset that hands its value on answers every member of the
# typeset at every call, whatever the call handed it.
set -e
f=src/outcomes.rs
line='        Pattern::Annotated { name: n, .. } => n == name && !inside,'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for an annotated parameter moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        Pattern::Annotated { name: n, .. } => n == name && !inside,$/        Pattern::Annotated { name: n, .. } => n == name \&\& inside \&\& !inside,/' "$f"
grep -qxF '        Pattern::Annotated { name: n, .. } => n == name && inside && !inside,' src/outcomes.rs
