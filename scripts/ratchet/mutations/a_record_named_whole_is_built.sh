#!/bin/sh
# An arm that takes `t:token` and only reads its fields is no longer read as
# `(token value pos)` (#2576), so a scanner whose caller names the token puts
# every one of them on the heap.
set -e
A='    take_records_apart(&mut program);'
grep -qF "$A" src/lib.rs || {
  echo "the call that takes records apart moved; this mutation needs rewriting" >&2
  exit 1
}
grep -v 'take_records_apart(&mut ' src/lib.rs > src/lib.rs.mut
mv src/lib.rs.mut src/lib.rs
! grep -qF 'take_records_apart(&mut ' src/lib.rs
