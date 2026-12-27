#!/bin/sh
# The ownership walk settles only the parameters something asks about, and a
# write into a parameter asks whether every caller hands it over. This mutation
# asks nothing for one, so a helper that pushes onto the list it is given
# answers a new list, and its mem golden allocates once a lap.
set -e
line='                                self.want(arg, Want::Whole);'
[ "$(grep -cxF "$line" src/linear/fields.rs)" -eq 1 ] || {
  echo "a written parameter is asked about elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^                                self.want(arg, Want::Whole);$/d' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
