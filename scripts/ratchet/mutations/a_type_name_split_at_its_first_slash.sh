#!/bin/sh
# A type name inside a shape is several names: `map[string decimal/decimal]`
# holds one that is qualified. The import check scans the runs of name
# characters and marks the qualified ones. This mutation hands it the whole
# spelling, which splits at its first slash and answers `map[string decimal`, a
# qualifier no import matches, so micro/a_type_inside_a_shape is refused for an
# import it does not use.
set -e
grep -q '^        for part in name.split(|c: char| {$' src/lib/imports.rs || {
  echo "the qualifier scan changed shape; this needs rewriting" >&2
  exit 1
}
sed -i '/^        for part in name.split(|c: char| {$/,/^        }) {$/c\
        for part in [name] {' src/lib/imports.rs
grep -q '^        for part in \[name\] {$' src/lib/imports.rs
