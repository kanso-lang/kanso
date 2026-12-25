#!/bin/sh
# The first folder called what a shipped module is takes its name (#2636).
set -e
line='            let n = self.of_a_name.entry(last.to_string()).or_insert(u32::from(shipped));'
[ "$(grep -cxF "$line" src/lib/imports.rs)" -eq 1 ] || {
  echo "where a shipped module's name is kept for it moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/\.or_insert(u32::from(shipped));$/.or_insert(u32::from(shipped) * 0);/' src/lib/imports.rs
if grep -qxF "$line" src/lib/imports.rs; then exit 1; fi
