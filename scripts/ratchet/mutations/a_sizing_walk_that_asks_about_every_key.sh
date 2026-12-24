#!/bin/sh
# A cohort's answer is sized before it is copied out, and the keys and short
# words of a decoded document lie in the token store, where there is nothing
# to size. This mutation sends the walk into each of them again. The verdict
# and the bytes out are the same, and past eight arena blocks every ask is one
# more on `chain_finds`: the mem fixture reads 42,692 where it reads 6,576.
set -e
n=$(grep -cF 'if (v.tag == K_STR) return !k_token_holds(' src/runtime/evacuate.c)
[ "$n" -eq 1 ] || { echo "k_worth_sizing changed shape ($n); rewrite this" >&2; exit 1; }
sed -i.bak '/^    if (v\.tag == K_STR) return !k_token_holds(/d' src/runtime/evacuate.c
rm -f src/runtime/evacuate.c.bak
! grep -qF 'if (v.tag == K_STR) return !k_token_holds(' src/runtime/evacuate.c
