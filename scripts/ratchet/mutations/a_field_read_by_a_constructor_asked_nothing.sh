#!/bin/sh
# A constructor may build into a parameter its arguments read the fields of,
# when every caller hands the parameter over, so such a read asks for that.
# This mutation asks nothing for one, so a record rebuilt from the one it
# replaces takes storage of its own.
set -e
line='                        self.building |= builds;'
[ "$(grep -cxF "$line" src/linear/fields.rs)" -eq 1 ] || {
  echo "a constructor's reads are asked about elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^                        self.building |= builds;$/d' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
