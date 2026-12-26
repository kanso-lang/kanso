#!/bin/sh
# `_ = f n` in a function handed an `f` that does no i/o has nothing to run, and
# is given a name nobody asks for. This leaves the wildcard where it stood, and
# both engines refuse the program when it runs.
set -e
line='        w.name_unread(&mut program.fns[at].body);'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the line this breaks moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's@^        w\.name_unread(&mut program\.fns\[at\]\.body);$@        w.name_unread(\&mut Vec::new());@' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
