#!/bin/sh
# A callback stored in a record field is checked at every direct field call
# (`a.eat 42`). This mutation skips calling the tracked callees on direct field
# calls, letting wrong argument types slip past compile time.
set -e
line='                    return call_callees(ctx, &callees, has_unknown, field, field_span, arg_sets);'
[ "$(grep -cxF "$line" src/infer.rs)" -eq 1 ] || {
  echo "the field-callback call site moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                    return call_callees(ctx, &callees, has_unknown, field, field_span, arg_sets);$/                    let _ = (callees, has_unknown, field, field_span);/' src/infer.rs
if grep -qxF "$line" src/infer.rs; then exit 1; fi
