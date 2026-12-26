#!/bin/sh
# The pop stops at a node made since the last stage whose own slots survive,
# and a carried value two lists down stays in storage the next loop writes over.
set -e
line='            KMark* fresh = k_arena == m->ptr && k_blocks == m->block ? NULL : m;'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the pop's fresh mark moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            KMark\* fresh = .*$/            (void)m; KMark* fresh = NULL;/' src/runtime/evacuate.c
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 0 ]
