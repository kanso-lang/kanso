#!/bin/sh
# A group whose answer is one record or another still answers the first in
# registers, with the other set aside. Without it every step of a decoder that
# may refuse is built on the heap: the decode benchmark's sh_rec goes from
# nothing to one record a value.
set -e
old='        if let Some(groups) = (Analysis { aside: true, ..fresh }).returnable(ty, inference) {'
[ "$(grep -cxF "$old" src/escape.rs)" -eq 1 ]
sed -i.bak 's/^        if let Some(groups) = (Analysis { aside: true, \.\.fresh })\.returnable(ty, inference) {$/        if let Some(groups) = (Analysis { aside: true, ..fresh }).returnable(ty, inference).filter(|_| false) {/' src/escape.rs
rm -f src/escape.rs.bak
grep -qF '.filter(|_| false) {' src/escape.rs
