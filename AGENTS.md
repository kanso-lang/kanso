# AGENTS.md: kanso

Guidance for any agent working in this repository. kanso is a programming
language: its compiler (`src/`), its library (`lib/`), its C runtime
(`src/runtime/`), its website and book (`docs/`), and the scripts that measure
it (`scripts/`, `bench/`).

These files are the whole of the instructions. This one holds how the work is
run. The rest are in `.agents/rules/`:

- `writing-voice.md`: how prose is written. The website and the book are the
  product, and they have to read like a person wrote them.
- `engineering.md`: goldens, specs, the interpreter as the oracle, measuring.
- `performance.md`: the welfare number and the performance goldens.
- `design.md`: the log, hygiene, and how design decisions are made.

**Read `design/handoff.md` first if it exists.** It says what is unfinished and
what to do next. Delete it in the pull request that finishes the last of it.

The history behind these rules is in the log (`design/compiler-log.md`) and in
git. The files state the rules.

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
says what happened. `lane:cloud` is the
agent's lane and `lane:chat` is Clay's. Read the queue with
`gh api 'repos/kanso-lang/kanso/issues?state=open&labels=<label>'`, or with
whatever GitHub tool the session has.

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
  the committee cannot settle: a refused action, a permission, or a
  question Clay has said he wants put to him.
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
