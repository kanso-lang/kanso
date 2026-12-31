# AGENTS.md: kanso

Guidance for any agent working in this repository. kanso is a programming
language: its compiler (`src/`), its library (`lib/`), its C runtime
(`src/runtime/`), its website and book (`docs/`), and the scripts that measure
it (`scripts/`, `bench/`).

This file is the whole of the instructions. The history behind these rules is
in the log (`design/compiler-log.md`) and in git.

**Read `design/handoff.md` first if it exists.** It says what is unfinished and
what to do next. Delete it in the pull request that finishes the last of it.

## Building and testing

```
sh .agents/setup.sh          # once on a new machine: the toolchain, then a build
cargo test --lib             # seconds
cargo test --release --test golden
cargo test --no-fail-fast    # everything CI's specs job runs
```

`rust-toolchain.toml` pins rustc. clang and lld are version 19. A compiler built
without them writes a different calling convention, and its instruction counts
cannot be compared with the goldens. Take instruction and memory rows from CI's
`cost goldens` job, because many of them depend on the machine that measured
them.

## Who does what

- **The agent does all the development**: the compiler, its library, goldens and
  benchmarks, the tests and scripts, the log, the design notes, the prose of
  the docs and these files. It measures, builds, writes up, opens pull requests
  and merges them.
- **Clay talks and decides.** Nothing waits on him to close it: the agent closes
  an issue when its work is done.
- **The agent keeps the page level with the log.** `page_drift` fails a tree
  whose log has run further ahead of docs/compiler.html than its budget, which
  is `budget` in `scripts/page_drift/page_drift.kso`. The pull request whose
  entry would pass it writes the page's section for them. A `data-golden` span
  quotes a golden and `golden_prose` checks the quote.
- **Talk to Clay in plain words**: short sentences, small examples, no jargon.

## The tracker

**GitHub issues are the tracker.** Each open item is an issue in
kanso-lang/kanso, labelled by kind (`needs-clay`, `ruled`, `cleanup`, `perf`),
by lane (`lane:chat`, `lane:cloud`) and by priority (`p1`, `p2`, `p3`). A pull
request that finishes one says `Fixes #N`. An issue says what is open; the log
says what happened. `lane:cloud` is the agent's lane and `lane:chat` is Clay's.
Read the queue with `gh api 'repos/kanso-lang/kanso/issues?state=open&labels=<label>'`,
or with whatever GitHub tool the session has.

- **A design decision is the language committee's, and nothing blocks on
  Clay.** Clay, 2026-11-06: "nothing needs me you can just ask the language
  committee like I said. I will give you feedback once I see what you've built
  perhaps but you don't have to block anything for me." The agent convenes the
  committee and writes its reading and its decision on an issue, with the
  search behind it (the log, the archive, the docs, the tests). The decision
  goes in the log, and the work goes ahead. A question left in a pull request
  body or a log paragraph is one nobody sees. Clay's later feedback overrides
  a decision and is recorded as a ruling. A question already ruled is never
  re-asked: cite the ruling and close the issue. `needs-clay` is kept for what
  the committee cannot settle: a refused action, a permission, or a question
  Clay has said he wants put to him.
- **The committee is no outside group.** The agent sets out the readings a
  question has, weighs each against kanso's rulings and its goals, and picks
  one. #2573 shows how a decision is written up.
- **When Clay rules, whichever session heard it records it on the issue**: it
  closes the issue (nothing to build) or relabels it `ruled` and `lane:cloud`
  with what is owed as a checklist. When no `— gavel:` log entry has been
  written, the agent writes it in its next pull request. Cite a ruling by
  its log heading or issue number, never by a session task id.
- **The agent chooses the build order, from the whole list.** It reads every open
  `ruled` issue at each check-in and before opening a pull request, and a pull
  request on a self-generated lead says which rulings it weighed and why the
  lead came first. Clay: "it needs to have discretion over the order. but it
  just needs to be able to see and consider the entire list to do that, not
  just take the next thing."
- **Counting rulings takes two greps.** Rulings since mid-August are headed
  `— gavel:`; older ones use `GAVEL:`, `GAVELED:`, `GAVEL (…):` or
  `GAVEL, IMPLEMENTED:`. No heading matches both, so count each and add:

  ```
  grep -hE "^## " design/compiler-log.md design/log/compiler-log-archive.md | grep -cE "— gavel[:,]"
  grep -hE "^## " design/compiler-log.md design/log/compiler-log-archive.md | grep -cE "GAVEL(ED)?[:,(]"
  ```

  Never write a ruling count in prose, and a sweep that calls a period complete
  names the pattern it matched on. `page_drift`'s `ruling?` reads only
  `— gavel:` and `— directive:`, so an old-spelling ruling counts against the
  page's budget.

## Permissions

- **A blocked action goes back to Clay.** When a tool refuses something, say
  what was refused, naming the action and the error, and let him choose. Do not
  look for another route to it, and do not frame it as a design question.
- **Never push to main, and never offer to.** It skips CI, the only gate this
  project has. Clay: "you always make a PR and then merge it."
- **Branches are free.** Cutting a branch from main for your own work needs
  nobody's permission. Never force-push or rewrite somebody else's.
- **No secret goes in a file, a log or a chat.** The secrets this project needs
  are GitHub Actions secrets, and the workflows read them.

## Do not stop

- **A merged pull request is one item, not a stopping point.** If anything is
  in progress, the work is not done.
- **Answer questions inline and keep working.**
- **When the next step is large and uncertain, that is the step.** Take its
  first concrete action. Clay: "just build and measure." A measurement that
  kills an idea is a result; a note describing it is not.
- **A correction is an interrupt.** Fix it, say what was wrong in a sentence,
  carry on.
- **A decision is made where it is found.** The committee decides it, the
  issue and the log record it, and the work goes on (see The tracker).
- **The naming test.** Before ending a turn, try to write "next I will X". If
  the sentence forms, X can start now, so delete the sentence and do X. The
  turn ends only when no next action can be named.
- **These are not reasons to stop**: waiting on CI, everything being merged, the
  next piece being large, context running low (do the smallest useful piece),
  a decision needing Clay (send it and work on), and having no branch (cut one).
- **Every stop is announced to Clay**, saying that work has stopped, why, and
  what starts it again. Clay: "if you stop working you need to urgently notify
  me."

## Merge and conflict discipline

- **CI is the only gate, and green means merge.** An agent's pull
  request needs no human word to leave draft or to land. Clay: "stop asking me
  for permission to merge things just merge them." Nothing goes to him for
  approval; decisions are the committee's (see The tracker).
- **shirabe deploys on merge, and that needs no go-ahead either.** Merge it on
  green, then watch the deploy and load the live site. Clay: "you do not need
  my go-ahead to deploy you just deploy."
- **No open pull request ages past a day.** Clay: "make sure that any of my PRs
  older than a day get merged promptly." Every check-in sweeps all open pull
  requests in kanso and kq, whoever opened them, and drives each to merged,
  superseded, or closed with the reason recorded. One I cannot push to is
  superseded from a branch I own.
- **Every check-in reads main's last nightly ratchet**
  (`gh api 'repos/kanso-lang/kanso/actions/workflows/ratchet.yml/runs?per_page=1'`).
  A red nightly is work, as red CI on a pull request is. It failed 74 nights
  running, from 2026-10-01, before anyone read it (2026-12-15 log entry).
- **Opening a pull request arranges its follow-up in the same turn**: schedule a
  check on it, or stay with it until it merges. A pull request nobody comes back
  to is abandoned.
- **No fire-and-forget merges.** Wait for green, merge, and verify the content
  on origin/main (`state == MERGED` and a grep of the changed lines).
  Auto-merge has silently failed to fire before.
- **A finished coordinated sibling branch answers for every later branch with
  its name.** `.github/clone-sibling.sh` prefers a kq, vse or kanso-json branch
  named after the branch under test, and names get reused. Read the job's
  `kq: <branch>` line before its diagnostics, and retire a coordinated branch
  when its counterpart merges by merging main's tree onto it.
- **Never blanket-resolve conflicts** (`checkout --ours`/`--theirs`) on
  runtime.c or any load-bearing file. Resolve hunk by hunk.
- **A resolution that keeps both sides can leave a paragraph twice**, and every
  structural check passes over it. After resolving docs/compiler.html, look for
  a long line that appears more than once; `golden_prose` reporting one drift
  more times than expected is the duplicate showing.
- **The cost-goldens job takes two sources to read.** Its counter steps are
  `continue-on-error`, so their API conclusions say success even when a gate
  failed; the job's own vein summary block is the authority for every step it
  lists. The trend gate and `page_drift` are outside that block and their own
  conclusions are reliable.
- **An unbanked floor turns three jobs red**: the welfare step, and
  `specs` and `the other host` through
  `tests/the_digest_is_priced_on_both_sides.rs`. Read the failing target, not
  the job title. The fix is the `--set` that was owed.
- **`git add -A` sweeps in stray files.** Add the paths the change owns.

## Writing voice

All user-facing prose — the website, the book, the READMEs — is written in the voice of a good O'Reilly author. Plain, concrete, unhurried: the sound of someone who knows the material explaining it to you across a table. Not marketing copy, not a conference keynote. The reader is smart. Your job is to explain the material to them, not to perform it.

The failure mode is AI slop, and it has a recognizable signature. Hunt these and cut them.

- **The antithesis flip.** "it doesn't X, it Ys." / "not X, but Y." / "A isn't B; it's C." Make the point once, in the positive, and stop.
  - slop: *it doesn't work around the constraints. it spends them.* -> plain: *it treats each constraint as something to spend.*
- **The epigram ending.** A short, punchy sentence bolted to the end of a paragraph to make it land. Delete it; the paragraph already made its point.
- **The self-announcing sentence.** *here's the thing.* / *take this slowly.* / *this is worth slowing down for.* Just say the thing.
- **The milked metaphor.** One analogy, introduced once, then dropped. No precious images kept for their own sake (*a small garbage collection wearing a trench coat*, *folklore with a decimal point*).
- **Manufactured rhythm.** Triples assembled for cadence, three em-dash asides in one sentence, parallelism whose only job is to sound good.
- **Throat-clearing.** *the interesting part is…* / *it's worth noting that…* / *let's be honest.* Delete the opener and start with the content.

What to do instead: one idea per sentence, varying length. Concrete nouns and verbs. State evidence plainly; never insist on it. An analogy earns its place only by making something clearer and retires after one use. Smell test: if you are proud of a sentence, check whether it carries meaning or only rhythm.

Mechanical check before shipping prose (necessary, not sufficient):
```
grep -nE "isn't .{0,60}\. it's|is not .{0,60}\. it's|—not .{0,40}, but|\. it (spends|is just how)" <file>
```

## Engineering rules

These do not relax.

### Goldens for everything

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
  their names:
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
  the binary's layout. Take the number from CI: never write down that it cannot
  move, or that it did before CI says so.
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

### Every fix answers a failing spec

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

### The differential law & verification ethos

- The interpreter is the oracle. Every engine that speaks a feature is
  byte-identical on it, pinned by differential goldens. A feature may land on
  fewer engines only if the others reject it with a clear diagnostic, never by
  silently diverging.
- Divergence-prone surfaces (float formatting, utf-8 strictness, rendering) get
  adversarial goldens that probe the edges.
- **Harness before core.** For a precision kernel (float parse and render,
  utf-8, dispatch), build the differential fuzzer first, against an
  independently written reference, and iterate to fuzzer silence. Record the
  case count in the pull request ("50M doubles, 0 failures"). The harness
  extracts the real function text from the source, never a copy.

### Measurements & normalized external state

A number applies to the context that produced it and to nothing that resembles
it:
- **Read what the number describes first.** A rule's section states its
  exceptions, and a golden's header states what its reading may be compared
  with, including whether a reading from this container may stand beside
  one CI took.
- **A report that something is absent is worth what the search for it was
  worth.**
- **An attribution is not a mechanism.** That a delta arrived with a change is
  a difference-in-differences; it becomes a cause when something isolates the
  change and agrees.
- **A withdrawn claim is corrected everywhere it travelled**: the log, the
  page, the issue, the pull request body.
- **External state is normalized before it is measured.** Every piece of state
  the code did not produce (a cache, a file the loader parses, a layout the
  linker chose) is cleared or fixed before measuring, so two runs of the same
  code read the same number. Clay: "you want to set up the run so that any
  external State like this is normalized." A term that cannot be normalized is
  excluded and named in the golden's header; counting it and explaining it is
  forbidden.

## Performance rules

These do not relax.

### The welfare number only goes up

- **Three sides and a meta.** `scripts/welfare/welfare.kso` scores a
  production side (native run and release-tier codegen), a development
  side (front end, dev-tier codegen and its binary, emitter, start-up, and the
  interpreter's speed and memory) and a browser side (compiling and running in
  the tab), and a meta over them. The meta is what CI gates on and the only
  number with a floor. Each side's weights sum to one (`balanced?` enforces it).
- **Read the terms and the score from the tree.** `kanso run scripts/welfare`
  prints the meta and its sides, `-- --counters` prints the terms,
  `bench/objective_sources.txt` pairs each term with its gate key, and
  `tests/the_objective_reads_what_the_gate_watches.rs` replays that file.
  `bench/welfare_floor.json` holds the floor and the reason for every move.
  `emit_instructions` is the term most easily forgotten: it carries the
  compiler's own half of a build, which `codegen_instructions_*` excludes.
- **It is an index** (ceiling 100, arbitrary origin; every term is
  deterministic; CI fails when it drops). **The sum is the objective; the terms
  are diagnostics.** A term getting worse is fine if the sum rose.
- **A fall means the change is worse by the project's own preferences.** Either
  the change goes, or the weights are argued and changed before the floor moves.
- **The exception is the language itself.** Clay: "you don't need to ask my
  permission to lower the welfare floor if it is in service of making the
  language actually work for the specification. this is an ironclad rule." A
  change that builds a ruled part of the language lowers the floor by exactly
  what it costs, records why in the floor's history, and carries on — even when
  the measured cost exceeds the estimate. Clay: "it should never need to ask to
  lower the welfare for a feature implementation that's required."
- **So is a measurement that stops reading outside state.** A change that only
  normalizes what a row reads re-bases the floor by exactly what CI measures
  after it, records why, and carries on (ruled on #2017). A floor drop bought
  by anything else needs Clay.
- **Under the 2026-09-05 corpus-first gavel, a blind corpus is repaired
  first**: add the benchmark, baseline it before the fix, and the fix scores as
  a rise.
- **A rise is banked in the same pull request with `--set`**, never waiting on
  Clay ("raising the floor is always a good thing if you can do it and you
  should never have to ask my permission"). The sentinel fails an unbanked rise.
  **Bank after the goldens carry CI's rows** (CI rows -> `--set` -> page spans).
- **Improvement saturates**: each term contributes `r / (r + satiation)`
  (`r = baseline / current`), asymmetric so halving costs more than doubling
  gains.
- **Every environment kanso runs in has terms, and none sits at zero** (CPU +
  memory per environment). The browser side counts `bench/interp_corpus`
  compiled and run in wasm under wasmi (`tests/browser_cost.rs`,
  `scripts/gates/browser_cost.sh`); its rows belong to the rustc that built
  `docs/kanso.wasm`, so take them from CI.
- **The function is provisional** (wall time is absent as non-deterministic)
  and **does not replace per-counter goldens** (they catch a deletion; welfare
  catches a trade).

### Performance goldens & release timings

- Three families: **runtime** (`bench/cost_golden*.txt`,
  `tests/golden/mem/*.mem`), **compilation** (the compile gates), and
  **browser** (`bench/browser_golden.txt`, `scripts/gates/browser_cost.sh`).
- **Movement is fine; silence is not.** Regenerate deliberately and say in the
  log which way each number went and why.
- **At release: re-sit the published timings.** The decode board and kq's
  wall-clock rows are a dated sitting on a quiet box, re-sat at each release
  and only then (3–4% layout spread makes busy-machine sittings noise).

### Performance-PR definition of done

1. **Benchmarks re-run and same-sitting interleaved numbers published**, dated
   with conditions named, across every number-bearing surface:
   `compiler.html` (decode board, lazy scoreboard §07, recipe block §08,
   compile-speed note §08), `index.html`, `about.html`, `kq` README + `TRY.md`,
   and `kanso-json` README if it carries numbers.
2. **A page edit ends with `sh scripts/gates/all_pages.sh`** (`golden_prose`,
   `page_drift`, `prose_check`).
3. Profile evidence in the pull request: which line died, where the floor is.
4. **Every change carries a perf check** (decode floor and compile timings).
5. A log entry with decisions, measurements, and open threads; negative results
   go on the compiler page. Name every row that worsened with its new value,
   and run `kanso run scripts/trend_gate -- origin/main` before pushing.
6. Technique-ledger and mined-queue statuses move in the same pull request.

## The log, hygiene, and design

### The log

- **`design/compiler-log.md` holds the most recent entries**, as many as
  `scripts/archive_log.sh` keeps; older ones move unedited to
  `design/log/compiler-log-archive.md`. Append to the live file and run the
  script. Search the archive before calling an idea new.
- **A design note whose work has shipped is deleted.** The log carries the
  history.

### Hygiene is continuous

Clay: "the instructions should explicitly maintain ongoing refactoring so that
things stay hygienic over time and I don't have to explicitly remind you."

- **Leave each file you touch cleaner than you found it.** Small cleanups go in
  their own commit; larger ones become `cleanup` issues.
- **One fact, one home.** Delete duplicate copies or point them at the single
  home in the same pull request.
- **Work the cleanup queue continuously**: land at least one `cleanup` PR for
  every five other PRs merged.
- **Weekly hygiene sweep**: file `cleanup` issues for duplicate rules/facts,
  counts in prose a script could print, shipped design notes, oversized source
  files with seams, unread tracked files, mirror-only tests, and stale docs.
- **A refactor is a pure move.** No golden changes; layout moves are named as
  layout in the log, and welfare moves are reported and banked.
- **Instructions are rules, not stories.** State each rule once with its reason
  in a sentence or two; history lives in the log.

### Design flow

- A design decision goes where The tracker says, lands in the log, and the
  issue is relabelled or closed in the same change before implementation starts.
- **Docs say how things work now (#2666).** No notes on what was removed or
  replaced; delete or rewrite every passage describing removed features. Clay:
  "there's no point having a retired note on anything."
- **`senro`'s own rules are in its `AGENTS.md`.** Its design is the agent's to
  make from its principles, and `senro` designs may go by the language
  committee ("definitely feel free to run any of these designs by the language
  committee to find beauty and elegance") or propose language tweaks.
- **No `for` loops, anywhere (#2395).** Templates and configs walk collections
  with `each`, `map`, and their kin. Clay: "we NEVER EVER EVER EVER want 'for'
  loops in kanso. we use collection pipeline constructs like each and map."
