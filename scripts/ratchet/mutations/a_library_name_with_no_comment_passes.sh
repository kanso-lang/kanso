#!/bin/sh
# A public name in lib/ with no comment is one the reference page cannot
# explain, and scripts/library_page refuses it. This mutation counts none.
set -e
old='  bare = list/select m.names (e -> length e.comment == 0)'
[ "$(grep -cxF "$old" scripts/library_page/library_page.kso)" -eq 1 ] || {
  echo "library_page's count moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^  bare = list\/select m\.names (e -> length e\.comment == 0)$/  bare = list\/select m.names (e -> length e.comment < 0)/' scripts/library_page/library_page.kso
if grep -qxF "$old" scripts/library_page/library_page.kso; then exit 1; fi
