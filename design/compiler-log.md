# Compiler log

> # ⚠️ THIS FILE IS APPEND ONLY ⚠️
>
> **Never edit or delete an existing entry. Only ADD new entries at the bottom.**
>
> Every performance/memory approach considered, decision made, thing
> tried-and-reverted, and thread left open goes here — so no thread is ever
> silently dropped again. (The dead-reuse thread in the first entry is *exactly*
> why this file exists: a prior session wired `linear.rs` to nothing and no one
> noticed for weeks.)
>
> Newest entries at the bottom. Date every entry. Tag each item:
> **OPEN / DONE / REVERTED / REFUTED / SPECULATIVE**. When you close an OPEN
> thread, do NOT edit it — append a new entry that references it.

---

> The last forty entries. Everything older is in `log/compiler-log-archive.md`,
> unedited — go there for a thread this file does not mention, and search it
> before concluding an idea is new.

## 2026-12-23 — the error channel is gone

The rest of #2570. `err`, `.?`, `.!`, `rescue`, `annotate` and `wrap_err` are
no longer in the language, and neither is `std/testing`, which existed to
look inside a failure. An effect describes something the runtime will do, and
what it yields says how that went.

With them went what each engine kept for a failure on its way up: the box,
the trace of functions it passed, the package that raised it, the licence a
rescue checked against that package, the merge of two failures at a join, and
the test a compiled function made of each argument before its first arm. `src`
is about 2,600 lines shorter than before the pattern work. `src/provenance.rs`
is `src/library.rs` now and says only which files belong to a library.

**What stops a program.** `os/exit`, and a mistake the checker cannot see: an
element of a mixed list used as a number, recursion past the stack, memory
running out. The last three print a line and end with status 1, and nothing in
the program can catch them. A program whose every fiber waits on an empty pool
is in the same class, and prints the sentence it always did with no place
beside it, because no one line is at fault.

**Decisions of the committee**, also on the issue:

- A builtin that is refused by the host answers a value only the library can
  name, `builtin_refused reason`, and the library's own arm turns it into the
  type a program sees.
- Standard input that is not text answers `os/unreadable`, as a file does.
- The words the channel used are ordinary names again.
- An arm written for a type another module owns travels with the type. Where
  one would tie with an arm of the module that is calling, the module's own
  arm wins. An err used to fall between the two. This extends rule 4 of the
  2026-10-12 gavel.

**What it found.** The book's appendix of diagnostics had no entry for
`error[exhaustive]` or `error[effect]`, the two families a reader now meets
most. Rewriting the failure chapter turned up a hole in the check itself: an
outcome answered beside a value read from a map is not asked about, because an
unknown value holds every outcome's bit. That is #2597, and it is next.

**What moved in memory.** A lap that carried a `none` or a failure used to
skip its rewind, on the ground that the call would only pass the value on. A
none is a value an arm takes, so a loop that carried one never handed its
garbage back. `mem/a_loop_carrying_a_none_gives_its_garbage_back` held
33,554,432 bytes and holds 1,048,576.

A scanner's record travels in registers, and its slot stays unboxed beside an
arm for another type, `e@(parse_failure _ _)`, where only an err's arm was
excused before. A value that is not the record crosses a loop's rewind in the
same two words with its mark kept aside, so the record it stands in for is no
longer built once a lap.
`mem/a_built_outcome_crosses_a_beat_carry_in_two_words` pins that for an
outcome with a string of its own.

**What moved in the program's speed.** Measured in this container against the
branch below, with the same LLVM. Every binary's machine code is 5 to 11%
smaller. Ten of the fourteen benchmarks ran fewer instructions, deepbench by
4.8% and runbench by 1.1%, because the tests are gone. jsonbench ran 6.0%
more: LLVM had inlined `json/obj_value` into its caller at the 2000 threshold,
and on the shorter code it stopped, for a reason nobody has isolated.

The threshold is 2500 now. Against 2000 on this tree, jsonbench reads
547,290,660 where it read 581,597,127, runbench 1,031,315,016 where it read
1,056,531,367, and pendbench 144,239,822 where it read 151,437,154. At 3000
and 4000 runbench reads 1,032,627,436 and 1,032,650,642. Building runbench
takes 7.1 seconds of processor time at 2500, 6.5 at 2000 and 7.8 at 4000. The
branch below took 7.1 at 2000, so a release build costs what it did.

encodebench runs 1.6% more and the threshold does not reach it: LLVM calls
`esc_byte` from the fold's loop where it used to inline it into the lambda. At
4000 it comes back, 5.2% under 2000, which is not enough to buy the build.

**What got worse in the counters.** Each of these is small, and each has a
line here because the trend gate asks for one.

- `a_growing_map_in_a_rewound_loop_waits_for_its_copy_evac_bytes` is
  22,429,104, from 21,148,784, with
  `a_growing_map_in_a_rewound_loop_waits_for_its_copy_evac_allocs` 431,
  `a_growing_map_in_a_rewound_loop_waits_for_its_copy_alloc_bytes` 45,252,736
  and `a_growing_map_in_a_rewound_loop_waits_for_its_copy_allocs` 80,087. The
  move arrived with the commit that lets a none cross a rewind in two words.
  The loop runs the same number of passes. Why its stages copy more has not
  been isolated.
- `scan_evac_allocs` is 63 and `scan_evac_bytes` 9,744, from 37 and 8,912.
  They arrived with the same work, as did the rise in `run_evac_allocs` to
  2,246, from 2,220. `run_cohort_frees` went from 13 to 16 over the three
  steps before it.
- `an_evaluator_carrying_any_value_round_its_cycle_rewinds_sh_str` is
  1,367,616, from 1,279,776, because the fixture now asks for its bytes from
  a string. Its `sh_buf` went from 91,456 to nothing, and it allocates less
  in all.
- `module_defines` is 132, from 131: the lent module defines one function
  more, in 1,214 lines where it took 1,311.

The ratchet loses the mutations that broke only the channel. The rest that
named its lines break the lines that do the work now, some of them under new
names, and `a_traveling_arm_ties_with_the_modules_own` is new.

## 2026-12-23 — an outcome beside a value from a map is asked about

A function that looks a dish up in a map and names the miss answers a price
or an `unlisted`. The checker let that answer into arithmetic, and the
program stopped at run time (#2597).

The issue blamed the outcomes' bits, on the reading that an unknown value
holds all of them. It holds none. What an unknown value holds is the bit for
an effect, and an outcome beside that bit is passed over, because an effect's
set carries what the effect will hand over and that has not arrived. So every
outcome joined with a value from a map, a list or a function value read as
one still inside an effect.

A known effect has a bit of its own now, set where one is made: `print`, a
`.>`, a join, `effect`, and the builtins that answer one. `MISS` sits beside
`NONE` the same way, and for the same reason. An outcome is passed over
beside that bit and refused without it.

No program in the repository, nor kq or vse, held the mistake. The code the
compiler writes for nine benchmarks is the same to the byte, and `kanso check`
of the compile corpus reads 26,108,172 instructions here where it read
26,110,828.

## 2026-12-23 — an outcome a function hands back is its caller's

`fn held r` over `r` answers what it was given. A missing file handed to it
came back with nothing said about it, and `text/chars` stopped at run time on
the value (#2595). The checker holds an outcome against what a body does with
its parameter and leaves it out of the body's own set, because that set joins
every caller. So the answer never held it.

`outcomes::Returned` says for each parameter which outcomes come back: every
one a bare name takes, less what the arms above took. It reads the tail of a
body, through `if`, a guard, a block and `effect`, and follows a parameter
handed on to another function there. The outcomes are added at the call, from
what that call was handed. An argument written out as a literal picks among
the arms, and the walk stops there, which refuses less.

The first build refused `os/run .. .> os/or_exit .> (_ -> ..)` in three
scripts. `os/or_exit` ends in `effect r`, and its set holds what every caller
hands it, so a finished process read as one kind of answer among several, and
an answer of several kinds may not be dropped. An arm that is one of its own
parameters and nothing else now answers what the call was handed there and
no more, which is the way #2595 asked for.

No program in the repository, kq or vse had the mistake. The code written for
nine benchmarks is the same to the byte. `kanso check` of `lib/json` reads
16,830,702 instructions here where it read 16,627,309, and of the compile
corpus 26,471,649 where it read 26,115,415.

## 2026-12-23 — a refusal says what the reader can do about it

Three things about arms and the types they name (#2598, #2599, #2592).

A call refused for an outcome ended "or give `regexp/split` a
`_:regexp/bad_pattern` arm (in main.kso)". `regexp/split` is the library's, so
nobody can, and `main.kso` was the file of the call. The second way out is
offered only for a function of the program now. It names the file that
function is in and spells the type as that file would.

`f:torn` over a type `shape` exports was told no type is called `torn`. An
import brings its functions and its constructors under their bare names, and
an annotation was the one place its types did not answer to theirs. The
committee read that as a gap and not a rule: nothing in the log or the archive
asks for the qualifier, and a test file, which calls its library's functions
bare, had no way to write the arm at all when the library's directory is
called `kanso-json`. So `f:torn`, `f:[]torn` and a wrapper over `torn` take the
imported type. A module's own `torn` wins over an import's, as it does for a
construction, and a name two imports bring is refused with both spellings, as
a bare call is. `(torn at)` with two owners took one of them in silence and is
refused the same way. An import whose only use is a type in a pattern counts
as used.

The same walk had two more holes. An annotation with a module in it was
checked by nobody: a comment left it to the import resolver, which never
asked. `_:os/file_not_fuond` checked clean and was an arm that never ran, and
the file that was not there went on to the arm below. It is refused in the
words a bare unknown name is. And `_:held/held` over a type `held` keeps
private was let through where a call of a private function is refused. No
program in the repository, kq or vse held either.

## 2026-12-23 — a page is refused what a page does not have

Clay ruled on #2573 that a target declares what its host can do and that a
program reaching for more is refused where it is compiled. Until now a page
that read a file was built, and told in the tab that the file was not there.

A page has no files, processes, sockets or standard input. `src/target.rs`
names the 23 builtins that need one of them. `kanso build --wasm` and the
playground walk the program from its entry and refuse the first call that
leads to one, with the way there:

```
error[target]: `os/read_file` needs files, which a browser does not have, and
the program reaches it by `store/shelf` → `os/read_file`
```

Two questions were open. The first was whether to refuse the import of
`std/os` or only what the page reaches. The committee took what the page
reaches, because a module the server and the page share is the reason to have
one language on both sides, and refusing the import would split every such
module in two.

The second was what counts as missing. `os/args` and `os/env` stay: a program
run with no arguments and nothing set in its environment is an ordinary
program, and that is how a page runs every one. The clock, sleep, random
numbers, both output streams and `os/exit` stay as well. A page has them.

A function that only names its builtin is written into its caller before this
check runs, so a route can end one step early. The message finds the
library's function over that builtin and names it, since `builtin_is_dir` is a
name no program can write.

The code that answered for the missing host is gone. The runtime built for
wasm32 leaves out its socket, process and file arms, and goes from 320,697
bytes to 272,008, which is what a page downloads. `wasm/shim.c` keeps the
three 128-bit helpers and none of its stand-ins, `wasm/include` is deleted,
and `BrowserExecutor` no longer says that the playground has no filesystem.
The native runtime compiles to the same machine code, byte for byte.

`tests/golden/native_route_gaps.txt` listed 15 corpus programs the page
answered differently from native. It lists the 46 the page refuses now, each
with what it needs. The other 31 were programs that hand an effect the wrong
kind of value, whose run-time refusal the page no longer reaches.
`tests/build_wasm.rs` holds the message, and holds that a page may import a
module whose file reading it never calls. The ratchet's
`a_page_is_not_asked_what_it_reads` takes the check out and turns the first
red.

## 2026-12-23 — what a function answers beside its record stays off the heap

#2576 asked for `token | ended` and `int | divide_by_zero` to come back in
registers, now that a failure is an ordinary value beside an answer. The
parser's `parsed | parse_failure` already did, since the error channel went.
Two things kept other programs from it.

**The spelling of the arm.** A scanner whose caller wrote `(token value pos)`
built nothing. One whose caller wrote `t:token` and read `t.pos` built every
token, because the analysis takes a record that reaches a name for one that
escapes. An arm that names a record and only reads its fields is the arm that
takes them apart, so the compiler rewrites one into the other after the checks
have run. A loop of a thousand tokens goes from `sh_rec=64,048` to 48, which
is the one record that says where the text ended. A type that has another type
under it keeps its name, since the two patterns answer differently for the
values of the one below.

**Two records in one answer.** With both arms taken apart, `token` and `ended`
each qualified, and the analysis gave the registers to neither where one group
could answer both. One of them keeps the registers now and the other is what
the words are marked for: the type more groups answer, then the one with more
fields, then the first declared. The choice moves cost and no answer.

**A zero divisor.** Its answer was three allocations, the text, the
`math_failure` over it and the `divide_by_zero` over that, and it is the same
value every time. Both of them are built once before main. A loop that meets
142 zero divisors goes from 428 allocations to 2.

No benchmark's counters move, and no memory golden but the two new ones:
`a_token_read_by_its_fields_stays_in_registers` and
`a_zero_divisor_answers_without_building`. The benchmarks' decoders were
already written the way that paid.
`micro/an_arm_names_a_record_and_reads_its_fields` walks the shapes where the
two spellings could have parted. Three ratchet rows take each part out and
turn the memory corpus red.

The first try rewrote the arms before `src/flat.rs` ran, which carries a span
as its fields by the name it is taken under, and
`a_span_handed_on_is_never_built` built nine. The rewrite runs after it.

## 2026-12-23 — the checker asks for an arm only where a value can arrive

senro is about 29,000 lines, written while the language had an error channel,
and moving it over is the first large test of the checks that replaced it.
The compiler refused eleven things there that were right as written. Each has a
fixture now, and a ratchet row that takes the fix out and turns the
fixture red.

- A field three records share, read off a value one of them could not be, was
  told of the outcomes in the other two.
- A binding named for a typeset an import declares was read as the typeset.
- A function that only hands a none on, or asks `x != none`, was asked for an
  arm of its own.
- A parameter called by a name an import has was taken for the import's
  function.
- An arm for a typeset answered every member, where the call could be one.
- `fn blank none` answered its value to calls no none reaches.
- A module's own `bytes`, beside `import "std/text"`, was held to what
  `text/bytes` takes. This one is on main too.
- `fn joined _ _ f:closed`, picked for its third argument, was read as
  dropping a none in its first.
- What a call hands over when it runs was read off every arm, including the
  ones its literal arguments rule out.
- A step that hands a none on was read as answering one where none arrives,
  so a finished process left unread after it looked like a choice of two.
- A page was refused for a function it never calls: the walk took `shape`,
  bound by a pattern in `list/fold`, for the `shape` another module declares.

In the other direction, a none printed by a wrapper with no arm for one had
been let through, and is refused.

A page has no file system, so senro's browser module stopped reading its page
from one. The page's bytes arrive inside the event, as base64, and the wasm
counter that ran it no longer lends it a file.

The row `an imported origin prefixed twice` had a test of its own that no
longer went red when the rule was broken. The micro corpus does, on
`a_bare_imported_unit_is_its_module_s`, so the row reads that and the test is
gone.

## 2026-12-23 — `base64/decode` answers bytes

`base64/decode` read a string's bytes and then built a list with a boxed
number for each. Every caller in senro turned that list back into bytes: a
session cookie, a passkey's fields, and the state a page holds, which with the
next senro is a whole page's data. `browser_page_instructions` in senro's page
benchmark, which reads a page that way, went from 3,671,083 to 4,717,044, and
reading the code for the reason found the list.

It answers bytes now, on both engines, over the same readings. Bytes answer
an index, a length, `==` against a list of numbers and the pipeline functions
as the list did. What changes for a caller is that `text/append` and
`text/utf8` take the answer as it comes, and that it can be sent or written.
`text/append` refused the list, and the last line of
`micro/base64_spells_and_reads_on_every_engine` holds that.

The kernel asked what a character was with a chain of comparisons, and looks
it up in a table of 256 now. The harness that holds both decoders to a
reference written apart from them passes on the new one. On senro's page the
bytes took the row to 4,191,616 and the table took it to 3,998,382. The rest
of the rise is work the old count never held: the module used to be handed its
page as bytes by the host.

**Rows.** The run program holds a cookie's trip there and back.
`run_alloc_bytes` goes from 269,465,043 to 268,660,371 and `run_allocs` from
2,573,374 to 2,572,574. `run_sh_bytes` rises to 907,392, from 888,192: a bytes
value's own record is 24 bytes, for each of 800 trips.
`work_runbench` goes from 1,070,111,584 to 1,069,439,891, and the shorter
kernel takes 832 bytes out of every program's text. The machine code moved
with it, so `work_oneshot` reads 9,759,210, from 9,759,084, and
`compile_instructions` 24,659,339, from 24,659,161.

One ratchet mutation had stopped building. It gave inference's maps std's
hasher by changing that file's import, and #2584 hands those maps to other
files, so the types no longer met. It changes the alias in `src/hash.rs` now.

## 2026-12-23 — a name a file binds is no use of the import that exports it

`std/net/http` exports a `page`. A file whose function took a parameter called
`page` counted as using `std/net/http`, so an import with nothing left to do
stayed and `kanso check` said ok. senro's generated pages kept three of them.

`mark_bare_quals` marks an import used for a bare name it exports, and did not
ask whether the file binds the name. The walk now carries the names in reach:
a function's parameters, a binding for the lines under it, and a lambda's
parameters for its body. It keeps only the ones an import exports, which are
few.

That cost the front end up to 0.7% on its first CI run, so the walk does
less. A file that writes `list/map` has used `std/list` already, and only
an import with no such use sends anyone to look for bare names. The module
loader also counted the uses of a whole module after counting each file's, and
asked each file the same question over the larger count. A file that passed
its own count cannot fail that one, so the second is gone.

`errors/unused_import_beside_a_local_name` holds all three, and checked clean
before. The new row `local_imported` takes the question out again. Five
imports in the tree were unused by this reading. One was in
`bench/widebench` and is gone, with the same line in kq (kq#255). The other
four are fixtures that import a module so that a local can share a name with
it, and each now also asks the module for something.

**Rows.** Every one that moved fell. `compile_instructions` goes from
24,659,339 to 23,966,877, `entry_instructions` from 129,518,365 to
127,512,678, `library_instructions` from 69,062,787 to 67,320,298,
`browser_compile_instructions` from 434,319,598 to 432,541,614,
`compile_allocs` from 13,999 to 13,871, `interp_allocs` from 1,060,900 to
1,060,729 and `compile_peak_bytes` from 589,265 to 589,030.

## 2026-12-23 — a name bound again is a binding of its own

A body may bind a name it has bound already, a parameter's included, so long
as each version is read before the next. Each version is a value of its own, and
the compiler did not always treat it as one. In a native build a loop that
rebuilt what it carried and read one part of the last turn's value answered
wrongly without a word: over a list, `s = push [i i] s[1]` ended at
`[199999 199999 199999]` where the interpreter ends at
`[199999 199999 199998]`. Over a record it failed on a field the record has.
And `y = add y 2` under an earlier `y` sent
the compiler round forever (#2604).

`beat` compares names. A self-tail-call passing `s` read as one passing the
parameter `s` on unchanged, whose value needs no carrying out of the arena
before a rewind, so the rewind freed what the turn had just built. And a local
is followed through a map with one binding for each name, where the second `y`
found itself.

Two of `beat`'s questions were wrong, and other passes read names the same
way, so the names are made to answer. Once a program has passed its check,
`src/versions.rs` renames a binder that covers a name in scope, with the reads
of it, to a name no program can spell. That comes before any rewrite. A body
with nothing to rename is left as it is, and the emitter asserts in a debug
build that no rewrite brought a covering name back.

`micro/a_name_bound_again` holds the loops, a lambda's parameter over a local,
a destructured name and a binding under a guard.
`micro/a_name_bound_again_from_itself` holds the compile that never ended. Both
failed on main. The new row `bound_again` puts the shared names back. The
comment over the shadowing check said it refused a name bound twice, which it
never did, and says now what it refuses.

The interpreter shared three of these mistakes, so the two engines agreed on a
wrong answer:

- It writes in place where the linearity analysis says nobody else holds the
  value, and that analysis read names. After `p = q` over a parameter `p`,
  `put p "k" i` wrote into `q` as well.
- Fusion moves a chain to the one place that reads it. `a = list/map xs f`,
  then `xs = push xs 100`, folded the longer list.
- The string hoist computes a string once when a statement spells it twice.
  `"is {i}"` on both sides of `i = i * 2` was read once, above it.

Parting the names at the emitter, which this change did first, reached none of
the three. They are in `micro/a_name_bound_again` too.

This was found by writing senro's code another way for #2574, where a chain of
steps becomes a run of bindings and one name is bound again at every step.

Random programs then looked for more of it. Each is a loop carrying one to
four values of seven kinds, whose body binds up to five names, 60% of them
names it already has, and passes them to its next turn. The compiler before
this change disagreed with the interpreter on 55 of the first 370, and on 11
of those it printed a wrong answer and exited 0. With the change 1,800 agreed.
No function in `lib`, kq or shirabe binds a parameter's name again. senro has
three that do, and none of them loops.

The page has a section for this and for the three entries before it.

## 2026-12-23 — a carried slot is asked what it holds

A loop that built each lap's string from the last one's could print bytes
nothing had written, and exit 0 (#2606). `return "{p}!" if i == n` starts a
template with `p` and mentions it nowhere else on that path, so the compiler
names the slot as a string being extended in place. A slot so named crosses the
loop's rewind by identity, because a copy would strip the room its string grows
into. The lap below the exit is free to pass something else: a string built by
a fold, a list, a map. Those are in the arena the rewind hands back.

`k_carry_stage_kept` asks the value now. A string that owns room keeps its
storage outside the arena, and it alone crosses by identity. Everything else is
copied out as an ordinary slot is.

`micro/a_carried_slot_filled_afresh` holds a string, a list and a map filled
afresh, and beside them a string the loop does extend. The first two print
garbage without the change. The new row `roomless` lets any string cross again.

Random programs found this one too, once they were given helpers with guards,
lists of records and lists of lists.

`linear::handed_over_pushes` went in the same change. It answered for the
older browser engine, which was dropped, and nothing has called it since.

## 2026-12-23 — a read is finished only if it ran first

A write goes into the map it is handed when nothing reads that map afterwards.
In twelve ordinary shapes something did, and both engines wrote anyway
(#2608):

```
q = put {} "a" i
v = put q "b" q["a"]
"{q} {v}"
```

printed `{ "a":1 "b":1 }` twice. Nothing writes to `q`.

`put m k (bump m[k])` names `m` twice and holds it once, because a builtin's
arguments are finished before it writes. The analysis counted the names and
took such reads back off the total. It took them off without asking when they
ran, and in several places it took them off twice:

- the read beside a `put` came off once in the body's count and once more
  where the `put` was judged;
- uses were counted on the busier arm of an `if`, and the reads were taken off
  for both arms together;
- a condition's read came off wherever the condition stood. `v = put q "a" 7`
  and then `return x if q["a"] == 1` read the seven;
- a read bound to a name, `x = q["a"]`, came off below the write as it did
  above it;
- a closure stored in the map it reads was taken to have finished reading.

`src/linear/uses.rs` counts in one walk now. On each path it keeps apart the
uses that hold the value, the reads that run where they are written, and the
reads in an expression that may run late. A read below a use counts as a use,
and so does a late one beside it. The counting moved out of `linear.rs`, which
is 180 lines shorter for it.

`micro/a_write_leaves_the_name_it_came_from` holds the twelve shapes and two
loops that must go on writing in place.

The interpreter reads the same analysis, so comparing the engines had shown
nothing. The random programs are now also run on an interpreter built with the
analysis switched off, which copies on every write.

## 2026-12-23 — a string is lifted no further than the names it reads

`return "none" if i == 0`, then `name = i * 2`, then `"is {name}"` on two
lines. That passed the check and ran on neither engine (#2609): the
interpreter did not know `name`, and a native build refused.

`hoist_repeated_strings` binds a string above the statement that spells it
twice. The lines below a `return … if …` belong to the guard's statement, so
the binding landed above `name`. A string that reads a name bound below the
guard is now left for a pass over those lines, where it is still computed
once.

The lift also called its binding `once0`, which a program may use for a name
of its own, and then read the string where the program read its name. It is
`Once0` now, which no program can spell.

`micro/a_string_repeated_below_a_guard` holds both, and the new row
`lifted_past` lifts regardless.

## 2026-12-23 — what the random programs covered

Every generated program is checked, then run on both engines. All but the
first generator's also run on an interpreter that copies on every write.

1. Loops that bind their names again.
2. The same with helpers, guards, records, lists of lists, folds and closures.
3. Short bodies that write to a map, read it and branch, in any order.
4. Loops over records in records, lists of records, text, big integers and
   library pipelines. This one found #2611.
5. The fourth's values carried round cycles of two and three functions.
6. The fourth's loops answering records and lists, and calling each other.

The first three ran 8,220 functions through the compiler as it stood before
#2611's fix, and the fourth and fifth 6,240 through it after. None disagreed.
Two programs of the fifth step past the lap they stop at, and end on no engine.

A native loop holds its garbage until a quarter megabyte has gathered, so a
small program rarely rewinds, and a value read after its storage went back
often still reads right. The last three generators therefore also ran on a
runtime that rewinds at every lap and overwrites what it frees: 3,600
functions, no disagreement. With #2611's fix taken out, that runtime caught 13
programs on two seeds where the ordinary one caught 6.

Comparing the two engines finds a mistake one of them makes. #2604's fusion and
hoist mistakes, #2608 and #2609 were in code both engines run. It took an
interpreter without the analysis to show #2608, and it still shares the hoist
and fusion, so a mistake there shows only when the answer is worked out by hand
or a program stops running.

**Rows.** The five entries before this one land together, so their rows are
read together. The front end parts the bound names of every body, and
the beat analysis asks more before it lets a value cross:
`compile_instructions` goes from 23,966,877 to 24,310,842,
`entry_instructions` from 127,512,678 to 129,449,221, `library_instructions`
from 67,320,298 to 68,563,666, `compile_allocs` from 13,871 to 13,880,
`emit_instructions` from 5,778,283 to 5,807,382 and
`browser_compile_instructions` from 432,541,614 to 433,542,570. The interpreted
program goes from 744,036,223 `interp_instructions` to 744,915,236 and from
1,060,729 `interp_allocs` to 1,060,795.

The runtime is 32 bytes longer in every program, which is `text` at 6,052,557,
and the programs' own rows move both ways: `work_basket` falls to 18,078,567,
`work_runbench` to 1,069,363,833 and `work_runbench_dev` to 3,059,371,181,
while `work_livebench` rises to 938,429,968 and `browser_run_instructions` from
100,399,074 to 100,459,084. `codegen_instructions_release` reads 319,848,544,
970 more than before.

## 2026-12-23 — a parameter handed to another slot is as new as its own

`go (pt (p.x + i) p.y) p` carries last lap's `p` in a second slot. A native
build freed that value and read it back (#2611). Depending on what had landed
in the storage, a program hung, or stopped with a stack error it had not
earned.

A bare parameter crosses a loop's rewind uncopied because it arrived at entry
and lives below the mark. `arg_ok` asked whether the argument was a parameter,
and did not ask what the loop puts in that parameter's slot. A slot fed from
one that crosses now crosses as well, until no more do. The rule for a cycle
of several functions has always run that fixpoint. The rule for a loop that
calls itself did without.

Two slots that only change places are fed by nothing new, and still cross
uncopied. `micro/a_parameter_handed_to_another_slot` holds a record, a string,
a list, a map, a value that moves two slots along, and that swap. The new row
is `handed_along`.

## 2026-12-23 — the sanitizer sweep rewinds at every lap

A native loop holds its garbage until a quarter megabyte has gathered. Most
programs in the corpora never rewind, and a value read after its storage went
back usually still reads right. AddressSanitizer sees neither, because the
arena's blocks stay allocated. kanso#2611 was a read of that kind.

`KANSO_STRESS` builds the runtime with those waits at one byte and with every
freed span overwritten. Nothing that ships defines it, and the object clang
makes without it has the same instructions as before. `sweep.sh stress`, a
second step of the sanitizer job, runs the memory and micro corpora on that
runtime, under the sanitizer as well. The micro corpus had never been in the sweep.

`micro/a_few_laps_of_a_parameter_handed_along` is #2611's loop stopped after
five laps. With the mistake put back, an ordinary build still prints the right
answer and the stress pass does not. The ratchet row `lapped_read` does that.

The sweep had also stopped reading eight programs. #2591 gave seven benchmarks
and the ratchet an import of `scripts/needed`, the sweep's staging directory
did not hold it, and a program that would not build was reported as SKIP, which
fails nothing. The scripts are staged now, and only a play file may be skipped.

It passed one report by name, a sixteen-byte load past the end of a short
string that stays inside its page. AddressSanitizer stops a program at its
first report, so whatever that program did next went unread. The guard on that
load now asks the sanitizer whether the bytes are readable, in a sanitized
build only, and the sweep expects no report at all.

## 2026-12-23 — the tab's compare is called, not copied

The nightly ratchet found a blind row. `equal_bcmp` gives the tab's `bcmp` the
same body as its `memcmp`, and used to turn the browser compile row red: the
compiler kept one of the two bodies and made `memcmp` a call to it. It keeps
`memcmp`'s now, so two equal bodies cost nothing and the mutation changed no
count. Making `bcmp` trap changed none either, since the counted compile never
calls it.

Writing the call out by hand made the compile lighter, which pointed at the
real cost. The link had been copying the whole compare into its callers. With
`memcmp` marked `#[inline(never)]` they call it, `docs/kanso.wasm` goes from
4,524,948 bytes to 4,405,936, and the compile executes 0.23% fewer
instructions.

`equal_bcmp`'s mutation now writes the call from `memcmp` to `bcmp` itself,
and the compile reads 434,135,829. The new row `copied_compare` takes the
attribute away.

**Rows.** `browser_compile_instructions` goes from 433,542,570 to 432,546,704.

## 2026-12-23 — an argument that may be an effect is not one thrown away

A call whose every arm ignores a position is refused when it is handed an
effect there, because the effect can never happen (#646). The check asked
whether the argument might be an effect. A field filled from a list may be
anything as far as inference knows, so `same q.x q.y` was refused with a number
in `q.y` (kanso#2612). An argument that may be every kind of value is let
through now. Asking for a set that holds nothing but an effect would have been
too much: `os/read_file` answers an effect, and its set also carries the text
or the record the effect hands over.

`micro/a_value_that_may_be_an_effect_is_ignored` holds the program, and the
ratchet row `maybe_effect` puts the old question back. Random programs found it
the first time they were compiled as modules. The same text run as a play file
was never refused, so the runs before that could not have shown it.

## 2026-12-23 — a host call reads its addresses unsigned

wasm hands JavaScript an address as a signed 32-bit number, so one past two
gibibytes arrives negative (#2607). The calls the page answers for the runtime
used them as they came. `random_get` then asked for a view that starts so many
bytes before the end of memory, which exists, and filled bytes that were not
the ones the program asked for. Nothing failed.

`wasiHost` turns every number it is handed unsigned before any call reads it,
so a call added later is covered. site_smoke asks for eight random bytes at the
two-gibibyte line and looks at where they went. On main they went elsewhere.
The new row is `high_calls`.

## 2026-12-23 — four things written more than once, each now written once (#2614, #2615, #2616)

The weekly sweep found the same code in several places, and this puts each in
one. Nothing a program prints changes, and no output golden moves.

- **The check of a file against its imports** had three copies in
  `src/lib.rs`, one each for the entry, the prompt and a module. They are
  `check_imports` and `check_beside` in `src/lib/imports.rs`. Only the prompt
  differs, since a name nobody used may be used on its next line, and it says
  so with an argument.
- **The order of imports** was checked twice in `src/parser.rs`. It is
  `out_of_order`.
- **Starting a child process** was written for `run` and again for `start` in
  `src/runtime/effects.c`. It is `k_start_child`. A `run` whose command does
  not exist used to read both empty pipes before it said so, and now says so
  first.
- **The interpreter** made a deferred binding, and the closure behind a piped
  effect, in two places each. They are `eval_bind` and `piped_on`. Whether a
  write may land in the container it was handed was asked in five, and is
  `written_here`.

The mutation `a_shared_seed_copied_every_lap` counted those five copies, so it
now breaks the one. The rest of the mutations that edit these files were run
against them, and each still changes what it means to change.

On one machine, `kanso check` of the compile corpus went from 26,430,862
instructions to 26,428,319, and the interpreted corpus from 770,659,021 to
770,852,098, a rise of 0.025 per cent. Forcing the new functions inline gave
back 26,658 of the 193,077, which was too little to carry the attributes for.
What the rest is made of was not isolated. The tab compiles the corpus in
415,483,276 instructions, 11,994 fewer, and runs it in the same number.

**CI's own scripts.** The effects sweep compares what the two engines say, and
a probe the compiler refuses is refused by both, so it read as agreement. It
is reported now. The packages chapter installed from GitHub, where a hako's
next tag changes what `kanso list` prints, so tagging kanso-json turned main's
book samples red with nothing here having changed. It installs from a mirror
that stops at the release the lock names.

**Rows.** From CI, for everything from the named io failures to here, against
the branch below. Checking a program costs more, and building and running one
costs less. Under callgrind here, `kanso check` of the compile corpus runs
900,880 instructions more, and 615,538 of them are in `infer`, which now
carries which outcomes a value can be.

- `compile_instructions` is 25,134,945, from 24,207,868, `compile_allocs`
  14,242, from 13,879, and `compile_peak_bytes` 632,421, from 589,030.
  `front_end_rounds` is 22 and was 21, and `front_end_visits` fell to 6,888.
- `entry_instructions` is 133,778,572, from 129,061,299, and
  `library_instructions` 70,579,874, from 68,329,243.
- `interp_allocs` is 1,067,161, from 1,060,257, and `interp_peak_bytes`
  1,508,283, from 1,493,466. The interpreted run takes 714,876,428
  instructions, 2.9 per cent fewer.
- `work_encodebench` is 2,372,134,101, from 2,335,230,676. LLVM calls
  `esc_byte` where it used to inline it, as the entry on the error channel
  says.
- `work_scanbench` is 124,117, from 118,312. It copies more at a rewind, and
  the same entry has the counters.
- `emitted_defines` is 179, from 168, and `emitted_other_defines` rose with
  it, to 2,500. The lines the compiler writes fell by 7.5 per cent for the
  decoder and by 15 per cent for runbench.
- Every other row fell. A dev build runs 80,673,289 instructions where it ran
  85,848,749, a release build 280,451,028 where it ran 319,650,704, and
  runbench 1,030,566,318 where it ran 1,064,044,496. The tab compiles in
  415,483,276, from 431,566,053, and runs in 95,198,879, from 100,635,681.

## 2026-12-24 — a wide branch proves its ratchet rows in twelve shards

A pull request proves the ratchet rows its files could have made blind, and it
did so in four shards. kanso#2605 selected 160 rows. Each shard read its
baseline in fourteen minutes, then proved forty rows at about 2.4 minutes a
row, and the four took between 107 and 117 minutes, the last of them ending an
hour and a half after the specs. kanso#2596 selected 269 rows and took a little
over three hours. The branch this entry is on selected 441. Its shards took
between four hours and 48 minutes and five hours and 25, and the fourth was
cancelled at the six a job is allowed, on row 107 of 110.

The rows are most of that, so more shards shorten it nearly in proportion.
There are twelve now, 37 rows each for a branch as wide as this one. A branch
that selects fewer rows than there are shards leaves some of them nothing to
do, and each of those costs a build of the compiler.

The cancelled shard could not say whether any of its 106 finished rows was
blind, because the report is written after the last one. A row that proves
nothing now says so on stderr as soon as it is known.

That run and the one after it found three rows that proved nothing. One mutation keeps every
definition the prune would strike, and the spec for it asked whether
std/text's `to_float` was in the module, which this branch no longer leaves
there. `slice` is what a fused call leaves behind now. The spec walks the
module from its roots and fails on any dispatcher it does not reach, so it no
longer depends on which function that is.

Another stops native from forcing a lazy value for an arm it compiled
without. Its fixture showed which function a failure passed through, and went
with the error channel. The forcing still matters. A lazy value that stops the
program, handed to a function whose only reading arm is for a type nothing
builds, stops the interpreter, and native without the forcing prints its
answer and exits 0. The new fixture is that program.

The third types `math/round` by all its callers at once, so an int's caller
inherits the none a float's can be answered and is refused. Its fixture
rounded the literal 7, and a library call written out in literals is now
worked out by running it, which never reaches that code. The fixture rounds a
length instead.

The count was written twice, in the matrix and on the run line, with a spec
comparing the two. The run line now divides by `strategy.job-total`, as the
nightly's does, and the spec holds the list to one through its length. It was
seen red with a shard missing from the middle of the list, and with a number
put back on the run line.

## 2026-12-24 — CI measures on glibc 2.39-0ubuntu8.14, and no row moved

Every golden that names its host refused to compare on kanso#2617. The jobs
that count instructions install valgrind, which brings the archive's newest
glibc with it, and that is now 8.14. CI measured all ten goldens there, 25 rows, and every row
reads what it read on 8.13. The measured-on lines are the only change, and
the floor stays where it was.

## 2026-12-24 — sizing a cohort's answer skips the token store

kq's rows rose when it took kanso 8fbadd66: 41.2% on a path query into a
188 KB document, 10.6% on printing it whole. Building kq against the commits
either side of kanso#2591 puts the rise there. That change gave the text
`os/read_file` hands over its type, so `decode text` is now a call with a
string argument crossing into a nested module, and it gets a cohort bracket.
The end of a cohort sizes the answer to decide whether to copy it out. A
decoded document is about half of what its decode allocated, the walk stops at
half, and the document stays where it is.

No row here rose with it, because `oneshot` has had a kept cohort around its
decode all along. The walk was 26% of `oneshot`'s instructions.

58% of the values the walk visited there were strings in the token store,
which holds one copy of each short word: a document's keys, mostly. No rewind
reaches one, and nothing in one is sized, but each cost a call, a walk of the
arena's blocks and a second call. `k_worth_sizing` now turns them away before
the first call. The verdicts and every allocation counter are what they were.
In one container `oneshot` goes from 9,967,831 instructions to 9,013,530, and
kq's path query from 15,516,299 to 14,034,489. `chain_finds` counts the
questions once the arena is past eight blocks, and the new mem fixture reads
6,576 of them where it read 42,692.

**Declined.**

- Reading the verdict off a sample, one value in nine at the first level of
  the answer wide enough. It took a further 5 to 9% off kq on a 1.9 MB
  document and nothing off the small one, where the answer is close enough to
  half that no sample settles it. The walk stops at 2 MB, so its share falls
  as documents grow.
- Keeping an answer past a quarter of the growth, where the rule is half. It
  took kq's path query to 12,211,433, and no golden moved. A call whose answer
  is a third of what it allocated would then keep the other two thirds, and
  nothing in the corpus measures that program.
- The same skip in `k_slots_survive`, which moved nothing.

**What CI measured.** `oneshot` 9,685,423 to 8,731,122, `livebench`
922,391,420 to 921,437,301, runbench 1,030,566,318 to 1,029,489,729, and
2,941,168,988 to 2,939,901,646 on its dev build.

A string that is not in the store pays for the question. `work_widebench` goes
to 27,951,889 from 27,759,422, `work_deepbench` to 188,492,389,
`work_pendbench` to 144,282,329, `work_digestbench` to 2,596,252,
`work_jsonbench` to 547,290,707, `work_readbench` to 4,433,892,
`work_scanbench` to 124,127, `work_basket` to 17,521,260 and
`work_escapebench` to 40,160,040. Every binary's `text` grows 496 bytes, to
5,557,359 over the fourteen. The runtime is a little longer to compile, so
`codegen_instructions_dev` is 80,676,232 and `codegen_instructions_release` is
280,460,986. In the tab `browser_run_instructions` is 95,199,906.

## 2026-12-24 — the decode row breaks both proofs of a unique accumulator

The nightly at 02b4fbeca passed fifteen shards of sixteen. The other had a
blind row, "a decode allocation the golden does not know about". Its mutation made `arms_move`
answer false, which empties `linear_params`. The decode benchmark's code came
out byte for byte the same.

`is_unique_source_less` grants a parameter on either of two sets. The second,
`records_handed`, holds the parameters every caller hands over, and it is
filled only in a program that pushes, puts, concatenates or joins text onto a
record's field. The decoder's
accumulators are used once on each path, so the second set grants them as
well as the first. The night before, at c86148273, the row was red; which change
in between gave the benchmark a field to write through was not traced.

The mutation now refuses at the question both sets answer. `jsonbench` then
makes 3,838,971 allocations where it makes 1,125,021, `put_mut_fast` and
`push_mut_fast` read zero, and the gate is red. No compiler or library code
changed.

## 2026-12-24 — gavel: a call contains a crash

Clay ruled on #2581: "seems cool to me. you can proceed with that." With no
error channel left, a crash is a bug the checker could not see, and it ended
the program with every request in flight. `fiber/contain work` runs the work
and answers what the work answered, or `fiber/crashed why`. The checker asks
the caller for the `crashed` arm as it asks for any other.

What the committee settled, on the issue:

- **The name.** `alone` said the work ran by itself, which is what a lock does.
  `crash/contain` answering `crash/crashed` said the word three times.
- **The work is a function**, so nothing in it has begun when the watching
  starts. Anything else is refused.
- **Everything the work starts is inside.** When one of its fibers crashes the
  others stop, and what follows the work is handed `crashed` once. With one
  contained call around another, the nearest answers.
- **The answer is finished before it leaves.** A lazy field that crashes when
  it is read crashes inside. What a function holds is left alone, since nothing
  in the finishing calls it.
- **What still ends the program:** out of stack, out of memory, `os/exit`, and
  every fiber parked on a pool.
- **A value given to a pool is as lazy as it was.** Finishing it at the give
  would charge every pool for the few that share a crashing value, so the crash
  belongs to whoever reads it. A value taken inside and not given back goes
  with the work; a caller takes it outside and lends it.
- **A page is refused it.** The runtime built for wasm32 has no way back out of
  a crash, so `kanso build --wasm` says so where the call is written.

**How it works.** A contained step runs under `setjmp`, and a crash inside one
jumps back. The dead frames released nothing, so the catch does it: the beats
they opened close and hand up what they hold, a constant half built goes back
to unbuilt, and the lazy bindings born since the step began go to the beat the
work ran in. The scheduler then drops every fiber under the nearest contained
join and puts what follows the work in the first one's place.
`contained_crashes_leave_nothing_behind` crashes 400 times with a list built
and a binding pending each time, and ends with nothing live:
`crashes_contained=400`, `thunk_frees=400`, `thunk_live_exit=0`.

**Every crash goes through one function now**, `k_crash`. The deaths that must
not be caught say so by name: `k_out_of_memory`, and `k_broken` for a runtime
that disagrees with itself.

**A bug this found.** `effect 4 .> (&told "a")` printed `a was told <io>` from
a compiled program and `a was told 4` from the interpreter. A partial and the
arguments finishing it lower to one call, and the pipe's value counted as an
argument while it was still an effect. A piped partial goes to the bind as the
callback it is. `a_partial_piped_into_waits_for_the_answer` pins it, and four
new ratchet rows cover it and the containment.

**What CI measured.** A program that contains nothing carries the new runtime
code and seldom runs it. Every binary's `text` grows about 7 KB, to 5,657,592
over the fourteen, and there is more runtime to compile:
`codegen_instructions_dev` is 80,820,363 and `codegen_instructions_release` is
281,335,829. `work_runbench` goes to 1,032,251,008, up 0.27%, and
`work_runbench_dev` to 2,942,450,756. Which of the additions on the ordinary
path that is was not isolated. The other benchmarks move by hundreds:
`work_basket` 17,521,559, `work_deepbench` 188,492,664, `work_digestbench`
2,596,609, `work_escapebench` 40,160,375, `work_indexbench` 1,739,032,
`work_jsonbench` 547,290,964, `work_livebench` 921,437,819, `work_oneshot`
8,731,745, `work_pendbench` 144,282,800, `work_readbench` 4,434,122,
`work_scanbench` 124,426 and `work_widebench` 27,952,120. In the front end
`compile_instructions` is 25,135,659 and `entry_instructions` 133,781,013. In
the tab `browser_compile_instructions` is 415,498,382 and
`browser_run_instructions` 95,940,295. A constant's cell is marked ready by the
call that begins building it, so every program emits a line or more fewer.

Welfare falls 0.01, and the floor goes down with it: the feature is ruled, and
its cost is what CI read.

## 2026-12-25 — a value no arm takes is refused when the program compiles

Clay on 2026-07-24, on #2621: a number that no arm takes passed `kanso check`
and ended the program at the call. The ruling of 2026-12-22, that a value
nobody receives is a compile error, already covered it.

```
fn size 0
  "none"

fn size 1
  "one"

print (size (length xs))
```

The checker now asks `size` for an arm that takes the rest: a name, `_`, `int`,
or a type above it. The same goes for a string and for a bool, where `true` and
`false` are an arm each. A value written out in the call is judged by what it
is, so `size 1` passes and `size 9` is refused. The checker does not follow
which numbers a value can be, so `size (n % 2)` is asked for a third arm.

**What it found.** Five places across the library, the scripts, the book, kq
and the test corpus. One was a real bug: `headed` in
`scripts/diagnostic_coverage` had its `false` arm written with one parameter
too many, so a diagnostic built from a word and a value would have ended the
script. json's `string_end` and kq's copy of it had no arm for a byte that
cannot arrive. Giving kq's an arm made it cheaper: kq#258 banked `path_big`
at 109,478,044 instructions, from 111,361,376.

**What it cannot see.** A value the checker knows nothing about still reaches
its call and stops the program there if no arm takes it. A count of those over
the library, the scripts, kq and senro found none, and one in the test corpus.
A `pub fn` in a library checked by itself says nothing about its parameters,
and the program that calls it is where they are checked.

**The same mistake through an operator (#2628).** `price + 0.5`, with arms for
`price` and `price` alone, was the likeliest way to make it, and no check
looked. An operator beside a value that is surely a record, or a subtype, is
held to its arms the same way. To do that without refusing good programs the
checker learned that a division answers a number once the divisor is shown not
to be zero. It had said a string, as a division on two unknown values may.

**An arm for `==` took the rest of `==` away (#2627).** `==` answers for any
two values. Once a type had an arm for it, comparing that type with anything
the arm did not name ended the program: `money 3 == none` crashed where it had
been `false`. A pair no arm takes is now compared the way it was before the arm
was written, on both engines.

**Two false refusals went with it.** An operator arm between a type and an
`int`, imported from another module, was refused building its own module's
record, because `int` was counted as one of the importer's types. And
`doc "a" + "b"` was refused where an arm takes a string on its right.

Asking for the arm costs the compiler a walk over the calls of a program:
`compile_instructions` is 25,320,747, `library_instructions` 70,987,505,
`entry_instructions` 134,500,799 and `emit_instructions` 5,467,902. In the tab
`browser_compile_instructions` is 416,440,804 and `browser_compile_peak_bytes`
895,904. The arm json's `string_end` gained moves the programs that hold the
decoder: `emitted_branches` is 1,161 and `emitted_other_branches` 16,222, with
two calls fewer in each program, and `work_oneshot` is 8,732,522,
`work_livebench` 921,438,687 and `work_runbench` 1,032,251,477. Every such
binary's `text` falls by 128 bytes, and `front_end_visits` falls to 6,876.

Two ratchet rows hold the refusal in place: one lets every such value through,
and one asks for an arm for values the checker cannot name.

## 2026-12-25 — `std/decimal`, exact decimal numbers

Clay approved it on 2026-12-24, from a list of what Roc has that kanso does
not (#2623).

```
import "std/decimal"

price = decimal/scaled 1999 2
print "{price * 3}"
```

prints `59.97`. A decimal is a record of two ints: the digits, and how many of
them follow the point. kanso's ints grow past a word, so sums and products are
exact at any size. The operators are arms the library writes, as a program may
for a type of its own, between two decimals or a decimal and an int. A float
has no arm, and with the check above `price + 0.5` is refused when it compiles.

- **One form for one number.** Zeros at the end go when a decimal is built, so
  `1.50 == 1.5`. `decimal/fixed price 2` writes the places a price wants.
- **Reading one.** `decimal/of "19.99"` answers a decimal or
  `decimal/malformed`.
- **Division is `decimal/divide a b 4`.** The answer may never end, so the
  caller says how many places it wants. A tie goes to the even digit, and
  nothing over zero is `divide_by_zero`, as it is for `/`.
- **It is not a map key.** No record is, so a program that wants to look one up
  uses the string.

**How it was checked.** The reference came first. A generator wrote random
arithmetic, and the library's answers were compared with Python's `fractions`
and `decimal` modules over 13,600,000 cases with no difference. That harness is
outside the repository, which holds no Python. The one that stays works the
answers out on exact fractions in `tests/decimal_agrees_with_fractions.rs`: it
runs 20,000 cases compiled and 1,000 interpreted on every push, and
`KANSO_DECIMAL_CASES` asks for more. A run of 1,000,000 passed. Rounding ties
the wrong way turns it red.

`a_column_of_decimals_summed` adds 2,000 prices and makes 4,006 allocations,
so what a sum costs is watched.

## 2026-12-25 — a file is imported like a module

Clay approved it on 2026-12-24, from the list of what Roc has that kanso does
not (#2624).

```
import "./words.txt"

print "{length words/text} characters"
```

An import whose path ends in an extension other than `.kso` brings in the file
as a module of two constants, `text` and `bytes`. It is read while the program
compiles, and the binary holds it once whichever of the two is used. Aliases,
renames, re-exports, the unused-import check and `kanso test` work on it as
they do on any module, because it is one: the loader builds a program of two
declarations and hands it to the code that loads modules.

- **A file that is not UTF-8 has `bytes` alone.** Asking for `text` is an
  unknown name, and the message says why it is missing.
- **Two files of one name are refused.** `index.html` and `index.css` are both
  `index`, so the message asks for a word for one of them and shows the line.
- **A file belongs to the module that imports it.** A module is known by the
  last word of its path everywhere in a program, so two called `sub` in
  different folders cannot meet in one. Files called `index.html` in two
  folders are too ordinary for that rule. Each module's file names get the
  module's own in front as they leave it, with a mark no source can write.
- **A folder is not imported.** The first program that wants one can say what
  shape it wants the names and contents in.

The bytes are a new kind of literal in the syntax tree that no source spells,
since a string there must be UTF-8. Compiled code
copies them into memory once, the first time a program reads them, as it does
a string literal.

`Import::qual` now answers what an import's names are written after. Eleven
places worked it out for themselves.

## 2026-12-25 — `debug/see` writes a value and answers it

Clay approved it on 2026-12-24, from the list of what Roc has that kanso does
not (#2622). `debug/see x` writes `total.kso:4  350` to standard error and
answers `x`. It is the one function that acts without being an effect, and
nothing a program computes can tell that it ran.

- **It never changes what compiles.** The first build was an ordinary library
  function, and the checks held it to a function's rules: a none handed to it
  was refused for want of an arm, on the line a person would most want to look
  at. The whole-program check now reads a copy of the program with each
  `debug/see x` replaced by `x`. A program without `std/debug` makes no copy.
- **The place is written in by the compiler.** After the checks each call
  becomes one of a function that takes the place as its first argument. An
  alias, a renamed `see` and a `see` handed to `list/fold` all name the line
  they are written on.
- **Work is not moved past it.** The work-ahead pass runs pure calls during a
  sleep because running them early cannot be seen. A line written early can,
  so a program that holds `std/debug` is left as it was written.
- **A release build refuses it**, by the walk that refuses a socket in a
  browser build, and says how the program reaches it.

The interpreter and compiled code write the same lines in the same order for
every program in the corpus. The order is the one values are worked out in,
which is nobody's promise: a binding nothing reads writes nothing.

`docs/book-play.js` said its list of what a tab cannot replay was a copy of one
in `scripts/browser_differential_run`. That script reads the list from the page
now, and the comment says so.

## 2026-12-25 — an operand its operator never takes is refused when the program compiles

`one "a" < 2`, where `one` answers a record, passed check and ended the program
(#2629). So did `true + 2` and `"a" < 2`. The check that refused `"x" * 2` read
literals and left everything else to the run. Clay's ruling of 2026-12-22, that
a value nothing receives is a compile error, covers these.

Inference already knows what each side of an operator can be, so it now notes a
side that can be nothing the operator takes. Arithmetic takes numbers, the
bitwise three take whole numbers, and an ordering takes two numbers or two
strings. A side that may be the right kind still goes to the run. The check on
literals is deleted, since inference knows a literal too.

- **The report points at the call.** In `fn twice n = n * 2`, called as
  `twice "x"`, the mistake is the call. The entry on #2633 below says how a
  call is held to what the function does.
- **A library's own line is never the answer.** Where the value came to a
  library's operator some other way, such as out of a list, the run still stops
  there and its report names the program's line that called in (#2099).
- **A record is refused only where it cannot be a number.** A type may be built
  on `int` or `string`, and its values work as one. Inference calls both
  records, so a program that declares such a type keeps the old behaviour for a
  record beside an operator with no arm.
- **An effect and a named outcome are left to the checks that already refuse
  them**, whose messages say what to do.

Nothing in the library, the scripts, kq or senro's 190 directories had to
change. Five programs in the run-time corpus did. Each pinned what an operator
says when it stops a run, with a value the compiler can now see. Their values
come out of a list that holds a number too.

## 2026-12-25 — a builtin handed a kind it never takes is refused when the program compiles

The operators' rule now covers the builtins (#2631). `length (measured 0)`,
where `measured` answers 5, passed check and ended the program, because the
check read an argument only where it was written out as a literal. Inference
notes an argument that can be nothing the builtin's row of `BUILTIN_TAKES`
allows.

Three narrower checks are gone: the literal check for every builtin but
`print`, the one for a string handed to `list/concat`, whose advice moved to
the new message, and the one for a list handed to `put` and its kin.

Every program in the library, the scripts, kq and senro compiles as it did.
One benchmark did not. `bench/compile_corpus` handed `text/append` a string,
which it has never taken. The compile gates only check that package and never
run it, so nobody saw. It turns its text into bytes now, and the rows measured
on it are re-based on the corrected program.

Fifty-four programs in the run-time corpus pin what a builtin says when it
stops a run. Each hands over its wrong value through a function passed in as an
argument, whose answer the check cannot know, and each message is unchanged.

Two ratchet rows had to move with the check, and CI found both. A type named
like a builtin was protected by the literal check, and inference protects it
now, so `a_builtin_demand_over_a_declared_type` breaks inference's reading. The
mutation that lets a remainder by a literal be a string or a record no longer
builds the benchmarks, because the operators' check refuses them.
`a_literal_divisor_that_might_fail` lets a big integer in instead, and the
emitted code moves.

## 2026-12-25 — a call is held to what the function does with it

What a parameter holds is joined over every call, so a call with a number hid
another with a string (#2633):

```
fn row n
  text/pad_start "{n}" 4 " "

print (row 7)
print (text/pad_start "a" "4" " ")
```

`src/owed.rs` now reads the bodies and works out what each parameter owes: the
kinds that get past everything the function does with it. An operand of `-` has
to be a number. A parameter handed to another function owes what that one asks.
Every call is held to the answer, whatever the other calls hand over, and the
last line above is refused where it stands.

**The committee's question was which paths count.** Two readings were on the
table for `fn shown n more? = if more? (n + 1) n`, called as `shown "a" false`.
One refuses it, because a branch of the function cannot work with a string. The
other lets it through, because this call never takes that branch. The committee
chose the second: a call is refused when every path through the function stops
on it. The program runs, and a check that refuses a program that runs is wrong
about it. So the two branches of an `if` are joined, and what stands in a
lambda or a lazy binding is left out, since it may never run.

- **An arm no longer answers for calls that never reach it.** The first form of
  #2631 refused `expect s . to (contain 8)` where `s` is a list. `contain` has
  an arm for text, which splits it at the 8, and one for lists. The arm for
  text saw only numbers, so it was refused, though no list reaches it. A
  parameter is now never refused where the body reads it.
- **Two parameters may be ordered.** `before? 1 "b"` is refused, since `<`
  compares the two and neither is wrong alone.
- **Two special cases went.** A function that only renames a builtin needed its
  own check at each call, and a refusal used to infer the program a second
  time to find who called. Both follow from the general rule.
- **What it leaves.** A call that is wrong on one path of two still ends the
  run when it takes that one, and so does a value that comes out of a list.

The analysis is one more walk over the bodies. `kanso check` of
`scripts/ratchet` goes from 195,171,689 instructions to 198,061,061, and of
`bench/entry_corpus` from 138,289,073 to 145,364,768, both counted by callgrind
in this container.

**What the five changes of this branch cost**, on CI's machine. The checks run
on every program, so the front end pays for them:

| row | was | is |
|---|---|---|
| `compile_instructions` | 25,320,747 | 26,853,885 |
| `entry_instructions` | 134,500,799 | 143,041,382 |
| `library_instructions` | 70,987,505 | 75,852,889 |
| `browser_compile_instructions` | 416,440,804 | 427,340,911 |
| `emit_instructions` | 5,467,902 | 5,557,348 |
| `compile_allocs` | 14,242 | 14,348 |
| `compile_peak_bytes` | 632,421 | 644,208 |
| `front_end_visits` | 6,876 | 6,885 |
| `interp_instructions` | 714,284,934 | 715,148,510 |
| `interp_allocs` | 1,067,155 | 1,067,421 |
| `codegen_instructions_dev` | 80,820,363 | 80,828,290 |
| `codegen_instructions_release` | 281,335,829 | 281,365,092 |
| `text` | 5,657,080 | 5,657,976 |

Before each call was held by itself, `bench/entry_corpus` cost 194,236,022
here, so the analysis is also the cheaper of the two ways to refuse a builtin's
argument. The runtime gained the function that writes what `debug/see` saw, and
each of the fourteen binaries `text` adds up is 64 bytes larger.

The programs themselves run as they did. `work_encodebench` lands on
2,372,134,013, 336 more, `work_runbench` on 1,032,251,491, 14 more, and
`work_runbench_dev` on 2,942,451,156, 400 more. `work_oneshot` and
`work_livebench` fell by 595 and 350.

The welfare floor goes down by what this costs. It is the price of refusing
these programs when they compile, which the language owes.

## 2026-12-25 — a module's own name wins over a type an import brings

senro's Postgres client has a function `signed_in`. Moving half of the client
into a module with a type of that name got the function refused: "`signed_in`
takes no fields; its bare mention is its value" (#2635). The names of every
type with no fields, a module's own and its imports', went into one set, and a
call to any name in it was refused. A type with a field raised no complaint, so
a library that added a type with none broke importers that never named it.

A name the module declares for itself is now left out of what its imports
bring. Two places gather these names, one for a module and one for a file a
person plays, and each has a ratchet row.

With that mended the two engines disagreed about a play file. Native code
called the file's function and the interpreter read the name as the import's
type. The interpreter already held that a declared name wins over what an
import brought, for every kind of thing but this one.

A parameter spelled like an imported type with no fields still matches that
type and nothing else. An import's `pub` names arrive bare, so that is what the
spelling says, and the refusal at the call names the type.

**`merge` stays a copy (#2625).** Clay asked whether a value copied to be
changed could be changed where it stands when nobody reads the original again.
Lists, maps and strings do that already, and `merge` on a record does not. A
million merges into one record of three fields, counted by callgrind in a
release build:

| the loop | instructions | allocations |
|---|---|---|
| `merge p { "x":(p.x + 1) }` | 151,648,923 | 1,000,005 |
| the constructor, with every field written out | 141,648,935 | 1,000,005 |
| `put` on a list of three, in place | 100,354,378 | 6 |
| the three fields handed on as parameters | 948,564 | 2 |

Writing into the record would cost about what the list does, a third less. No
program calls `merge` in the library, the scripts, the benchmarks, the
examples, kq, senro or shirabe, so nothing would run faster. The memory does
not grow: each lap gives its record back. A program that merges in a loop is
the reason to look again.

## 2026-12-25 — a module is known by where it lives

Two folders called `sub`, each imported by another module, were one module
(#2636). `qualify` spelled a dependency's names after the word its importer
wrote, so both groups were `sub/made`. Where the arms overlapped the program
was refused, with neither module at fault and, between two packages, nobody
able to rename. Where they did not overlap it compiled: `two/asked 1` answered
`anything, says b` alone and `one, says a` once the program imported `one` as
well, on both engines. A folder called `json` beside `std/json` met the same
way.

An alias split what a name had joined. `import b "../box"` in one file and
`import "../box"` in another loaded `b/box` and `box/box`, two types for one
declaration, and `taker/took (maker/made 4)` answered "something else".

- **The loader names each module once per program**, by the folder or file it
  resolves to (`Places` in src/lib/imports.rs). The first of a name keeps it,
  and later ones are numbered with the mark no source can write, `sub~2~`.
  `ast::spoken` takes the number off, so a printed record, a refusal and a
  trace all say `sub`.
- **A shipped module's name is its own** whether or not the program imports
  it. Fusion, interpolation and the interpreter find `list/`, `text/` and
  `render/` by name, and a program's own folder called `list` was read as the
  library's.
- **Each file's words are read once its imports are loaded**
  (`speak_as_loaded`), so every pass after that compares one name for one
  module. Complaints about the file are put back in its words
  (`in_the_files_words`): `import b "../box"` and `b/nope` is refused as
  `b/nope`.
- **One word for two modules in one file is refused**, with an alias to write.
  Two files of one module may each use the word for their own import.
- **A derivation is shown the app in the entry's words.** It writes kanso from
  the names it is handed, and `text~2~/shout` is not kanso. An app's `text`
  folder can be described and derived into beside `std/text`, which was
  refused before as reading the app around the description.
- **Each file of a module keeps the names it gave an import.** Two files that
  import one folder, one of them renaming a function, had the first file's
  import stand for both, and the other's words were unknown.
- **A test file calls the module beside it by its folder's name**, though it
  wrote no import for it. The library's own `lib/json` and `lib/net/http`
  suites found this: beside the shipped `json`, the folder is `json~2~`, and
  their arms for `json/parse_failure` named nothing.
- **An imported file is named the same way**, so `own_files_names`, which
  renamed two folders' `index.html` apart (#2624), is gone.

Eight mutations were each seen red, `two_files_of_one_name_meet` among them,
rewritten for its new home.

**`strlen` joins the preloaded functions.** #2632's entry row read 143,041,382
in one run and 143,041,389 in the next, from the same source. The profiles
differ in one function under `main`: glibc's `strlen` costs an eight-byte name
20 instructions in the middle of a page and 29 where it ends one, and 22 where
it starts near the end, so a name crossing over costs seven more. The entry
corpus derives, so its directory is listed, and the disk's own order puts one
name or another there. The first guess, that the stack had moved, was wrong:
the strings on it cost the same at every offset tried. The counted runs load a
`strlen` that takes a byte a step, and `address_blind.sh` refuses to start
unless a name costs the same at both places. It refused with the function left
out.

**What it cost**, on CI, over #2632's rows. The compiler does more at each
import, and the longest rises are where the most is imported.
`entry_instructions` lands on 143,108,294 (+66,912), `library_instructions` on
75,862,395 (+9,506), `compile_instructions` on 26,858,332 (+4,447),
`emit_instructions` on 5,570,445 (+13,097), `interp_instructions` on
715,242,058 (+93,548) and `browser_compile_instructions` on 427,503,977
(+163,066). In memory, `interp_allocs` is 1,067,431 (+10), `interp_peak_bytes`
1,508,718 (+435), `compile_peak_bytes` 644,304 (+96) and
`browser_compile_peak_bytes` 896,127 (+223).

`startup_instructions` reads 54,062, up 3,555, and that one is the new
`strlen`: one binary counted under both sets of preloaded functions differs by
3,687 here. The same comparison puts 5,490 of the entry row's rise and 316 of
the compile row's down to it.

## 2026-12-25 — gavel: a byte written as the character it stands for

Clay: "yeah you can build the byte characters." `','` is the int 44. #1889
ruled hex, binary and exponent numbers on 2026-10-13 and left the byte literal
open (#2638).

- **One ascii character in single quotes, or an escape**: `\n`, `\r`, `\t`,
  `\\` and `\'`. A brace takes no backslash, since nothing interpolates there.
- **It is an int token**, so nothing past the lexer knows how it was spelled:
  a pattern, a map key and an operand all read it as they read 44.
- **Six refusals, each with a golden.** `'hello'` is told to use double
  quotes, `'é'` that it is two bytes, and `''`, `'''`, an unknown escape and a
  literal nobody closed each have their own.
- **`'"'` opens no string and `'#'` no comment.** Six scans walk a line's
  bytes tracking quotes, for text blocks, lists that span lines and what a
  shipped module must keep, and an interpolation counts its braces. All of
  them step over a byte literal with one function, `past_apostrophe`.
- **The shipped library is written this way.** lib/json matches `'{'` where it
  matched 123, with a comment above it that said which number was which. The
  comments went. `47 < c and c < 58` is now `c >= '0' and c <= '9'`.

The book's json chapter quotes that library, so its panels and their prose
moved with it. `book_quotes` and `book_panels` read kanso with a pattern for
strings, and both learned the byte first: `'"'` in `string_end` hid the next
line from the first of them. The editor grammar and the playground's
highlighter paint it.

CI counts the shipped library at its new spelling. `compile_instructions`
fell to 26,757,547 (-100,785), `library_instructions` to 75,614,339
(-248,056), `entry_instructions` to 142,622,965 (-485,329) and
`browser_compile_instructions` to 426,941,693 (-562,284).
`interp_instructions` rose to 715,470,334 (+228,276). The interpreter runs the
same int patterns it ran before, and this branch isolates no cause for the
rise. Three memory rows rose by one each: `compile_allocs` to 14,349,
`compile_peak_bytes` to 644,305 and `interp_allocs` to 1,067,432.

## 2026-12-25 — the literal check asks about print and nothing else a builtin takes

#2637 gave a call to a builtin its own check on what the arguments are, and the
older check on literals went on carrying the alias map, the shadowing test and
the demand table it had used for the same job. The one call left to it is
`print` of a literal, which it now names. Every message for `print 5`,
`print 1.5` and `print [1]` is as it was, and the map is still built for the
checks that run after inference.

## 2026-12-25 — two writes in place that changed what somebody else held

Native printed `<value>` for the items of a list, and exited clean, when one
loop handed the list to a second loop that grew it (#2643). A loop that grows
its own list by `push` rewinds the arena on every lap and stages nothing. That
is sound while the list's header lies in the arena below the loop's mark,
because a list older than the mark takes its new storage outside the arena. An
outer loop that has staged moves what it carries into its carry pair, which is
malloc'd, and `k_outlives_beat` answers no for a header there. The list's next
buffer was cut from the lap, and the rewind gave it back.

An entry to such a loop now passes the list or map through `k_home`, which
copies a header from outside the arena into it before the mark is taken. The
items stay where they are. A header already in the arena is handed back after
two compares when it lies in the newest block.

The bug was found by running random programs from #2640's branch on the stress
runtime, which rewinds at every lap and overwrites what it frees. Five of four
thousand printed something else. No program in the corpus had a loop that
grows a list inside a loop that had staged it.
`a_value_an_outer_loop_moved_is_grown_by_an_inner_one` has a list, which printed
wrong on an ordinary build, and a map, which crashed under the stress sweep.

**A function kept in a name wrote into what it captured** (#2644).

    work = (n -> push xs n)
    a = work 1
    b = work 2

`a` and `b` were both `[5 1 2]` for an `xs` of `[5]`, on both engines. The walk
that chooses which writes go in place skips a function written inside another
expression, since nobody can say how often it will run. It looked for one among
an expression's children, so a function that is the whole of a binding, or a
body's last line, was where the walk started and was read like any other code.
The walks now stop at a function wherever it stands.

Both engines ask one analysis which writes go in place, so where it is wrong
they are wrong together, and every differential test passes. With
`KANSO_COPY_WRITES` set the interpreter copies at every write, which is what a
write means. `tests/a_write_in_place_is_a_copy_nobody_sees.rs` writes random
programs of functions, lists, maps and strings and has them print what the
copying interpreter prints. With the old walk 16 of its 480 functions are
wrong. With the new one 32,000 functions agree, and so do 34,093 programs from a
second generator whose answers were worked out in another language.

The nightly ratchet of 2026-12-25 found two rows that no longer proved
anything, and both are repaired here. "A shared name read as the import" stayed
green when its guard was removed, because a function and an import's function
of the same name no longer share a group. The guard still has work: an arm
that only forwards to a builtin made the checker hold the whole group to what
the builtin takes.
`tests/golden/micro/a_wrapper_beside_another_arm_is_no_wrapper.kso` has such a
group, and the row is named for it. "One engine wording a failure the other
does not" stayed green because the checker now refuses a float written as a map
key, so neither engine reached its own wording. The probe takes the key from a
function it was handed.

No allocation counter moved. A call that enters a loop growing its own list or
map has one more call before it, to `k_home`, and every binary carries that
function. The rows that rose:

- `work_runbench` 1,032,317,407, `work_runbench_dev` 2,942,300,948,
  `work_oneshot` 8,732,354, `work_basket` 17,521,621, `work_escapebench`
  40,160,460, `work_digestbench` 2,596,627, `work_jsonbench` 547,291,001
- `emitted_other_calls` 21,014, `emitted_other_lines` 166,380, `text`
  5,663,966
- `emit_instructions` 5,575,720, `codegen_instructions_dev` 80,843,211
- `browser_compile_instructions` 427,618,922, `browser_compile_peak_bytes`
  896,291, `browser_run_instructions` 95,940,671

## 2026-12-25 — gavel: a line that does i/o runs where it stands

Clay asked whether the language needs `.>` and the box if it is not built on
monads. The answer in the sitting was no, and he ruled: "if you say you do it
then do it" (#2574). `<int>effect`, `effect x`, `bind`, `.>`, `--plan` and
bare lines running side by side are gone. Each old spelling is refused with
the new one.

- **Lines that do i/o run in the order written.** A line that only computes
  stays lazy and has no order. Nothing is annotated: a function does i/o when
  something it calls does, or when it is handed work that does. Arguments
  that do i/o run left to right.
- **`()` is a value.** It is what a call with nothing to say answers. `fn now ()`
  takes it and `now ()` passes it, so a function of nothing is a function. It
  still renders as `<done>`, and retiring that name is a change of its own.
- **Two places have no moment, and i/o in them is refused**, kind `io`. A
  constant is worked out once, when something first reads it, and the message
  gives the function to write. `list/map` and its kin run an item when
  somebody reads it, and the message names `list/each`, which walks the whole
  list at once and answers what each call gave. The entry's own names, `play`
  and a `test_` constant are run by something, so they may do i/o.
- **Side by side is a call.** `fiber/together` takes functions of `()`, runs
  each on a fiber and answers their answers in the order of the list. Bare
  lines threw those answers away. `fiber/beside work rest` is for a loop that
  never ends, where a list of answers would grow for as long as a server ran.
- **`_ = f x`** runs `f x` and says that nobody reads its answer. Of
  something that only computes it is refused, and so is any line above the
  last that computes a value and drops it.
- **Lines under `if` are a body**, and `else` stands alone at the `if`'s
  indent. An `if` with no `else` does its work and answers `()`, so it cannot
  name a value.
- **A test beside an entry is lent the names it reads and no others.** One
  that reads a name the entry does i/o for is told to test the function.
- **At the prompt a line that does i/o runs once** and is not kept as `it1`,
  which would do it again at every line after.

One pass, `src/order.rs`, does all of it before the check. It learns which
calls do i/o by a fixpoint over the call graph, then writes each such line
into the bind the back ends already ran, so the three engines did not change.
A function handed work that does i/o is compiled as a copy for the calls that
hand it, and a pure `list/fold` costs what it cost. The pass learns and writes
in two walks which have to agree on what every call was handed, and an
assertion in the second walk fails when they do not.

Eight mistakes in it were found by programs and not by reading. Work handed to
a function that had itself been handed back was dropped in silence. A group
taking two different counts, held as one value, got a copy for one of them. A
test beside an entry was refused for a name it never read. The prompt refused
every line of i/o as a constant. A derived table with the name of the function
that derives it was read as both at once, and a job in it never ran. A library
that runs a table of functions its caller passes in was refused the line that
runs them, since on its own it cannot know that they do i/o. A line above the
last is now let off when it may run something handed to its function, however
many calls away, and `length table` is refused as before. A constant that holds
a function, `pick = held[1]`, was looked up as a function of no arguments when
it was called with some, so in a library the line `pick print 2` lost whatever
came before its last print.

That last one was silent on every engine, because all of them run what the pass
wrote and none of them disagrees. `tests/work_handed_by_every_route_runs.rs`
looks for the whole family: it writes 3,012 programs that each hand a function
its work by a different route (a local, a constant, a list, a map, a record, an
arm, a partial, a fold, and every pair of them) and checks the lines they print.
230 are refused, since a list or a map may hold nothing at the place asked; the
others print what they should. Three routes deep, which `KANSO_ROUTES=3` runs, it
is 14,952 programs and the same answer.

It found a second bug, which main has too. A binding whose value a function
hands back without reading was still waiting to be worked out when its answer
was called, and both engines stopped with "`<fn>` is not callable". They work it
out there now, in the arm a call takes when the value is no closure of the right
count.

The eighth came from programs written at random.
`tests/random_programs_print_in_order.rs` writes functions that call each other
with loops, branches, returns, lambdas and functions kept in records, lists and
tables, and works out what each program prints with an evaluator of its own.
`_ = f n` in a function whose caller handed it something that does no i/o was
refused by both engines when it ran, as a pattern a binding cannot have. Such a
line is now a name nobody asks for, so it is checked and never worked out. A
line whose argument does i/o, `add (say 1) "x"`, had a gap beside it: the call
around the i/o was dropped before the checker saw it. It is kept for the checker
now, and `_ =` in front of it is accepted as the bare line is. With both fixed,
30,000 programs on the interpreter and 1,500 on the native engine print what the
evaluator says. CI runs 1,000 and 120 of them.

A ratchet row caught what no golden had. "An inner map put back at another key"
stayed green on this branch, because the map it breaks was no longer written in
place. The lines below one that does i/o are compiled as a function the program
did not write, and the analysis that decides which writes may go in place stops
at a function. A helper that grows a list in a record allocates 1 MB for 20,000
steps, and it allocated 9 GB when a `print` stood above the call. `order::line`
now says which functions are only the lines below another, and the analysis
reads through those: they run once, where they stand.

A loop that does i/o on every step and grows a list had a second copy to lose,
and had it when the same loop was written with `.>`. The chain that runs such a
loop staged its state for every quarter megabyte of garbage, whatever the last
stage had copied, and a list copied to fit makes more than that when it next
grows. It now waits for four times what the last stage copied. A loop of 20,000
such steps goes from 7.1 GB to 26 MB.

The cost goldens then showed deepbench at 245,531,872 instructions, where main
has it near 188 million: it grows short lists a line at a time. Two things made
the rise. A loop that calls itself below a line had been given a beat, because
the walk that looks for self-calls reads through the line, and the call returns
before the next step runs, so the beat was a push and a pop round nothing. And
the first buffer such a list takes from malloc held 256 slots, 4 KB for a list
of eight. A self-call below a line no longer makes a loop, and a short list
takes 32 slots. deepbench allocates 108 MB where it allocated 292 MB.

Longer lists in the same shape were still quadratic, and no counter said so.
The chain measures what it carries before it stages it, and it counted a list's
or a map's malloc'd storage as bytes to copy, which the stage leaves where they
are for a list. Past 256 KB the chain took the value for too large to stage,
moved its mark up, and measured again at the next step. The map is now left
where it stands as the list was, neither is counted, and a value that is
rebuilt large at every step is measured once for every four times its size that
goes by. `survive_slots` counts these walks now. These are instructions, and the
column before has the first two repairs in it.

| steps | before | after |
|---|---|---|
| a list of 20,000 | 1,133,676,455 | 9,651,676 |
| a map of 20,000 | 5,325,778,268 | 26,572,010 |
| five maps in a map, 100,000 | 16,709,689,631 | 262,672,638 |

The last of those hid a memory bug. A chain that moved its mark up left what it
had staged in the carry pair, which is below no mark, and the next chain at that
depth freed the pair and then read it. The mark now moves by the pop that a
chain ends with, which brings the value back into the arena.
`tests/golden/mem/a_value_too_large_to_stage_leaves_the_carry.kso` read freed
storage before it, and crashed once the beat above was gone. The stress runtime moves the mark up at 1 KB
rather than 256, so small programs reach it, and 474 random programs on it agree
with the interpreter.

Writing in place below a line rests on the lines running once. `play` is a
constant, a constant is worked out once and kept, and what `play` answers is
the work itself, so an entry that ran it twice found the first run's list
already grown the second time. A constant that answers work is now worked out
again each time it is read (`tests/work_run_twice_starts_over.rs`).

Four thousand random programs that build lists, maps, records and strings in
such loops were run on the stress runtime, which rewinds at every lap and
overwrites what it frees. Five printed something else. The cause is on main as
well and is fixed there (#2643). With both fixes, 4,031 more agree with the
interpreter. `tests/a_write_in_place_is_a_copy_nobody_sees.rs` now writes
functions that print between and inside their writes and runs each file's
`play` twice, and 40,000 functions agree with the interpreter that copies.

`tests/a_line_above_costs_only_itself.rs` runs every program of the memory
corpus with a `print` above it and asks that it take two blocks more, and six
programs are named with what they take instead. With the analysis stopping at
functions again, fifteen fail.
`tests/golden/mem/a_value_grown_below_a_line_grows_in_place.kso` pins the
loops, and
`tests/golden/micro/a_value_held_across_a_line_keeps_what_it_held.kso` pins the
values something else still holds.

The effects differential runs 29 combinations of i/o in arguments, branches,
lambdas and loops on both engines, and none differs.

What `play` answers was copied into permanent storage when it was first read.
It is not kept now and so is not copied, and nearly every program of the
allocation vein evacuates a little less. Eight of the vein's programs were
rewritten: a line that used to hold a pipe is now several lines, or a function
handed to `fiber/together`, which allocates a fiber and a list for the answers.
The run program makes 55,000 fewer allocations than it did before the analysis
read through a line, because as many pushes now grow a list where it stands.
Its bytes rose with that, since a list that grows doubles what it holds, and
fell below main's when a short list's first buffer shrank. A list older
than the lap it grows in takes its storage from malloc, which is where the
`perm` and `bytes_malloc` rows come from. The counts that rose:

- `basket_alloc_bytes` 6,175,857,
  `basket_allocs` 27,251,
  `basket_bytes_malloc` 34;
- `escape_alloc_bytes` 41,926,832,
  `escape_allocs` 68,
  `escape_bytes_malloc` 60;
- `pend_allocs` 806,571,
  `pend_beat_iters` 100,
  `pend_buf_reuse` 504,
  `pend_bytes_malloc` 2,
  `pend_evac_allocs` 3,603,
  `pend_perm_live_bytes` 4,112,
  `pend_perm_peak_bytes` 4,112,
  `pend_survive_slots` 97,616;
- `run_bytes_malloc` 18,752,
  `run_perm_live_bytes` 49,329,
  `run_perm_peak_bytes` 1,888,593,
  `run_push_mut_slow` 1,708,537,
  `run_survive_slots` 6,169;
- `a_callback_lets_go_of_the_lazy_binding_it_read_evac_allocs` 99,
  `a_callback_lets_go_of_the_lazy_binding_it_read_evac_bytes` 3,888,
  `a_callback_lets_go_of_the_lazy_binding_it_read_held_peak_bytes` 73,968,
  `a_callback_lets_go_of_the_lazy_binding_it_read_sh_buf` 576;
- `a_carried_list_frees_its_buffer_alloc_bytes` 52,496,
  `a_carried_list_frees_its_buffer_allocs` 26,
  `a_carried_list_frees_its_buffer_bytes_malloc` 12;
- `a_carried_value_written_into_an_older_node_bytes_malloc` 3,
  `a_carried_value_written_into_an_older_node_perm_live_bytes` 8,208,
  `a_carried_value_written_into_an_older_node_perm_peak_bytes` 8,208,
  `a_carried_value_written_into_an_older_node_survive_slots` 4,226,
  `a_carried_value_written_into_an_older_node_ten_frees` 0;
- `a_decoded_key_is_not_sized_by_a_walk_chain_finds` 6,567;
- `a_digest_hashed_again_round_a_loop_alloc_bytes` 3,184,016,
  `a_digest_hashed_again_round_a_loop_allocs` 36,662,
  `a_digest_hashed_again_round_a_loop_bytes_malloc` 2;
- `a_list_held_in_a_record_grows_where_it_stands_alloc_bytes` 1,258,912,
  `a_list_held_in_a_record_grows_where_it_stands_allocs` 72,
  `a_list_held_in_a_record_grows_where_it_stands_bytes_malloc` 19;
- `a_list_in_a_record_grows_from_an_if_arm_alloc_bytes` 1,045,472,
  `a_list_in_a_record_grows_from_an_if_arm_allocs` 14,
  `a_list_in_a_record_grows_from_an_if_arm_bytes_malloc` 9;
- `a_list_in_a_record_grows_under_a_guard_alloc_bytes` 1,045,472,
  `a_list_in_a_record_grows_under_a_guard_allocs` 14,
  `a_list_in_a_record_grows_under_a_guard_bytes_malloc` 9;
- `a_list_written_in_place_is_not_copied_alloc_bytes` 127,872,
  `a_list_written_in_place_is_not_copied_allocs` 11,
  `a_list_written_in_place_is_not_copied_bytes_malloc` 6;
- `a_long_chain_answers_survival_from_its_index_chain_finds` 95,588;
- `a_long_chain_in_a_fiber_reclaims_as_it_goes_alloc_bytes` 3,205,332,
  `a_long_chain_in_a_fiber_reclaims_as_it_goes_allocs` 80,136,
  `a_long_chain_in_a_fiber_reclaims_as_it_goes_bytes_freed` 0,
  `a_long_chain_in_a_fiber_reclaims_as_it_goes_evac_bytes` 2,992,
  `a_long_chain_in_a_fiber_reclaims_as_it_goes_sh_buf` 1,024,
  `a_long_chain_in_a_fiber_reclaims_as_it_goes_sh_rec` 224,
  `a_long_chain_in_a_fiber_reclaims_as_it_goes_survive_slots` 66;
- `a_long_list_renders_in_one_pass_alloc_bytes` 248,800,
  `a_long_list_renders_in_one_pass_allocs` 2,019,
  `a_long_list_renders_in_one_pass_bytes_malloc` 6;
- `a_loop_near_a_blocks_end_stages_by_what_it_wrote_chain_finds` 0;
- `a_loop_that_only_grows_its_list_takes_no_rewind_alloc_bytes` 8,375,504,
  `a_loop_that_only_grows_its_list_takes_no_rewind_allocs` 46,
  `a_loop_that_only_grows_its_list_takes_no_rewind_bytes_malloc` 40;
- `a_password_stretched_three_hundred_times_alloc_bytes` 1,527,504,
  `a_password_stretched_three_hundred_times_allocs` 33,962,
  `a_password_stretched_three_hundred_times_bytes_malloc` 2;
- `a_pushed_call_keeps_the_sweep_alloc_bytes` 7,785,680,
  `a_pushed_call_keeps_the_sweep_allocs` 2,402,
  `a_pushed_call_keeps_the_sweep_bytes_malloc` 1,800;
- `a_reader_waits_on_its_socket_alloc_bytes` 5,200,
  `a_reader_waits_on_its_socket_allocs` 129,
  `a_reader_waits_on_its_socket_sh_buf` 496,
  `a_reader_waits_on_its_socket_sh_rec` 368;
- `a_repaired_node_below_the_mark_holds_tenure_allocs` 34,829,
  `a_repaired_node_below_the_mark_holds_tenure_bytes_malloc` 3,
  `a_repaired_node_below_the_mark_holds_tenure_evac_allocs` 4,041,
  `a_repaired_node_below_the_mark_holds_tenure_evac_bytes` 174,656,
  `a_repaired_node_below_the_mark_holds_tenure_perm_live_bytes` 8,208,
  `a_repaired_node_below_the_mark_holds_tenure_perm_peak_bytes` 8,208,
  `a_repaired_node_below_the_mark_holds_tenure_survive_slots` 3,920;
- `a_server_loop_holds_what_one_request_holds_evac_allocs` 598,
  `a_server_loop_holds_what_one_request_holds_evac_bytes` 21,344,
  `a_server_loop_holds_what_one_request_holds_sh_buf` 1,026,944;
- `a_set_in_a_record_admits_without_copying_alloc_bytes` 371,168,
  `a_set_in_a_record_admits_without_copying_allocs` 34,
  `a_set_in_a_record_admits_without_copying_bytes_malloc` 14;
- `a_settled_node_is_walked_once_by_a_loop_carry_dedup` 0,
  `a_settled_node_is_walked_once_by_a_loop_survive_slots` 1,903;
- `an_accumulator_regrows_where_it_is_alloc_bytes` 587,632,
  `an_accumulator_regrows_where_it_is_allocs` 103,
  `an_accumulator_regrows_where_it_is_bytes_malloc` 80;
- `an_inner_beat_opens_its_tenure_in_the_block_outside_carry_dedup` 305,
  `an_inner_beat_opens_its_tenure_in_the_block_outside_survive_slots` 35,600,
  `an_inner_beat_opens_its_tenure_in_the_block_outside_ten_frees` 1,
  `an_inner_beat_opens_its_tenure_in_the_block_outside_ten_handups` 2;
- `contained_crashes_leave_nothing_behind_alloc_bytes` 4,593,648,
  `contained_crashes_leave_nothing_behind_allocs` 64,751,
  `contained_crashes_leave_nothing_behind_bytes_malloc` 800;
- `early_exit_alloc_bytes` 62,752,
  `early_exit_allocs` 18,
  `early_exit_bytes_malloc` 5;
- `effect_push_shape_push_mut_slow` 9;
- `fold_push_shape_alloc_bytes` 215,520,
  `fold_push_shape_allocs` 18,
  `fold_push_shape_bytes_malloc` 6;
- `fused_map_shape_alloc_bytes` 215,520,
  `fused_map_shape_allocs` 18,
  `fused_map_shape_bytes_malloc` 6;
- `fused_reducer_alloc_bytes` 29,488,
  `fused_reducer_allocs` 8,
  `fused_reducer_bytes_malloc` 4;
- `fused_select_shape_alloc_bytes` 215,552,
  `fused_select_shape_allocs` 19,
  `fused_select_shape_bytes_malloc` 6;
- `fused_tally_alloc_bytes` 44,928,
  `fused_tally_allocs` 70,
  `fused_tally_bytes_malloc` 3;
- `piped_reducer_alloc_bytes` 29,488,
  `piped_reducer_allocs` 8,
  `piped_reducer_bytes_malloc` 4;
- `skip_shape_alloc_bytes` 128,160,
  `skip_shape_allocs` 14,
  `skip_shape_bytes_malloc` 6;
- `sort_shape_alloc_bytes` 207,008,
  `sort_shape_allocs` 1,639,
  `sort_shape_bytes_malloc` 3;
- `take_shape_alloc_bytes` 215,680,
  `take_shape_allocs` 21,
  `take_shape_bytes_malloc` 6;
- `tally_shape_alloc_bytes` 139,984,
  `tally_shape_allocs` 22,
  `tally_shape_bytes_malloc` 6;
- `three_storage_regimes_share_one_append_alloc_bytes` 114,322,
  `three_storage_regimes_share_one_append_allocs` 1,042;
- `tie_cycle_carry_dedup` 0;
- `work_ahead_forces_inside_a_group_alloc_bytes` 3,680,
  `work_ahead_forces_inside_a_group_allocs` 91,
  `work_ahead_forces_inside_a_group_beat_iters` 1,000,
  `work_ahead_forces_inside_a_group_sh_buf` 528,
  `work_ahead_forces_inside_a_group_sh_rec` 224;
- `work_ahead_leaves_an_extending_builtin_alloc_bytes` 960,
  `work_ahead_leaves_an_extending_builtin_bytes_malloc` 1,
  `work_ahead_leaves_an_extending_builtin_perm_live_bytes` 528,
  `work_ahead_leaves_an_extending_builtin_perm_peak_bytes` 528,
  `work_ahead_leaves_an_extending_builtin_push_mut_slow` 1;
- `work_ahead_lifts_a_parking_lambda_alloc_bytes` 608,
  `work_ahead_lifts_a_parking_lambda_allocs` 17,
  `work_ahead_lifts_a_parking_lambda_spare_peak_bytes` 1,048,576.

`a_callback_lets_go_of_the_lazy_binding_it_read_allocs` fell to 64,009 from
68,011 and `a_server_loop_holds_what_one_request_holds_allocs` to 320,083 from
336,089.

A copy that reads the same as the function it was taken from is folded back
into it. senro's notebook writes 2,611 copies and keeps 119. Before the
folding its check took 17.7 seconds in this container and it now takes about
6.5, against 5.5 on main, so an app that keeps functions in maps beside
strings pays for the pass. `handed` in `bench/compile_golden_modules.txt`
counts the folding: 77 visits, and 116 with it taken out.

A library is put in order to be checked and handed on as it was written,
because whether its calls do i/o depends on the program it goes into. The
first version checked a copy of the whole program. The pass now sets aside
the declarations it rewrites and puts them back, and it rewrites only those
that do i/o or call a copy, so what the front end holds on the compile corpus
is a little under what it held before the change.

Naming answers line after line made the emitter write exponentially much.
What follows a step is written as the function that runs when the step's i/o
is over, and in line for a value that is there already, and both writings met
the next step, so a chain of n steps wrote its last one 2 to the n times.
senro's `migrated` spec names twelve answers in a row and became a gigabyte
of ir. Each function is now written once, and a step that always does i/o has
no in-line copy at all. `stepped` in the same golden counts it: 42 functions,
and 2,068 with the memory of what was written taken out. The same steps piped
on main, up to eleven deep, come out linear.

The stress sweep then found a wrong answer that main gives too (#2646). A
stage copies what a loop carries into a pair of buffers, and the pop brings the
answer back out. The pop stopped at any arena node whose own slots survive, so
it found a carried value under `[acc]` and passed over one under `[[acc]]`,
and the next loop at that depth wrote over it. Three such loops in a row
printed `[[[[2 3 4]]] [[[2 3 4]]] [[[1 2 3]]]]` for three lists of `[1 2 3]`.
A map older than the loop, given `[acc]` on the last lap, lost it the same way.
Since 2026-10-10 a pop after a skipped lap walks the whole value for this same
reason. A pop now also walks through every node above its mark, which are the
only ones made since the stage, and asks of an older node whether its slots
survive that mark. When nothing was made since the stage it does neither. Three
`survive_slots` rows fell with it and no allocation counter moved. The micro
goldens are `a_result_built_on_the_last_lap` and
`a_map_written_on_the_last_lap`. A generator of loops that end in nested lists,
maps and records, run under the stress runtime, found 1,280 of 1,280 agreeing
with the interpreter, where 17 of 92 did not before. The latch that made a pop
walk deep after an in-place write now changes nothing any of those programs
prints, and #2647 asks for its removal.

A chain of i/o lines ends the same way. The sweep had never reached one,
because a stress build kept the ordinary quarter megabyte before a chain stops
staging. It is a kilobyte there now.

What it costs and what it saves, as CI counts it. The front end does less than
before, for all that it has one more pass: `compile_instructions` fell to
26,443,971 from 26,757,327, `entry_instructions` to 141,993,236 from
142,622,713, `library_instructions` to 73,589,640 from 75,613,743,
`compile_allocs` to 13,680 from 14,349 and `compile_peak_bytes` to 636,205
from 644,305. The corpora and the library were
rewritten in the same change, so none of that is the pass alone.

`work_runbench` fell to 1,019,385,357 from 1,032,317,407, and its allocations
by 247,739. `work_widebench` fell to 26,964,399 from 27,952,120, the browser's
`browser_run_instructions` to 90,157,564 from 95,940,671, and `text`, the
fourteen binaries added up, to 5,661,092 from 5,663,966.

These rose. `work_deepbench` landed on 199,241,865 from 188,492,664. It builds
lists of eight a line at a time, and each now grows in one buffer from malloc
where it was copied at every push; the copies were cheap at eight and are not
at a thousand. `work_pendbench` landed on 151,721,414 from 144,282,800, because
clang no longer copies `render/to_string` into the lambda that calls it 800,000
times. The function reads the same as on main and only the caller around it
changed, so that is the inliner's choice. `interp_instructions` landed on
719,560,699 and `interp_allocs` on 1,099,745, and the browser on
`browser_compile_instructions` 433,740,064, `browser_compile_peak_bytes`
897,016 and `browser_run_peak_bytes` 1,638,400, one wasm page more. The arm
that works out a function still waiting to be read adds seven lines to each
module that calls one: `module_lines` 4,350, `module_calls` 497 and
`module_branches` 200, and with them `emit_instructions` 5,599,678,
`codegen_instructions_dev` 81,339,347 and `codegen_instructions_release`
282,209,498. The decoder's own `emitted_lines` is 13,313, two more, and
`emitted_other_defines` 2,502. `work_encodebench` is 2,372,147,816 and
`work_escapebench` 40,172,923, both by less than 14,000.

## 2026-12-25 — gavel: no platforms

Roc splits a program from the platform it runs on, and a platform is what lets
a kanso script run inside a host program. Clay: "oh yeah the platforms thing
seems incredibly stupid." Kanso has one runtime, and it is not proposed again.

## 2026-12-25 — gavel: a foreign key that breaks the convention says legacy

Clay, on senro's associations (#2497): a relationship may be called something
other than its table, and a column that breaks the naming convention may be
named too, but "the option to specify that should have the word legacy ...
legacy_foreign_key or something painful like that". senro 0.14.0 has both, in
a model's `associations`. `models/through "taggings"` reads posts by tag
through a joining table. `models/legacy_foreign_key name column parent` names
the row such a column holds, and a build stops when a column breaks the
convention and nothing says so.
