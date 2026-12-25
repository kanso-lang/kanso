#!/bin/sh
# A function that only renames a builtin is held to it at each call (#2631).
# This mutation leaves it to the body, where one caller's string hides
# another's number.
set -e
line='            if let Some(builtin) = renamed_builtin(&program.fns[ctx.group_members[start]]) {'
[ "$(grep -cxF "$line" src/infer.rs)" -eq 1 ] || {
  echo "the rename check moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/if let Some(builtin) = renamed_builtin(&program.fns\[ctx.group_members\[start\]\]) {$/if let Some(builtin) = renamed_builtin(\&program.fns[ctx.group_members[start]]).filter(|_| false) {/' src/infer.rs
if grep -qxF "$line" src/infer.rs; then exit 1; fi
