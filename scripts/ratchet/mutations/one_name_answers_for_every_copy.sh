#!/bin/sh
# A function under two names is one piece of source, and what the ownership
# analysis grants is keyed by its position. A write is in place only where every
# name proves it. This mutation asks one name, so a call to the other writes into
# a list its caller holds. `tests/shared_names.rs` prints it.
set -e
line='                if !proved.iter().all(|p| p.contains(site)) {'
grep -qxF "$line" src/linear.rs || {
  echo "the copies are compared elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                if !proved.iter().all(|p| p.contains(site)) {$/                if !proved.iter().any(|p| p.contains(site)) {/' src/linear.rs
if grep -qxF "$line" src/linear.rs; then exit 1; fi
