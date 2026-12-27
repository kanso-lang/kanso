#!/bin/sh
# A record built under a key may count what the map holds, after the write.
#
# `put m k (cell (put c.log i i) (length (cell_at m[0]).log))` reads the map again
# once `log` is written, and with `k` zero it counts the entry just added.
set -e
line='take.keeps_to_itself(new) && '
[ "$(grep -cF "$line" src/linear/elements.rs)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/take\.keeps_to_itself(new) && //' src/linear/elements.rs
if grep -qF "$line" src/linear/elements.rs; then exit 1; fi
