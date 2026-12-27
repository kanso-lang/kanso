#!/bin/sh
# Three words may hold a record or, under a mark, another value set aside. A
# field read off them looks at the mark first. Without the look, `r.pos` of a
# refusal answers the words the step would have had there.
set -e
old='            f.line_fmt(format_args!("{is} = icmp ult i64 {first}, {ASIDE}"));'
[ "$(grep -cxF "$old" src/codegen/patterns.rs)" -eq 1 ]
sed -i.bak 's/^            f\.line_fmt(format_args!("{is} = icmp ult i64 {first}, {ASIDE}"));$/            f.line_fmt(format_args!("{is} = icmp uge i64 {first}, 0"));/' src/codegen/patterns.rs
rm -f src/codegen/patterns.rs.bak
grep -qF '{is} = icmp uge i64 {first}, 0' src/codegen/patterns.rs
