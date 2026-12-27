#!/bin/sh
# A step that answers a record it did not build hands the fold one somebody
# else holds. This mutation never asks what a step answers, so the next element
# is joined onto that record's own string. The micro golden
# `a_folds_record_somebody_holds_is_copied` prints it.
set -e
line='                Some(d) => answers(d),'
grep -qxF "$line" src/linear/fields.rs || {
  echo "the answers are asked about elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                Some(d) => answers(d),$/                Some(d) => answers(d) || true,/' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
