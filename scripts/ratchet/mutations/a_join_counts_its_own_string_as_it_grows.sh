#!/bin/sh
# A join that reads its own string again adds the count the string had before
# the join. This mutation writes the count as each part is added, so the second
# read counts the parts before it twice: the text is right and `length` is not.
set -e
line='        chars += k_str_chars(ps);'
[ "$(grep -cxF "$line" src/runtime/values.c)" -eq 1 ] || {
  echo "a join counts its parts elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        chars += k_str_chars(ps);$/        chars = (k_str_count(acc) += k_str_chars(ps));/' src/runtime/values.c
if grep -qxF "$line" src/runtime/values.c; then exit 1; fi
