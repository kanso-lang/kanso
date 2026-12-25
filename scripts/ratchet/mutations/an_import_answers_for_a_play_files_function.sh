#!/bin/sh
# The interpreter reads a name the program declares as its own before a type
# with no fields that an import brings (#2635). This mutation asks the type
# first, so a play file's function is read as the import's value.
set -e
line='        if let Some(decl) = self.type_decl(name).filter(|_| !own) {'
[ "$(grep -cxF "$line" src/eval.rs)" -eq 1 ] || {
  echo "where a bare type is read moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        if let Some(decl) = self.type_decl(name).filter(|_| !own) {$/        if let Some(decl) = self.type_decl(name) {/' src/eval.rs
if grep -qxF "$line" src/eval.rs; then exit 1; fi
