#!/bin/sh
# A lap that writes into a value and returns early is let off the reads its
# other lines make, since the return leaves them unreached. A line above the
# return has run by then. This lets that one off too.
set -e
line='    if tally.spared && effective_uses_within(p, f, body) > 1 {'
[ "$(grep -cxF "$line" src/linear/fields.rs)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if tally\.spared && effective_uses_within(p, f, body) > 1 {$/    if tally.spared \&\& effective_uses_within(p, f, body) > 9 {/' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
