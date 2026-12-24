#!/bin/sh
# No parameter is a unique source, so every write into an accumulator that a
# loop hands itself copies the accumulator instead of writing in place.
#
# The question has two proofs, `linear_params` and `records_handed`, and this
# refuses both. The second is filled in a program that writes through a
# record's field, and there it grants the decoder's accumulators by itself.
#
# Editing the golden's number instead would exercise the same diff and prove
# less. A counter wired to nothing — reading a constant, or a length that has
# no relation to the work — passes an edited golden and stays green under this.
set -e
[ "$(grep -c 'return self.linear_params.contains(&ctx.name, ctx.params.len(), idx)$' src/linear.rs)" -eq 1 ]
[ "$(grep -c '|| self.records_handed.contains(&(ctx.name.clone(), ctx.params.len(), idx));$' src/linear.rs)" -eq 1 ]
sed -i.bak \
  -e 's/return self.linear_params.contains(&ctx.name, ctx.params.len(), idx)$/return false/' \
  -e 's/|| self.records_handed.contains(&(ctx.name.clone(), ctx.params.len(), idx));$/;/' \
  src/linear.rs
rm -f src/linear.rs.bak
[ "$(grep -c 'records_handed.contains(&(ctx.name.clone(), ctx.params.len(), idx))' src/linear.rs)" -eq 0 ]
