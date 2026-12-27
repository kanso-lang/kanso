#!/bin/sh
# A record's field is asked about when an arm writes into it, or hands it to a
# function that does. This mutation forgets the second, so a string only a
# helper joins onto is copied each lap and its mem golden grows with the
# square of the laps.
set -e
line='    fields.extend(given.iter().filter(|(_, to)| params.contains(to)).map(|(f, _)| f.to_string()));'
[ "$(grep -cxF "$line" src/linear.rs)" -eq 1 ] || {
  echo "the fields handed to a writer are gathered elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    fields.extend(given.iter().filter(|(_, to)| params.contains(to))/    fields.extend(given.iter().take(0).filter(|(_, to)| params.contains(to))/' src/linear.rs
if grep -qxF "$line" src/linear.rs; then exit 1; fi
