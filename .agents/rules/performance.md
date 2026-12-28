---
trigger: always_on
---

# Performance rules

These do not relax.

## The welfare number only goes up

- **Three sides and a meta.** `scripts/welfare/welfare.kso` scores a
  production side (the native run and release-tier codegen), a development
  side (the front end, dev-tier codegen and the binary it makes, the emitter,
  start-up, and the interpreter's speed and memory) and a browser side
  (compiling and running in the tab), and a meta over them. The meta is what CI gates on and the only
  number with a floor. A weight is a share of its own side, each side sums to
  one, and `balanced?` refuses to score when one does not.
- **Read the terms and the score from the tree.** `kanso run scripts/welfare`
  prints the meta and its sides, `-- --counters` prints the terms,
  `bench/objective_sources.txt` pairs each term with its gate key, and
  `tests/the_objective_reads_what_the_gate_watches.rs` replays that file.
  `bench/welfare_floor.json` holds the floor and the reason for every move.
  `emit_instructions` is the term most easily forgotten: it carries the
  compiler's own half of a build, which `codegen_instructions_*` excludes.
- **It is an index.** The ceiling is a hundred, where every term costs
  nothing; the origin is arbitrary. Only direction and the size of moves mean
  anything. Every term is deterministic, so it moves only when the compiler
  changes, and CI fails when it drops.
- **The sum is the objective; the terms are diagnostics.** A term getting worse
  is not a problem if the sum rose, which is the trade the weights exist for.
- **A fall means the change is worse by the project's own preferences.** Either
  the change goes, or the claim is that the weights are wrong, argued and
  settled as a weight change before the floor moves.
- **The exception is the language itself.** Clay: "you don't need to ask my
  permission to lower the welfare floor if it is in service of making the
  language actually work for the specification. this is an ironclad rule." A
  change that builds a ruled part of the language lowers the floor by exactly
  what it costs, records why in the floor's history, and carries on. That holds
  when the measured cost exceeds the estimate the ruling was given: the cost of
  a required feature is never a question for Clay. A choice about the
  language, such as narrowing what the ruling asked for, goes to the committee,
  and only when the full build is impossible or contradicts another ruling. Clay: "it
  should never need to ask to lower the welfare for a feature implementation
  that's required."
- **So is a measurement that stops reading outside state.** A change that only
  normalizes what a row reads (an order, a cache, a layout the code under test
  did not produce) re-bases the floor by exactly what CI measures after it,
  records why, and carries on. The old reading was a draw, and choosing among
  fixed states by which reads lowest is choosing the measurement by its result.
  Ruled on #2017. A floor drop bought by anything else needs Clay.
- **Under the 2026-09-05 corpus-first gavel, a blind corpus is repaired
  first**: add the benchmark, baseline it before the fix, and the fix scores as
  a rise.
- **A rise is banked in the same pull request with `--set`**, and raising the
  floor never waits on Clay. Clay: "raising the floor is always a good thing if
  you can do it and you should never have to ask my permission." The sentinel
  fails a rise nobody banks.
- **Bank after the goldens carry CI's rows.** `--set` records whatever the
  committed goldens score, so the order is CI's rows, then `--set`, then the
  page spans.
- **Improvement saturates.** A term contributes `r / (r + satiation)`, where
  `r` is baseline over current, so each doubling pays less than the one before.
  Satiation is set per term in welfare.kso: low where a dimension stops
  mattering early (compile cost), high where it keeps mattering (runtime).
  Weight says how much a dimension matters; satiation says for how long. The
  curve is asymmetric, so halving a term costs more than doubling it gains,
  most of all where satiation is low.
- **Every environment kanso runs in has terms, and none sits at zero.** Each
  gets a CPU term and a memory term at a weight chosen for how much it matters
  next to production. Clay: "you can choose a pragmatic weight to apply to that
  versus actual production run time and stuff but it doesn't have zero
  weight." An engine or tier joins the objective in the pull request that adds
  it, with a golden, a gate and a re-banked floor. The browser side counts
  `bench/interp_corpus` compiled and run in the tab, in wasm instructions
  executed under wasmi (`tests/browser_cost.rs`, `scripts/gates/browser_cost.sh`); its rows belong to
  the rustc that built `docs/kanso.wasm`, so take them from CI.
- **The function is provisional.** Wall time is absent because it cannot be
  made deterministic, and anything the model leaves out it weights at zero.
  Arguing the model is how it changes, and every `--set` records why.
- **It does not replace the per-counter goldens.** They catch a deletion;
  welfare catches a trade.

## Performance goldens are watched, not frozen

- Three families: **runtime** (`bench/cost_golden*.txt`,
  `tests/golden/mem/*.mem`), **compilation** (the compile gates above) and
  **browser** (`bench/browser_golden.txt`, `scripts/gates/browser_cost.sh`).
- **The goal is improvement over time.** A feature may cost compile work to buy
  runtime work, or the reverse; one metric worsening while another improves is
  a trade to state.
- **Movement is fine; silence is not.** Regenerate deliberately and say in the
  log which way each number went and why.

## At release: re-sit the published timings

The decode board and kq's wall-clock rows are a dated sitting on a quiet box,
re-sat at each release and only then. Spread within one tree under randomised
layout is 3 to 4%, larger than most per-change effects, so a sitting on a busy
machine publishes the linker's luck.

## Performance-PR definition of done

1. **Benchmarks re-run, and same-sitting interleaved numbers published**, dated
   with conditions named, in the site docs and every dependent repo (kq,
   kanso-json, vse). Walk every number-bearing surface from the list, not from
   memory: compiler.html's decode board, lazy scoreboard (§07), recipe block
   (§08) and compile-speed note (§08); index.html's landing panel; about.html's
   prose numbers; kq's README table and TRY.md timings; kanso-json's README if
   it grows numbers.
2. **A page edit ends with `sh scripts/gates/all_pages.sh`**, which runs
   `golden_prose`, `page_drift` and `prose_check` together. Only `golden_prose`
   sees a drifted span, and welfare runs it last, so skipping it costs welfare
   too.
3. Profile evidence in the pull request: which line died, where the floor is
   now.
4. **Every change carries a perf check**: re-run the decode floor and the
   compile timings, and move the published numbers when either shifts
   substantially.
5. A log entry with the decisions, measurements and open threads. Negative
   results go on the compiler page so ideas stay declined. The entry names
   every row that worsened, with the value it landed on: the trend gate
   refuses a row the entry leaves out, so run
   `kanso run scripts/trend_gate -- origin/main` before the push.
6. Technique-ledger and mined-queue statuses move in the same pull request.
