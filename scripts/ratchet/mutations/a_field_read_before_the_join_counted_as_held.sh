#!/bin/sh
# A read of a record's field that is over before the join onto that field runs
# holds nothing. This mutation asks for the field to be read once, so choosing
# a separator by reading it makes the join copy. The output is the same; the
# mem vein's `a_separator_chosen_by_reading_a_records_field` allocates a copy
# a lap.
set -e
line='    tally.reads_of_f == 1 || (tally.reads_above == 0 && effective_uses_of_field(p, f, body) == 1)'
grep -qxF "$line" src/linear/fields.rs || {
  echo "the field's uses are counted elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    tally.reads_of_f == 1 || (tally.reads_above == 0 && effective_uses_of_field/    tally.reads_of_f == 1 || (false \&\& tally.reads_above == 0 \&\& effective_uses_of_field/' src/linear/fields.rs
if grep -qxF "$line" src/linear/fields.rs; then exit 1; fi
