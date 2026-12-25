#!/bin/sh
# A file's names stop belonging to the module that imports it, so two folders
# with an index.html each hand the program one `index/text` (#2624).
set -e
f=src/lib.rs
grep -qF '    own_files_names(dep, qual, &mut owned);' src/lib.rs
sed -i 's/^    own_files_names(dep, qual, &mut owned);$/    let _ = own_files_names;/' "$f"
[ "$(grep -cF 'let _ = own_files_names;' "$f")" -eq 1 ]
