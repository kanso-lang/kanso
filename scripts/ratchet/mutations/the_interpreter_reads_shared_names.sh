#!/bin/sh
# The interpreter asks where it may write in place over a program whose names
# are parted, so that `p = q` over a parameter `p` does not let a write to `p`
# land in `q` (kanso#2604). This mutation asks over the names as written.
set -e
asked='    if !covers(program) {'
[ "$(grep -cxF "$asked" src/versions.rs)" -eq 1 ] || {
  echo "the parting before a question moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if !covers(program) {$/    if !covers(program) || true {/' src/versions.rs
if grep -qxF "$asked" src/versions.rs; then exit 1; fi
