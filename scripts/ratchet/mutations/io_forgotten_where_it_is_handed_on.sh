#!/bin/sh
# `list/fold xs 0 f` does IO when `f` does. The pass that puts lines in order
# learns that from what each call is handed. This forgets it, so what was handed
# over never runs.
set -e
line='            mask |= at_place(k, acts);'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the line this breaks moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's@^            mask |= at_place(k, acts);$@            mask |= at_place(k, acts) \& 0;@' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
