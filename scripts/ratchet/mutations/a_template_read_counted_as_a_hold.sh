#!/bin/sh
# An arm that only reads a parameter into templates leaves nothing holding it,
# so the parameter can still be an accumulator. This mutation counts those
# reads as holds again, so a loop whose last arm prints its list twice no
# longer pushes in place. The output is the same; the mem vein's
# `a_list_printed_twice_at_the_end_is_pushed_in_place` counts the headers.
set -e
line='                    if effective_uses(own, &decl.body) > 1 && !only_rendered(own, &decl.body) {'
grep -qxF "$line" src/linear.rs || {
  echo "the template-read exemption moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                    if effective_uses(own, \&decl.body) > 1 \&\& !only_rendered(own, \&decl.body) {$/                    if effective_uses(own, \&decl.body) > 1 \&\& (true || !only_rendered(own, \&decl.body)) {/' src/linear.rs
if grep -qxF "$line" src/linear.rs; then exit 1; fi
