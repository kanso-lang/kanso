#!/bin/sh
# A call through a value reaches its group by a wrapper, which forces what the
# arms look at. This mutation hands the cell on as it came, and the group picks
# its arm by the cell's own tag.
set -e
old='                    } else if cells && self.scrutinizes(name, arity, i) {'
[ "$(grep -cxF "$old" src/codegen.rs)" -eq 1 ] || {
  echo "the wrapper's forcing moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/} else if cells && self\.scrutinizes(name, arity, i) {/} else if false \&\& cells \&\& self.scrutinizes(name, arity, i) {/' src/codegen.rs
if grep -qxF "$old" src/codegen.rs; then exit 1; fi
