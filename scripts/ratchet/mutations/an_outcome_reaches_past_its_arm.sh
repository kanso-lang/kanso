#!/bin/sh
# An arm that names an outcome takes it from the arms below. This forgets what
# the arm took, so the arm under it is asked about an outcome it can never be
# handed, and the micro corpus is refused where it has always run.
set -e
old='                taken[only] |= outcomes.caught(&params[only], &type_names);'
[ "$(grep -cxF "$old" src/infer.rs)" -eq 1 ]
sed -i.bak '/^                taken\[only\] |= outcomes.caught(&params\[only\], &type_names);$/d' src/infer.rs
rm -f src/infer.rs.bak
! grep -qxF "$old" src/infer.rs
