#!/bin/sh
# The runtime remembers that a long list holds nothing a rewind reaches. A
# write into the list ends that, and this lets the old answer stand.
set -e
line='    if (holder.tag == K_LIST) k_isv_forget((const void*)(intptr_t)holder.payload);'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    if (holder\.tag == K_LIST) k_isv_forget((const void\*)(intptr_t)holder\.payload);$/    if (0) k_isv_forget((const void*)(intptr_t)holder.payload);/' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
