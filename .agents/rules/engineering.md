---
trigger: always_on
---

# Engineering rules

These do not relax.

## Goldens for everything

- **Every behavior ships with a golden.** A feature without a golden pinning
  its observable behavior does not merge. A diagnostic change regenerates its
  error-corpus goldens in the same pull request.
- **Every performance kernel ships with a presence counter** pinned in a
  CI-diffed cost golden. Counters are platform-invariant: they count
  algorithm-level events, never vector widths or platform paths. A merge that
  silently drops a kernel must turn CI red; one once deleted Eisel-Lemire from
  main and nothing noticed.
- **Counters changed means regenerate every vein in the same PR**: the .mem
  files, every cost golden, `bench/emitted_golden.txt`, the fast chapter's
  sample, the book panels, and the siblings' own veins.
  `sh scripts/gates/all_counters.sh --list` prints the cost goldens; the sweep
  without a flag reads every one and names each that moved, and `--write`
  regenerates them with headers intact.
- **The runtime sweep does not read the compile veins, and a library change
  moves them**, because `lib/` is `include_str!`'d into the compiler.
  `sh scripts/gates/all_compile.sh` runs the compile gates, and `--list` prints
  their names. Facts a reader needs about them:
  - `kanso check` routes by content: a directory is a module, a file with bare
    statements is an entry, a file of definitions alone is a library. The
    three routes are three compiles, with a row each.
  - `codegen_instructions` runs `kanso build`, so it is the only row that
    reaches codegen. It counts the child tree (clang, `clang -cc1`, ld) and
    excludes kanso's own process. Without an argument it runs both tiers,
    `-O0` and `-O3 -flto`. `emit_instructions` counts `codegen::emit_ir`, the
    compiler's own emitting.
  - `compile_libraries` lists the shared objects the compiler links;
    `library_instructions` counts instructions. The names are one letter apart
    and unrelated.
  - Which gates refuse to compare depends on the host, because each checks its
    golden's measured-on line. A refusal exits non-zero like a regression, so
    read the sweep's `not compared here` line rather than counting failures.
- **Two compile veins are read by a cargo test rather than a gate**:
  `bench/compile_golden.txt` and `bench/compile_golden_modules.txt`, read by
  `tests/compile_cost.rs`. `all_compile.sh` runs that test by name. Regenerate
  with `KANSO_REGEN_COMPILE_GOLDEN=1 cargo test --test compile_cost`.
- **The compile sweep builds its artifacts first** (`build_benchmarks.sh` is
  its first line, pinned by a spec), because its gates read `*.ll` files and
  binaries they do not produce, and stale artifacts read as movement or hide it.
- **`compile_instructions` usually moves on an edit to the compiler's Rust**,
  even one that cannot change a decision it counts, because the row moves with
  the binary's layout. A small enough edit leaves it alone. Take the number
  from CI: never write down that it cannot move, or that it did before CI says
  so.
- **A library edit needs `cargo build` before it takes effect.** A bare
  `kanso build` runs the old library; both sweeps build first.
- **kq keeps five veins** and the instructions vein is the one most changes
  reach: allocation counters in `bench/cost_golden.txt`,
  `bench/cost_golden_decode.txt` and `bench/cost_golden_escapes.txt`, retired
  instructions in `bench/instructions_golden.txt`, and
  `bench/numbers_stamp.txt` keyed to the first. A change that moves no
  allocation counter still moves instructions. A new counter, even a purely
  additive one, moves the siblings' files too.
- **Read kq's kanso pin from kq, never from prose.** Clone `kanso-lang/kq`:
  its `.kanso-version` holds the pin, and
  `git rev-list --count <pin>..origin/main` in kanso says how far behind it is.
- **`bench/emitted_golden.txt` counts what the compiler wrote for the
  decoder**, where the cost goldens count what it allocates. The two move
  independently; watch both and assume neither causes the other.

## Every fix answers a failing spec

- **A fix ships with the smallest program that fails without it**, a fixture
  the size of a postcard. If the bug cannot be reduced to one, the diagnosis or
  the reproduction is not understood yet.
- **Watch it fail, for the right reason, before it passes.** Break the fix,
  run the spec, read the message, restore. A spec never seen red is a guess.
- **Assert what a program does**: output bytes, a diagnostic a user sees, a
  counter a golden pins, peak memory that does or does not grow. A spec on an
  internal verdict pins the current decomposition and goes green when it moves.
- **Enter where a user enters.** Run the program and read the output;
  hand-built intermediate state asserts a fiction.
- **Run a guard bare.** Never pipe a check whose exit status is the answer
  (`| tail` takes `tail`'s status). Put a read of a produced file in the same
  `&&` chain that produced it, and delete the file first so a stale one cannot
  answer. Before trusting a new check, break what it watches and watch it go
  red; this applies to the plumbing as well as the assertion.
- **The reduced fixture belongs in the corpus**: error goldens for
  diagnostics, micro goldens for one construct, the mem vein for allocation
  shape. A bug with no home there is a gap, and adding the home is part of the
  fix.
- **Run the library's own tests before a push that touches `src/` or `lib/`**:
  `cargo test --lib`. It takes seconds, and no integration test runs them.
- **Pin the number, never a band.** `== 10`, not `< 1024`. A number that looks
  noisy is measured several times, and either it is stable and pinned or the
  variance is the finding.

## The differential law

- The interpreter is the oracle. Every engine that speaks a feature is
  byte-identical on it, pinned by differential goldens. A feature may land on
  fewer engines only if the others reject it with a clear diagnostic, never by
  silently diverging.
- Divergence-prone surfaces (float formatting, utf-8 strictness, rendering) get
  adversarial goldens that probe the edges.

## Verification ethos

- **Harness before core.** For a precision kernel (float parse and render,
  utf-8, dispatch), build the differential fuzzer first, against an
  independently written reference, and iterate to fuzzer silence. Record the
  case count in the pull request ("50M doubles, 0 failures"). The harness
  extracts the real function text from the source, never a copy.

## A measurement bounds what it measured

A number applies to the context that produced it and to nothing that
resembles it. Before an argument rests on one:

- **Read what the number describes first.** A rule's section states its
  exceptions, and a golden's header states what its reading may be compared
  with, including whether a reading from this container may stand beside
  one CI took.
- **A report that something is absent is worth what the search for it was
  worth.** A fixture shows what happened, and a grep for a phrasing finds that
  phrasing.
- **An attribution is not a mechanism.** That a delta arrived with a change is
  a difference-in-differences; it becomes a cause when something isolates the
  change and agrees.
- **A withdrawn claim is corrected everywhere it travelled**: the log, the
  page, the issue, the pull request body.

## External state is normalized before it is measured

A counter reads the code under test and nothing else. Every piece of state the
code did not produce (a cache, a file the loader parses, a layout the linker
chose) is cleared or fixed before measuring, so two runs of the same code read
the same number. Clay: "you want to set up the run so that any external State
like this is normalized." A term that cannot be normalized is excluded and the
exclusion is named in the golden's header. Counting it and explaining it is
what this rule forbids.
