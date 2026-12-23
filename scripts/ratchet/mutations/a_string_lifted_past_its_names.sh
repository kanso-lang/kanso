#!/bin/sh
# A string spelled twice is lifted above the statement that spells it only
# when every name it reads is bound above that statement (kanso#2609). This
# mutation lifts it regardless, so a string under a guard reads a name that is
# not bound yet and neither engine can run the program.
set -e
kept='            repeated.retain(|(_, string)| !reads_any(string, &below));'
[ "$(grep -cxF "$kept" src/lib/hoist.rs)" -eq 1 ] || {
  echo "the names a lifted string reads moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            repeated\.retain(|(_, string)| !reads_any(string, &below));$/            let _ = \&below;/' src/lib/hoist.rs
if grep -qxF "$kept" src/lib/hoist.rs; then exit 1; fi
