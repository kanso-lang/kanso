#!/bin/sh
# What `play` answers kept as any constant's answer is, so a second run goes on
# with the lists and maps the first one grew.
set -e
line='    if (built.tag == K_DESC) {'
[ "$(grep -cxF "$line" src/runtime/perm.c)" -eq 1 ] || {
  echo "the test for a constant that answers work moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if (built.tag == K_DESC) {$/    if (0) {/' src/runtime/perm.c
[ "$(grep -cxF "$line" src/runtime/perm.c)" -eq 0 ]
