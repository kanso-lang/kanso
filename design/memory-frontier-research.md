# The memory-model frontier — is beats as far as we go?

A research memo (2026-07-18) from a 27-agent adversarial workflow: survey the
literature → dream grounded-but-wild ideas → refute each with a skeptic →
synthesize. 16 ideas generated; 0 survived unqualified, 9 partial, 7 refuted.
Every claim is falsifiable against the tree or a named paper.

## Where the open ideas stand

Sixteen ideas came out of the memo and four more were added since. This
table holds the ones still open, and the prose below is the analysis behind
them. The rest have homes of their own:

- **Shipped**, and in the log: wiring `linear.rs` into codegen (3.1), TRMC
  (3.6) and the cohort-counting soundness test (3.7).
- **Declined**, each on the compiler page's ledger with its measurement and
  what would reopen it: free-the-top mini-rewind (3.2), the three-way escape
  split (3.4), auto-SoA by field touch (4.3) and e-graph fusion over pure IR
  (4.5). The `--explain-copies` diagnostic (3.5) was declined unbuilt by the
  gavel of 2026-08-29 ("yagni violation"), which is in the log with what
  would reopen it: someone reaching for it. Its other half, the footprint
  ratchet, shipped as the counter stack.
- **Gone with `build`**, which retired on 2026-10-10 (kanso#1837): static
  reuse inside the build-block (4.1) and build-blocks hosting in-place graph
  algorithms (4.4).

| # | idea | state |
|---|---|---|
| 3.3 | generalize the non-heap-scalar rewind | **not landed**, rechecked 2026-08-24 — the runtime rule is still `k_beat_pop` alone (`src/runtime/evacuate.c`, the comment above `k_memo_outlives`: "a non-heap result rewinds as always"), firing only when a beat closes. `SCALAR` in `beat.rs` is used for slot and threading decisions, never to rewind at a call boundary. The open idea is intact and so is its warning: a callee that returns a scalar may still have written heap into something the caller holds, and rewinding there frees it |
| 4.2 | tag-hoist under monomorphism speculation | **half harvested**, corrected 2026-09-02 — harvested for a value's tag in a numeric loop, and NOT for a callable's tag at a dispatch, which was worth 1.096% of oneshot and shipped in #1210 |
| 5.1 | copy-or-pin for survivors | **its premise is gone** (rechecked 2026-08-24) — #868 deleted the one-shot copy-out this was going to delete (`bench/cost_golden_oneshot.txt`). Reposed below against where evacuation lives now |
| 5.2 | per-beat policy selection by survivor ratio | **new 2026-08-07**, not among the original sixteen |
| 5.3 | the reuse delta — does dynamic reuse beat static? | **the well-posed form of "Perceus vs beats"** |
| 5.4 | make the survivorship decision cheaper, not the copy | **new 2026-09-01, and it reframes 5.1 and 5.2** — measured below |

## 5.4 — the deciding, not the copying (2026-09-01)

Every 5.x idea in this memo is aimed at the same thing: evacuation COPIES too
much, so pin what you can, or choose a policy by survivor ratio. On the one
workload built to stress a streaming carry, the copies were never the cost.

An 8,192-byte sha256 digest with the carry tier admitted:

| what | count |
|---|---:|
| calls to the survivorship walk | 33,024 |
| slots examined per call | 8,256 |
| slot examinations, total | 272,646,144 |
| heap slots found in any of them | 0 |
| allocations that actually evacuated | 33,827 |

The evacuation's copying was linear in the message throughout. What was
quadratic was `k_slots_survive` asking, once per element, whether a list that
grows with the message holds anything the rewind could take — and answering no
every time, by walking the whole thing.

So the family splits in two. 5.1 and 5.2 are about what to copy, and on this
shape they would have saved nothing, because almost nothing was being copied.
5.4 is about what it costs to decide, and it is where the time was.

Two memos were built against it. `k_isv_list` caches whether a list deep-
survives the OUTERMOST mark and is invalidated when that mark moves; it misses
entirely on the streaming shape, because a list built inside the outer beat can
never be below its mark. `k_isv_flat`, since gone from the runtime, cached the
mark-INDEPENDENT half — this
items array holds no heap slot and no thunk, so no rewind can take anything out
from under it — keyed on the items pointer, with an epoch that moves on a push
and a pop and not on a rewind. That is what made the carry tier buildable at
all.

It was still declined, and not for this: with the deciding memoized, the carry
tier costs 5.4x the digest's retired instructions because the evacuation
discards exactly the lazy memos the at-risk state was built to keep, and
recomputing them is the bill. Welfare reads 74.31 against 73.75. The
2026-09-01 log entries carry the sweep.

**What this changes for the memo.** A survivorship check is O(arity) at every
node it visits, and nothing in the tree bounds how often it is asked. The
counters that would show it — `evac_allocs` and `evac_bytes` — count the
copying, so a workload whose cost is entirely in the deciding reads as free in
every vein. That is the gap this row names, and it is unmeasured outside the
digest.

## What the evacuation counter changed (2026-08-07)

`evac_allocs` and `evac_bytes` count at `k_copy_alloc`, the one point every
evacuated byte passes through, and every cost golden and `.mem` fixture
carries them. The current numbers are in those files, and the log from
2026-08-07 to 2026-08-31 carries how they were found and what moved them.
This section keeps only the conclusions that still bear on the open rows.

- **One-shot no longer evacuates much.** #868 took its copy-out from tens of
  thousands of allocations to a handful (`bench/cost_golden_oneshot.txt`), so
  5.1 lost the target it was ranked on.
- **Wide's evacuation is one loop-invariant capture.** All of it comes from
  `k_beat_iter_carry`, and nearly all of it is the 16,000-element list the
  streaming loop's continuation captures and copies forward on every rewind.
  The tenure change of 2026-08-31 halved it by recognising storage already
  tenured; `bench/cost_golden_wide.txt` has what is left.
- **The bind-chain driver already guards the carry.** `k_exec` leaves a staged
  continuation under 4 KB, floors the region over 256 KB, and stages and copies
  between. widebench sits just under the upper line on purpose, so lowering the
  line would hide the cost the shelf exists to show. Whether the 4 KB–256 KB
  band is right for real programs is still open, and a change to it has to move
  widebench's size in the same pull request.
- **The postcard pair is in `tests/golden/mem`**:
  `a_loop_invariant_capture_is_copied_every_rewind` and
  `the_same_capture_built_below_the_mark_is_shared`. When the pair was written
  the capture copied far more than the shared form; later changes have
  reversed the order, so read the two `.mem` files before using the pair to
  argue anything. The question it was built to ask, whether the beat's mark
  could be hoisted past loop-invariant prologue work in `beat.rs`, was never
  answered.

**5.1 Copy-or-pin.** Instead of copying a survivor out before the rewind, pin
its page and rewind around it, importing no refcount operation. It was ranked
first against one-shot's copy-out, which is gone. Where survivors are large and
page-sized, as wide's capture is, pinning retains almost no garbage; where they
are small and scattered through the garbage, pinning keeps the garbage with
them.

**5.2 Per-beat policy selection, survivor ratio as the decision variable.**
Beats and refcounting fail in complementary ways — beats lose when survivors
are large and frequent, refcounting loses on short-lived garbage — and those
are statically distinguishable by machinery already in the tree (`src/linear.rs`
plus whole-program inference). A beat with a provably small survivor set stays
an O(1) rewind; one with a large survivor set becomes a refcounted region. This
is absent from the original sixteen because the ratio it selects on could not be
measured until the counter existed.

**5.3 The reuse delta.** Perceus's real contribution over what kanso already
ships is *dynamic* reuse: catching last-reference cases static analysis cannot
prove. Kanso ships the static half (3.1) and declined the build-block extension on measurement (4.1). So the
well-posed experiment is not "Perceus vs beats" but: does dynamic reuse catch
enough that static misses to pay for a count on every object?

**The structural point to defend, and not to trade away.** Perceus requires a
count field on every heap object. Kanso has no per-object header at all —
`KHeader` does not exist. That is a representational advantage over Koka rather
than a tuning one, and any hybrid that reintroduces a count everywhere has
given it back.

## 0. Where the tree actually stands

Beat arenas plus rewind are the mechanism, and the reuse path is wired: the
linearity fixpoint in `src/linear.rs` is consumed by `beat.rs` through
`fold_spellings` and `in_place_pushes`, codegen selects `k_b_push_mut` at
proven sites, and the gauntlet counts the buffer reuses it makes. No
per-object header is allocated — `KHeader` does not exist. The only reference
count left is on `KThunk`, which is malloc-backed on purpose so a pending thunk
cannot pin a rewindable region.

So the baseline is **beats + static reuse**. Both sides of the ledger are
weighed now: `evac_allocs` and `evac_bytes` count what a value outliving its
beat costs to move. The shelves where it is large are wide, pending and the
consolidated run program, and the goldens hold the numbers. See "What the
evacuation counter changed" above.

## 1. Is beats the frontier?

**For what beats answers — "who frees this, and when" — yes, at or near optimal.
The remaining performance is not in the free schedule; it's in representation
and construction. Beats is not the bottleneck; the tag is.**

- Near-optimal: an O(1) pointer reset reclaims the whole dead set; vs
  generational GC's O(live-set) *trace* to discover survivors, beats pays O(1) +
  O(static-survivors), no trace, no write barrier (purity forbids the old→young
  edge). Sound because closed-world kills unknown-caller conservatism and
  no-aliasing kills control-flow-dependent survivor identity. Existence proof:
  MLKit (Hallenberg/Elsman/Tofte, PLDI'02) — "regions alone, without GC" is
  fastest where the discipline fits.
- Where it leaves performance on the table: (1) **representation** — the ~13%
  gap to serde is tagged values + per-call dispatch, not allocation traffic; no
  memory technique touches it; (2) peak sum-allocated vs max-live — real in
  theory, near-zero on our workloads (borrow-input + fixnum + deforestation +
  per-iter rewind already collapse it); (3) the unbuilt survivor double-write.

## 2. Perceus-on-beats?

**The runtime count: never.** A count per object is store traffic paid to
reclaim into an allocator that reclaims in bulk for free, and the header it
would live in no longer exists.

Static reuse in place is the part that was worth having, and it shipped as
row 3.1: the linearity fixpoint proves a write may go in place, and a missed
proof is a slower line and never a miscompile. What it leaves open is row
5.3, whether a dynamic check would find reuses the static proof misses.

## 3. Making beats more optimal — the survivor still open

3. **Generalize the non-heap-scalar rewind rule** (`k_memo_outlives` in
   `src/runtime/evacuate.c`) to every
   scalar-returning call site / arm — the one legitimate sub-beat case, using
   the SCALAR set `beat.rs` already computes. Abandon any placement that rewinds
   a frame producing surviving heap (use-after-free).

## 5. The theoretical ceiling

"Zero runtime MM, statically-computed optimal schedule" is a **theorem only for
the constant-footprint fragment — where beats already wins more cheaply.** For
the ergonomic fragment (parsers, folds, control loops) the reachable ceiling
**is the four-construct model**: O(1) bulk rewind + a bounded static copy or one
cohort refcount per escape.

Undecidability does NOT bite on uniqueness (Rice is about Turing-expressible
semantic properties; a language that can't express aliasing reads uniqueness off
the grammar, like totality in Agda). It bites in exactly three named places:
1. **value-determined sizes** (AST, runtime arrays) → schedule parameterized by
   runtime data, not a static instruction sequence;
2. **the lazy `if`** → the one data-dependent last-use (`beat.rs` special-cases
   it; honest fallback is a conservative copy);
3. **the unbounded fold-state fixpoint** → AARA ⊤.

Three ceiling attempts, all refuted as *performance* wins, each with a salvage:
interval-graph optimal coloring (→ codegen peephole for disjoint-lifetime
fixed-size arm temporaries); totality-exactness certificate (false: termination
≠ bounded peak liveness; → a per-function footprint-class diagnostic); AARA
symbolic bound (→ the CI ratchet).

## 6. Refuted — dead, do not resurrect without new evidence

Runtime RC on the arena; sub-beat mini-rewinds keyed to arm last-use (can't fire
on recursive descent); heap register-allocation as a memory model (empty domain);
deep per-frame nested regions (fragments); one-e-graph co-scheduling of
layout+lifetime+reuse; cohort-freeze interaction net; beat-offset TRMC as a
memory win; optimal beat-boundary min-cost-cut with survivors (the survivor term
IS a copying-GC minor collection — regresses the defining property).
