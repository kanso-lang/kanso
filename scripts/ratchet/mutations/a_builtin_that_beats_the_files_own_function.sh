#!/bin/sh
# A function a program declares is the one its calls reach, whatever builtin
# shares the name. This mutation has native code build the builtin's description
# for a program's own `random` and `sleep`, which prints as `<io>`.
set -e
line='        if !shadows && matches!(name, "sleep" | "random") {'
grep -qxF "$line" src/codegen/calls.rs || {
  echo "the two builtins are emitted elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if !shadows && matches!(name, "sleep" | "random") {$/        if matches!(name, "sleep" | "random") {/' src/codegen/calls.rs
if grep -qxF "$line" src/codegen/calls.rs; then exit 1; fi
