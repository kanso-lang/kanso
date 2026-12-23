#!/bin/sh
# The shape this vein exists to see, and the one no other gate can: work the
# front end does that costs instructions and nothing else. Point the maps back
# at std's hasher and the compiler retires millions more instructions per
# check, while compile_allocs, the fixpoint rounds and the expression visits
# stay where they were. The alias is the place to do it: a map inference
# builds is handed to other files under the alias's type, so changing one
# file's import alone does not build.
set -e
sed -i.bak 's|^pub type Map<K, V> = .*$|pub type Map<K, V> = std::collections::HashMap<K, V>;|' src/hash.rs
rm -f src/hash.rs.bak
grep -q '^pub type Map<K, V> = std::collections::HashMap<K, V>;' src/hash.rs
