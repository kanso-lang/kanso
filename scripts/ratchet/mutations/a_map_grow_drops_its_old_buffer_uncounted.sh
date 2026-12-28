#!/bin/sh
# Growing or restarting a malloc-backed map buffer frees the old one through
# k_buf_release so k_perm_live stays accurate for k_loop_bytes (#2698). Calling
# bare free leaks the old buffer's byte count in k_perm_live forever.
set -e
line='            k_buf_release(k_buf_of(m->pairs));'
[ "$(grep -cxF "$line" src/runtime/collections.c)" -eq 2 ] || {
  echo "map k_buf_release sites moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            k_buf_release(k_buf_of(m->pairs));$/            free(k_buf_of(m->pairs));/' src/runtime/collections.c
[ "$(grep -cxF "$line" src/runtime/collections.c)" -eq 0 ]
