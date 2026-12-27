#!/bin/sh
# A join writes in place when nothing outside it holds the string on the paths
# that run it. This mutation counts every path, so a loop whose way out prints
# the string twice copies it each lap.
set -e
line='    (of(var, join, Reads::Bindings.into()).held, effective_uses_at(var, body, join))'
[ "$(grep -cxF "$line" src/linear/uses.rs)" -eq 1 ] || {
  echo "the uses around a join are counted elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    (of(var, join, Reads::Bindings.into()).held, effective_uses_at(var, body, join))$/    (of(var, join, Reads::Bindings.into()).held, of_body(var, body, Reads::Bindings.into()).held)/' src/linear/uses.rs
if grep -qxF "$line" src/linear/uses.rs; then exit 1; fi
