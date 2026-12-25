#!/bin/sh
# An arm for a typeset that hands its value on answers every member of the
# typeset at every call, whatever the call handed it.
set -e
f=src/outcomes.rs
line='        Pattern::Var(n, _) | Pattern::Annotated { name: n, .. } => n == name,'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for an annotated parameter moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        Pattern::Var(n, _) | Pattern::Annotated { name: n, .. } => n == name,$/        Pattern::Var(n, _) => n == name,/' "$f"
grep -qxF '        Pattern::Var(n, _) => n == name,' src/outcomes.rs
