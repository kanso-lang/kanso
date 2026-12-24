#!/bin/sh
# The tab's memcmp is one function its callers call. This mutation leaves the
# link free to copy it into them. Same answers, a larger module, and the
# browser compile row reads heavier.
set -e
kept() { grep -A1 '^#\[no_mangle\]$' src/main.rs | grep -cxF '#[inline(never)]'; }
grep -qF 'extern "C" fn memcmp(' src/main.rs && [ "$(kept)" -eq 1 ] || {
  echo "the tab's memcmp is kept whole another way; rewrite this mutation" >&2
  exit 1
}
sed -i '/^#\[no_mangle\]$/{n;/^#\[inline(never)\]$/d;}' src/main.rs
[ "$(kept || true)" -eq 0 ]
