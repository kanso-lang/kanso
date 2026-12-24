#!/bin/sh
# A function that only hands a none on is asked for an arm of its own, though
# the function it hands it to has one.
set -e
f=src/check/handed_on.rs
line='        arms > 0'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the answer about a wrapper moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        arms > 0$/        arms > 64/' "$f"
grep -qxF '        arms > 64' src/check/handed_on.rs
