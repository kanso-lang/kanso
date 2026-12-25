#!/bin/sh
# An operand that arrives by a parameter is refused at the call that passed it
# (#2629). This mutation never asks who called, so the report names the line
# the operator is written on, and nothing at all where that is the library's.
set -e
line='            let taken = param_written_at(owner, span).filter(|&pos| seen.insert((at, pos)));'
[ "$(grep -cxF "$line" src/check/after_infer.rs)" -eq 1 ] || {
  echo "the call an operand came by moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/param_written_at(owner, span).filter(|&pos| seen.insert((at, pos)));$/param_written_at(owner, span).filter(|\&pos| seen.insert((at, pos)) \&\& false);/' src/check/after_infer.rs
if grep -qxF "$line" src/check/after_infer.rs; then exit 1; fi
