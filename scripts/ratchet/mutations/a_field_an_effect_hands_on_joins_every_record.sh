#!/bin/sh
# What a function that does IO answers, when it ends in a field read, is every
# record's field of that name joined.
#
# `text_at n` answers `(at n).value`, a `taken`'s, and `missed` has a `value`
# too, which is always none. Joined, the reader the text is handed to is
# refused for having no arm for a none that never comes.
set -e
f=src/infer.rs
line='        out = read_off_one(out, every);'
[ "$(grep -cxF "$line" "$f")" -eq 1 ] || {
  echo "the yield of a field read moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^        out = read_off_one(out, every);$/        let _ = every;/' "$f"
grep -qxF '        let _ = every;' src/infer.rs
