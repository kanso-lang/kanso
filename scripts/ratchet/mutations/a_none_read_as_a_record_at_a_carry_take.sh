#!/bin/sh
# A value that is not the record crosses the two-word convention in its own two
# words, marked aside, so the read that takes a built record's words off it has
# to ask first. This mutation takes the ask out, and the fields are read off
# whatever came: the mem fixture
# a_none_handed_back_by_a_boxed_group_stays_a_none stops on native, where the
# interpreter prints `stopped with 294 after 2`.
set -e
old='    return v.tag == K_REC && k_as_rec(v)->type_id == type_id;'
[ "$(grep -cxF "$old" src/runtime/values.c)" -eq 1 ]
sed -i.bak 's/^    return v.tag == K_REC && k_as_rec(v)->type_id == type_id;$/    (void)type_id; (void)v; return 1;/' src/runtime/values.c
rm -f src/runtime/values.c.bak
! grep -qxF "$old" src/runtime/values.c
