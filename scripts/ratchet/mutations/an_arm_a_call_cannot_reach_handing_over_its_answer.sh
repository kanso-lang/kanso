#!/bin/sh
# What a call's answer hands over once it runs is read off an arm the call
# cannot reach.
set -e
f=src/infer.rs
line='                if k - start < 64 {'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the record of an unreached arm moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                if k - start < 64 {$/                if k < start {/' "$f"
grep -q '^                if k < start {$' src/infer.rs
