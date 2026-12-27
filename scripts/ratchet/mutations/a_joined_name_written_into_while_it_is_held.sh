#!/bin/sh
# A second join onto a name may write into its string only where nothing else
# can still read it. This mutation writes wherever the name holds a joined
# string, so a lambda, a list or a later read sees the second piece too. The
# micro golden `a_name_joined_onto_twice_is_copied_where_it_is_held` prints it.
set -e
line='            let alone = inside == everywhere && a.unique_in(onto, decl, None);'
grep -qxF "$line" src/linear/builders.rs || {
  echo "who else holds the name is asked elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            let alone = inside == everywhere \&\& a.unique_in(onto, decl, None);$/            let alone = inside <= everywhere;/' src/linear/builders.rs
if grep -qxF "$line" src/linear/builders.rs; then exit 1; fi
