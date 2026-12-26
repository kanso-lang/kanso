#!/bin/sh
# A name that is a constant and a function at once means the constant. Read as
# both where the pass learns what calls do, and as the constant where it
# writes them, a call is asked for a copy nobody made: a table of jobs named
# for the function that derives it is worked, and no job in it runs.
set -e
line='            if group.iter().any(|&at| fns[at as usize].params.is_empty()) {'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the reading of a constant moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            if group\.iter()\.any(|&at| fns\[at as usize\]\.params\.is_empty()) {$/            if group.iter().all(|\&at| fns[at as usize].params.is_empty()) {/' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
