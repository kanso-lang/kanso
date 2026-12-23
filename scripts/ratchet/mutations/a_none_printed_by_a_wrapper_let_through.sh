#!/bin/sh
# A none a function prints, or hands to one that does, is taken for handled.
set -e
f=src/check/handed_on.rs
grep -q 'if is_held(e) {' src/check/handed_on.rs
[ "$(grep -cxF '        if is_held(e) {' "$f")" -eq 1 ] || {
  echo "the test for a value read in place moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i '/^        if is_held(e) {$/{n;s/^            return false;$/            return true;/}' "$f"
[ "$(grep -A1 -xF '        if is_held(e) {' "$f" | grep -cxF '            return true;')" -eq 1 ]
