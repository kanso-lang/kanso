#!/bin/sh
# Bytes copied into the carry buffer solely to settle a repaired list leave the
# carry pair right after the rewind, so they are excluded from last_copy
# (#2702). Counting them makes the bind-chain wait back off exponentially.
set -e
line='    c->last_copy = c->to.used > k_repair_copied ? c->to.used - k_repair_copied : 0;'
[ "$(grep -cxF "$line" src/runtime/regions.c)" -eq 1 ] || {
  echo "last_copy repair exclusion moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    c->last_copy = c->to\.used > k_repair_copied ? c->to\.used - k_repair_copied : 0;$/    c->last_copy = c->to.used;/' src/runtime/regions.c
[ "$(grep -cxF "$line" src/runtime/regions.c)" -eq 0 ]
