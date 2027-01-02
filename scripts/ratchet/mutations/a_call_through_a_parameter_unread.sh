#!/bin/sh
# A call through a parameter that holds functions is a call of each of them.
# This mutation hands them nothing, so a function reached with a record through
# the name it was given keeps the int its direct calls pass.
set -e
old='    let callees = ctx.holds[&param].clone();'
[ "$(grep -cxF "$old" src/infer.rs)" -eq 1 ] || {
  echo "call_through's walk moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    let callees = ctx\.holds\[&param\]\.clone();$/    let callees: Vec<Callee<'\''_>> = Vec::new();/' src/infer.rs
if grep -qxF "$old" src/infer.rs; then exit 1; fi
