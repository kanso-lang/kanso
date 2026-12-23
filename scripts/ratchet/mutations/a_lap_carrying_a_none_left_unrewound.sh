#!/bin/sh
# Leave the rewind out of a lap that carries a none. The mem fixture
# a_loop_carrying_a_none_gives_its_garbage_back then holds everything its laps
# built, 33,554,432 bytes where it holds 1,048,576.
set -e
old='    KCarry* c = &k_carries[k_beat_depth - 1];'
at=$(grep -n '^__attribute__((noinline)) void k_beat_iter_carry(void) {$' src/runtime/regions.c | cut -d: -f1)
[ "$(sed -n "$((at + 4))p" src/runtime/regions.c)" = "$old" ]
sed -i.bak "$((at + 4))s|\$| for (long long i = 0; i < k_carry_n; i++) if (k_carry_slots[i].tag == K_NONE) return;|" src/runtime/regions.c
rm -f src/runtime/regions.c.bak
[ "$(grep -c 'if (k_carry_slots\[i\].tag == K_NONE) return;$' src/runtime/regions.c)" -eq 1 ]
