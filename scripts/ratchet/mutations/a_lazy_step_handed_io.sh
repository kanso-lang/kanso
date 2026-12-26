#!/bin/sh
# `list/map` runs its function when somebody reads an item. A function that does
# IO handed to it is refused, naming `list/each`, and this lets it through.
set -e
line='            if let Some(at) = handed.filter(|_| lazy(name.as_str()).is_some()) {'
[ "$(grep -cxF "$line" src/order.rs)" -eq 1 ] || {
  echo "the line this breaks moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's@^            if let Some(at) = handed\.filter(|_| lazy(name\.as_str())\.is_some()) {$@            if let Some(at) = handed.filter(|_| LAZY.is_empty()) {@' src/order.rs
if grep -qxF "$line" src/order.rs; then exit 1; fi
