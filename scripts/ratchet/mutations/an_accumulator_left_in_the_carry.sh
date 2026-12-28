#!/bin/sh
# A loop that grows a list in place takes it with its header still in the carry
# pair an outer loop moved it to, so the list grows into the lap the loop gives
# back at its next step. Two things prevent that, and either is enough: a
# header in an outer loop's pair is given its buffer outside the lap, and a
# buffer cut from the lap for an older list is written down for the rewind to
# find. This takes both.
set -e
outside='    return (home >= 0 && (home < k_beat_depth - 1 || k_ten_at_holds(home, p)))'
buffer='        else k_wrote_buf(lv, items);'
[ "$(grep -cxF "$outside" src/runtime/collections.c)" -eq 1 ] \
  && [ "$(grep -cxF "$buffer" src/runtime/text.c)" -eq 1 ] || {
  echo "what keeps a moved list's buffer moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    return (home >= 0 && (home < k_beat_depth - 1 || k_ten_at_holds(home, p)))$/    return (home >= 0 \&\& 0)/' src/runtime/collections.c
sed -i '/^        else k_wrote_buf(lv, items);$/d' src/runtime/text.c
[ "$(grep -cxF "$outside" src/runtime/collections.c)" -eq 0 ]
[ "$(grep -cxF "$buffer" src/runtime/text.c)" -eq 0 ]
