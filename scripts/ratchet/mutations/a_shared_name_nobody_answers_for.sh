#!/bin/sh
# A module and its import may both declare a name, and a bare call reaches the arms
# of both under a spelling of their own. This mutation leaves that spelling out of
# the ownership analysis, which then finds no caller for either and takes every
# write in them as safe. `tests/shared_names.rs` prints the overwritten list.
set -e
line='            .filter(|d| !d.synthetic || mentions.in_decl.contains_key(d.name.as_str()))'
grep -qxF "$line" src/linear.rs || {
  echo "the declarations are chosen elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            .filter(|d| !d.synthetic || mentions.in_decl.contains_key(d.name.as_str()))$/            .filter(|d| !d.synthetic)/' src/linear.rs
if grep -qxF "$line" src/linear.rs; then exit 1; fi
