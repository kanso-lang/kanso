#!/bin/sh
# A page gains a badge that dates a removal.
#
# The compiler page carried twenty-five of them, each above a section that
# still described the removed part as if it were there. A page says how the
# language works now, and git holds the rest. The mutation puts one badge back
# above the modules chapter's first paragraph.
set -e
page=docs/book/modules.html
grep -q '^<p>' "$page" || {
  echo "no paragraph opens a line in $page; this mutation needs rewriting" >&2
  exit 1
}
badge='<p><strong>the box <span class="status status-declined">retired 2026-12-25</span></strong></p>'
sed -i "0,/^<p>/s|^<p>|$badge\n<p>|" "$page"
grep -qF 'status-declined">retired' "$page"
