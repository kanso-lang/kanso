#!/bin/sh
# A name bound again keeps the name it covers, so the beat analysis takes a
# rebuilt value for the parameter handed in and the rewind frees it (#2604).
set -e
grep -q '^    let covers = crate::versions::covers(&program);' src/codegen.rs || {
  echo "the emitter stopped parting bound names; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    let covers = crate::versions::covers(&program);/    let covers = false;/' src/codegen.rs
[ "$(grep -c '^    let covers = false;' src/codegen.rs)" -eq 1 ]
