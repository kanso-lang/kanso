#!/bin/sh
# The walk a browser build takes reads a name a body binds as the function an
# import calls by it.
set -e
f=src/target.rs
line='    let declared = |name: &str, bound: &[&str]| !bound.contains(&name);'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the test for a bound name moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/!bound.contains(&name);/!bound.contains(\&name) || !name.is_empty();/' "$f"
grep -q '!bound.contains(&name) || !name.is_empty();' src/target.rs
