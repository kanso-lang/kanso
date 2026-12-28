# A printing loop that starts over (#2698)

This branch is unfinished work, and this note says where it stands. Delete the
note in the pull request that ships it; the log carries the history.

## What it does

A loop that waits or prints on every step runs as a bind chain. When a step's
value is large, the chain leaves everything where it is and takes its next mark
above it, so a list the loop has dropped stays in memory until the loop ends. A
server never ends. Here such a chain runs inside a beat of its own, and when
that beat holds a good deal more than it last found live, it starts over: what
the chain carries is copied out, and the rest is freed.

- `src/runtime/evacuate.c`: `KLoop`, `k_loop_start_over`, `k_loop_bytes`, and
  the `given` list, which names the older containers a loop wrote into so that
  starting over finds the pointers they hold.
- `src/runtime/effects.c`: `k_chain_floor`, `k_chain_pop`, `k_chain_end`, and
  `k_chain_in_a_new_block`.
- `src/runtime/core.c`: `K_CHAIN_WAIT`; `KBlock` records what was left unused
  when a newer block was opened. Keep that struct on one line, because
  `src/main/clang.rs` copies it out by line.
- `src/runtime/regions.c`: `k_beat_iter_carry` starts a loop over, and
  `k_drift_since` counts only bytes that were written.

## What was measured, on this container

A loop that gathers eight-number rows and starts a new batch when one is full.
Instructions, and peak memory:

| rows a batch | steps | main | this branch |
|---|---|---|---|
| 2,000 | 32,000 | 72.8 M, 6.4 MB | 35.6 M, 4.1 MB |
| 4,000 | 32,000 | 19,247 M, 8.5 MB | 75.9 M, 7.5 MB |

A loop that gathers whole numbers, 100,000 to a batch, peaks at 40.2 MB after
1,200,000 steps and after 4,800,000. With #2701 alone it goes from 22.7 MB to
81.3 MB. That reading was taken before the last change to `K_CHAIN_WAIT`.

Against #2701, the run program executes 0.22% more instructions and its peak
resident memory falls from 12.5 MB to 11.1 MB. `scanbench` rises 1.3%,
`indexbench` 0.13%, and the other benchmarks 0.03% or less, or fall.

The loop in #2702 takes 1,010 M instructions at 100,000 strings where main takes
5,515 M. It still grows faster than the list does, so #2702 stays open.

1,214 generated loop programs and 1,500 generated map programs agree with the
interpreter and are clean under AddressSanitizer. The generators are on the
branch `claude/handoff-tools`.

`cargo test --lib` passes, and so do ten of the eleven tests in
`cargo test --release --test golden`. The eleventh,
`mem_corpus_pins_native_allocator_counters`, stops at the first file whose
counters moved, `a_carried_value_written_into_an_older_node`. The counters have
not been regenerated or read one by one. Clippy, the formatter, the sanitizer
sweep and CI have not been run on this branch.

## What is left

1. Merge main once #2701 has landed. This branch is cut from #2701's.
2. Add the benchmark first, under the corpus-first rule in CLAUDE.md: a phase in
   `bench/runbench` that gathers rows into a batch, measured without the fix,
   with the `run_instructions` and `run_peak_bytes` baselines re-based to hold
   the score. The program is `refilled.kso` on `claude/handoff-tools`. Follow
   #1836.
3. Land the fix: a mem golden seen red first, a mutation for each part in
   `scripts/ratchet`, `scripts/asan/sweep.sh`, CI's rows, a `--set`, the log and
   the page.
4. `K_LOOP_MIN` is 1 MB. At 8 MB the same loops cost about the same and held
   more.
