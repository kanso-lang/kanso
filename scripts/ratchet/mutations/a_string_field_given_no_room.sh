#!/bin/sh
# A loop that joins onto a string in its record's field gets that string into
# storage with room before its first lap. This mutation enters the loop with
# the string as it stands, so the end of every lap copies it. The output is
# the same; the mem vein's `a_string_grown_in_a_records_field` allocates a
# copy a lap.
set -e
line='            self.room_in_fields(f, name, emitted, &mut args_ir);'
grep -qxF "$line" src/codegen/calls.rs || {
  echo "the field's room moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            self.room_in_fields(f, name, emitted, .*$/            let _ = Self::room_in_fields;/' src/codegen/calls.rs
if grep -qxF "$line" src/codegen/calls.rs; then exit 1; fi
