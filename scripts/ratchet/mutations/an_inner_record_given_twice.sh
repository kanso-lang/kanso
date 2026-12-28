#!/bin/sh
# A string in an inner record is alone when the inner record is. This mutation
# asks only about the string, so a loop started from a record that is read
# again afterwards writes into that record's string.
set -e
line='            self.unique_in(v, ctx, None) && rest.is_none_or(|r| self.holds_field_alone(v, r, ctx))'
[ "$(grep -cxF "$line" src/linear/fields.rs)" -eq 1 ] || {
  echo "an inner record is asked about elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            self\.unique_in(v, ctx, None) && rest\.is_none_or(/            (rest.is_some() || self.unique_in(v, ctx, None)) \&\& rest.is_none_or(/' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
