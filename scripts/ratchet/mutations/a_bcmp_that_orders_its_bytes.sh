#!/bin/sh
# The tab's bcmp answers equality alone, from a body of its own. While it had
# memcmp's body, the compiler kept one of the two and made the other a call to
# it, and every compare went through memcmp into bcmp. Which one is kept is
# the compiler's choice, and it now keeps memcmp's, so two equal bodies alone
# cost nothing. This mutation writes the call out: bcmp orders its bytes, and
# memcmp asks it. Same answers, and the browser compile row reads heavier.
set -e
t='    unsafe { kanso::compare::differ(a, b, n) }'
m='    unsafe { kanso::compare::bytes(a, b, n) }'
[ "$(grep -cxF "$t" src/main.rs)" -eq 1 ] && [ "$(grep -cxF "$m" src/main.rs)" -eq 1 ] || {
  echo "the tab's bcmp moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i -e 's/^    unsafe { kanso::compare::bytes(a, b, n) }$/    unsafe { bcmp(a, b, n) }/' \
  -e 's/^    unsafe { kanso::compare::differ(a, b, n) }$/    unsafe { kanso::compare::bytes(a, b, n) }/' \
  -e 's/^pub unsafe extern "C" fn bcmp(/#[inline(never)]\n&/' src/main.rs
grep -qxF '    unsafe { bcmp(a, b, n) }' src/main.rs
grep -qxF '#[inline(never)]' src/main.rs
