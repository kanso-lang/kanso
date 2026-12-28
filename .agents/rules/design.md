---
trigger: always_on
---

# The log, hygiene and design


## The log

- **design/compiler-log.md holds the most recent entries**, as many as
  `scripts/archive_log.sh` keeps; older ones move, unedited, to
  design/log/compiler-log-archive.md. Append to the live file and run the
  script, which moves the oldest out when there are too many. Search the
  archive before calling an idea new.
- **A design note whose work has shipped is deleted.** The log carries the
  history.

## Hygiene is continuous

Clay: "the instructions should explicitly maintain ongoing refactoring so that
things stay hygienic over time and I don't have to explicitly remind you."
Cruft here has one recurring shape: a fact written in two places and corrected
in one.

- **Leave each file you touch cleaner than you found it.** A small cleanup of
  code or prose the pull request already changes goes in its own commit.
  Anything larger becomes a `cleanup` issue.
- **One fact, one home.** A number, list or rule lives in one place and
  everything else points at it. A second copy is deleted or made a pointer in
  the same pull request. A test whose only job is keeping two copies in step
  means one copy should not exist.
- **The cleanup queue is worked as it is filled.** The agent lands at least one
  `cleanup` pull request for every five other pull requests it merges, from the
  open `cleanup` issues by priority, in either lane.
- **The agent sweeps the repository once a week** and files a `cleanup` issue in
  the right lane for each finding, with the evidence and what done looks like:
  a rule or fact stated twice; a count in prose a script could print; a design
  note whose work shipped; a source file past a few thousand lines with seams
  in it; tracked files nothing reads; a test that only keeps two copies in
  step; docs describing something that no longer exists. A finding that needs
  Clay to talk it through is `lane:chat`.
- **A refactor is a pure move.** No golden changes. A compile or machine-code
  row that moves by layout is named as layout in the log, and welfare moves are
  reported and banked like any other.
- **Instructions are rules, not stories.** This file states each rule once,
  with its reason in a sentence or two. How a rule was learned belongs in the
  log.

## Design flow

- A design decision goes where The tracker says. It goes in the log, and the
  issue is relabelled or closed in the same change; implementation starts
  once it is recorded.
- **Docs say how things work now (#2666).** A page carries no note on what was
  removed or replaced. When a part of the language goes, the pull request that
  takes it out rewrites or deletes every passage that describes it. Git and
  the log hold the history. Clay: "there's no point having a retired note on
  anything."
- **senro's design is the agent's to make (#2280).** Its names, API and
  conventions are decided by the agent from the principles in senro's
  `PRINCIPLES.md`, with no question per decision, until Clay reviews the
  whole. Clay: "when you think it's gorgeous, only then do i step in and take
  the 5000 ft view and dictate any major rewrites." A question about kanso
  the language goes to the committee, as The tracker says.
- **No `for` loops, anywhere (#2395).** kanso has none, and nothing built on
  it gets one: a template or configuration language walks a collection with
  `each`, `map` and their kin. Clay: "we NEVER EVER EVER EVER want 'for' loops
  in kanso. we use collection pipeline constructs like each and map."
- **An app goes through its models (#2394).** senro app code, the examples
  and what the generator writes hold no SQL and no `pg/query`. A read or a
  write the models cannot express is a gap in senro, fixed there.
- **senro ships as releases.** An app gets senro with `kanso install`, which
  resolves the highest `vX.Y.Z` tag. senro's `VERSION` names the release,
  and its release workflow tags the main commit that first carries a
  version, since the agent may not be able to push a tag. A merge that changes
  what an app writes or runs raises `VERSION` in the same pull request: the
  minor while senro is 0.x when an app must change to follow, the patch
  otherwise. The site's `docs/senro/senro-version` names a tagged commit.
  Clay: "it definitely needs release tags."
- **senro may ask the language for more.** Clay: "this real world use case
  for kanso may lead to several more language tweaks. in general i support
  ambition as long as it fits with the stated goals for the language and the
  principles behind them." Such a change is proposed to the committee.
- **A senro design may go by the committee.** Clay: "definitely feel free to
  run any of these designs by the language committee to find beauty and
  elegance." The reading goes on the design's issue.
