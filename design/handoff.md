# Where the work stands

Written on 2026-12-28, as the work moves from Claude Code to Antigravity. Start
here, and delete this file in the pull request that finishes the last of it.

## In order

### 1. #2701, if it is still open

Branch `claude/values-kept-by-path`. It fixes #2695, #2697, #2699 and #2700. Two
of them give wrong results in programs people can write: a printing loop that
files into lists under keys can crash, and a name bound before an early return
can change the value the return uses.

The last push repaired three ratchet rows that had proved nothing. CI has to run
again on it:

- Wait for the nine required checks and the twelve `ratchet's rows` shards.
- Read each shard's log for `BLIND`, `STALE`, `BROKE` and `UNBUILT`. A shard goes
  red when a mutation it applied was not noticed, and that is work on this branch.
- If the `cost goldens` job names rows that moved, copy its values into the
  goldens, then `kanso run scripts/welfare -- --set "<why>"`, then
  `kanso run scripts/golden_prose -- --write`, in that order.
- Squash-merge on green. Check the content on origin/main, and that the four
  issues closed.

### 2. Move the compiler pins

Each repository builds the kanso its `.kanso-version` names. All four predate
#2701:

| repository | pin | after the bump |
|---|---|---|
| senro | `e0e6b0438` | nothing an app writes changes, so `VERSION` stays |
| shirabe | `e0e6b0438` | merging deploys the site: watch it, then load it |
| kq | `61182ca55` | its cost and instruction goldens may move: take them from its CI |
| vse | `61182ca55` | the same, for its counters |

One pull request each. senro first, since shirabe is built with it.

### 3. #2698: a printing loop keeps large lists it has dropped

Prototyped on `claude/a-loop-starts-over`, which is cut from #2701's branch.
`design/a-loop-starts-over.md` there says how it works, what was measured, what
has not been run, and the remaining steps in order. Merge main into it first.

### 4. #2702: a printing loop that grows a list of strings

Not started. The #2698 prototype makes the loop about five times cheaper, and it
still grows faster than the list does. Measure it again after #2698 lands.
`design/handoff/bench/issue_2702.kso` on `claude/handoff-tools` is the program.

### 5. #2703: two safeguards that may no longer be needed

A cleanup that #2701 left. The issue names both and says what done looks like.

## Tools

`claude/handoff-tools` holds the program generators and measuring scripts these
branches used, under `design/handoff/`, with a README. It is storage and does not
merge. The most useful is `loops/runst.py`: it writes random loop programs and
compares a native build under AddressSanitizer with the interpreter. It has
found wrong answers that no written test had.

## The other repositories

- **senro**: the web framework. Its own `AGENTS.md` says how to work on it. No
  open issues.
- **shirabe**: the music app at shirabe.xyz, senro's first real user. A merge to
  `main` deploys it. Its README says how. One thing is open: it crashed iOS
  Safari on a friend's iPhone. A guard is live and the cause is unknown. Finding
  it needs the iPhone's model, its exact iOS version, and whether the home page
  crashes too. Clay can ask.
- **kq** (a jq in kanso) and **vse** (a voting simulation) are run by kanso's CI
  too, so a change to the language is tested against them. `sh spec.sh` in each.
- **kanso-json**: the JSON library. It tags its own releases when its version
  changes.

## Things that are easy to get wrong

- main's branch protection wants a branch that contains the current main.
- A ratchet shard is not a required check, so GitHub will offer to merge with one
  red. Read it anyway.
- `KBlock` in `src/runtime/core.c` stays on one line, because
  `src/main/clang.rs` copies declarations out of the runtime by line.
- `docs/kanso.wasm`, `docs/kanso-runtime.wasm` and `docs/library.html` are built
  by CI and are not committed.
- Run one `--test golden` at a time. Two at once share files.
- Names in old issues and log entries such as "cloud" and "the chat" mean the
  agent that did the development and the session where Clay decided things.
