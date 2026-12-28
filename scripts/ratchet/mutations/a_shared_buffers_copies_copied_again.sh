#!/bin/sh
# Two maps can share one buffer. A stage that has repaired one of them leaves
# its own copies in the slots the other reads. This copies those once more.
set -e
line='            && (size_t)((char*)p - cp->buf->data) < cp->buf->used) return v;'
[ "$(grep -cxF "$line" src/runtime/evacuate.c)" -eq 1 ] || {
  echo "the line this breaks has moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            && (size_t)((char\*)p - cp->buf->data) < cp->buf->used) return v;$/            \&\& 0) return v;/' src/runtime/evacuate.c
if grep -qxF "$line" src/runtime/evacuate.c; then exit 1; fi
