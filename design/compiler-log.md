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

## 2026-12-25 — a loop's answer leaves the carry however deep it was built

The stress sweep on #2640 found a wrong answer that main gives too (#2646). A
stage copies what a loop carries into a pair of buffers, and the pop brings the
answer back out. The pop stopped at any arena node whose own slots survive, so
it found a carried value under `[acc]` and passed over one under `[[acc]]`,
and the next loop at that depth wrote over it. Three such loops in a row
printed `[[[[2 3 4]]] [[[2 3 4]]] [[[1 2 3]]]]` for three lists of `[1 2 3]`.
A map older than the loop, given `[acc]` on the last lap, lost it the same way.
It takes a last lap that leaves a quarter megabyte.

Since 2026-10-10 a pop after a skipped lap walks the whole value for this same
reason. A pop now also walks through every node above its mark, which are the
only ones made since the stage, and asks of an older node whether its slots
survive that mark. When nothing was made since the stage it does neither. Three
`survive_slots` rows fell with it and no allocation counter moved. The
micro goldens are `a_result_built_on_the_last_lap` and
`a_map_written_on_the_last_lap`. A generator of loops that end in nested lists,
maps and records, run under the stress runtime, found 1,280 of 1,280 agreeing
with the interpreter, where 17 of 92 did not before.

The latch that made a pop walk deep after an in-place write changes nothing any
of those programs prints, and #2647 asks for its removal. Its ratchet row
guards the older map now.

The walk costs code in every binary and a little work at each pop. `text` rose
to 5,668,894, 352 bytes in each of the fourteen. `work_pendbench` rose to
144,341,836, which is 59,036 more, and `work_runbench` to 1,032,321,854. These
rose by less than 5,000 instructions each: `work_runbench_dev` 2,942,305,735,
`work_deepbench` 188,494,139, `work_encodebench` 2,372,134,326,
`work_widebench` 27,952,246, `work_digestbench` 2,596,704, `work_readbench`
4,434,179, `work_scanbench` 124,472, `work_indexbench` 1,739,077,
`work_jsonbench` 547,291,021, `work_basket` 17,521,622, `work_escapebench`
40,160,461 and `browser_run_instructions` 95,940,750. Welfare falls by less
than a hundredth, which is what the right answer costs.

## 2026-12-26 — a lazy answer is read again only while it is there

A lazy binding worked out inside a loop keeps its answer in storage the loop's
next rewind takes back, and marks it at risk. The next read asked whether the
answer's address was in the live arena. After a rewind the loop hands the same
addresses out again, so the address was live and held whatever the lap had
written there. A string worked out before a loop's first rewind was read as a
list on the second lap, and the program stopped with "ran out of stack"
(#2649). Main did it in an ordinary build.

A cell now records the beat its answer sits in and the count of laps when it
was made. That beat's rewind counts a lap, and so does the rewind of any beat
outside it, and the read compares the two. A beat that holds no such answer
rewinds as it did, since the note rides in the word the rewind already tests. A
stage that would move an at-risk answer out of the arena forgets it instead,
because no read trusted an answer kept there.

Two neighbours of the same fault went with it. An answer that came from another
cell can sit in the storage of a loop further out than the innermost, and it
was kept for good after asking about the innermost alone. `text/join` wrote each
lazy string it worked out back into its list, and where that list sat two
levels inside a value older than the loop, no later rewind found the string.
The join now reads through the cell and leaves the list as it was.

The micro goldens are `a_lazy_answer_read_again_after_a_rewind`,
`a_lazy_answer_from_a_loop_further_out` and
`a_join_leaves_a_lazy_string_in_its_list`, with a ratchet row for each part.
A generator of nested loops over lists of lazy strings, run under the stress
runtime, printed what the interpreter prints for 1,024 programs of 1,024. The
runtime before this got 28 of 246 wrong.

## 2026-12-26 — the latch over a write in place is gone

A pop once stopped at any node whose own slots survived, so a carried value
written in place one level further down was left behind. The seven writes that
could do that noted when they stored a pointer into a live carry pair, and
after the first such write every pop walked its whole result. A lap that went
by without a stage set a second flag for the same reason.

Since #2646 a pop walks through every node made since the last stage and asks
an older one about its slots against the mark. That covers what both flags
were for. A write in place gives an older node a carried value only as a slot
of its own, because a list or map two holders could see is copied first. Both
flags, the box around the live pairs and the note at each write are removed
(#2647). 923 random programs of loops, lists held in maps and lazy strings
agree with the interpreter under the stress runtime with all of it gone, and
so does the program the latch was written for,
`tests/golden/mem/a_carried_value_written_into_an_older_node.kso`.

A walk that goes into every node asks none of them about its slots, and one
that may stop has to ask. So three rows rose: `pend_survive_slots` 78,012,
`run_survive_slots` 5,015 and
`a_settled_node_is_walked_once_by_a_loop_survive_slots` 1,739. The gate also
counts a fall in shared nodes met twice as worse, and a shorter walk meets
fewer: `a_carried_value_written_into_an_older_node_carry_dedup` 589 and
`a_node_repaired_by_an_inner_pop_outlives_the_outer_stage_carry_dedup` 0.

Together with the lazy answers in the entry above, CI counts the change as a
saving. `work_pendbench` fell to 140,189,041 from 144,341,836, which more than
returns what #2648 added, and `work_runbench` to 1,026,050,239 from
1,032,321,854. `browser_run_instructions` fell to 95,729,766 and
`browser_run_peak_bytes` to 1,507,328, one wasm page. Every binary carries the
count of laps, so `text` rose to 5,676,547 and `codegen_instructions_release`
to 281,296,226. `work_widebench` landed on 27,964,622 and `work_escapebench` on
40,160,472, the first up by 12,376 and the second by 11.

## 2026-12-26 — a cell two names hold is not one holder

`kanso run --interp` answered `["a2" "b2" "x2" "x1"]` where the native build and
a run with `KANSO_COPY_WRITES=1` answer `["a2" "b2" "x1"]` (#2651). A loop
handed one late value to two of its parameters, and pushed onto one of them.
Before a write the interpreter counts who holds the list. Both names held the
same lazy cell, and the cell held the list, so the count saw the cell and the
argument and took the write in place. The other name read the push through the
cell.

A builtin's first argument that came out of a cell with another holder now keeps
a second handle until the builtin is done, which makes the count say so.
`tests/golden/micro/a_lazy_answer_two_names_hold.kso` pushes onto a list, puts
into a map and appends to bytes this way, and `cell_shared` in the ratchet takes
the handle out.

The fuzzer that found it nests loops over lazy strings, lists, maps and records.
One program in 657 went wrong before the fix. The same 657 and 653 more agree
after it. `tests/a_write_in_place_is_a_copy_nobody_sees.rs` compares random
programs with a run that copies every write, and never handed one value to two
parameters, so it could not have found this. It does now.

Holding the handle for every builtin call cost `interp_instructions` 1,824,228.
A shared cell has a path of its own now, and the row reads 715,361,183, down
51,622. `entry_instructions` reads 142,622,520, down 193.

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

Two rows went with `.>`. One broke a partial that a pipe feeds and the other a
sleep that is built and never run, and no program can write either: the steps
of a body are the only thing left that waits for an answer, and a line runs
where it stands. The second's fixture, `work_ahead_leaves_a_chain_never_run`,
went with it. A third row stayed green because its fixture had lost the line of
i/o that made it one, and has it back.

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
  `pend_survive_slots` 98,012;
- `run_bytes_malloc` 18,752,
  `run_perm_live_bytes` 49,329,
  `run_perm_peak_bytes` 1,888,593,
  `run_push_mut_slow` 1,708,537,
  `run_survive_slots` 6,265;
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
  `a_settled_node_is_walked_once_by_a_loop_survive_slots` 1,959;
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

The stress sweep also found a loop's answer left in the carry, which main had
too and which has its own entry above (#2646). A chain of i/o lines ends the
same way, and the sweep had never reached one, because a stress build kept the
ordinary quarter megabyte before a chain stops staging. It is a kilobyte there
now.

What it costs and what it saves, as CI counts it. The front end does less than
before, for all that it has one more pass: `compile_instructions` fell to
26,443,971 from 26,757,327, `entry_instructions` to 141,993,043 from
142,622,520, `library_instructions` to 73,589,640 from 75,613,743,
`compile_allocs` to 13,680 from 14,349 and `compile_peak_bytes` to 636,205
from 644,305. The corpora and the library were
rewritten in the same change, so none of that is the pass alone.

`work_runbench` fell to 1,014,793,759 from 1,026,050,239, and its allocations
by 247,739. `work_widebench` fell to 26,976,783 from 27,964,622, the browser's
`browser_run_instructions` to 90,112,961 from 95,729,766, and `text`, the
fourteen binaries added up, to 5,668,356 from 5,676,547.

These rose. `work_deepbench` landed on 199,631,173 from 187,590,297. It builds
lists of eight a line at a time, and each now grows in one buffer from malloc
where it was copied at every push; the copies were cheap at eight and are not
at a thousand. `work_pendbench` landed on 147,627,635 from 140,189,041, because
clang no longer copies `render/to_string` into the lambda that calls it 800,000
times. The function reads the same as on main and only the caller around it
changed, so that is the inliner's choice. `interp_instructions` landed on
719,521,083 and `interp_allocs` on 1,099,745, and the browser on
`browser_compile_instructions` 433,740,064, `browser_compile_peak_bytes`
897,016 and `browser_run_peak_bytes` 1,638,400, two wasm pages more. The arm
that works out a function still waiting to be read adds seven lines to each
module that calls one: `module_lines` 4,350, `module_calls` 497 and
`module_branches` 200, and with them `emit_instructions` 5,599,678,
`codegen_instructions_dev` 81,326,709 and `codegen_instructions_release`
282,167,642. The decoder's own `emitted_lines` is 13,313, two more, and
`emitted_other_defines` 2,502. `work_encodebench` is 2,372,146,163 and
`work_escapebench` 40,172,933, both by less than 14,000.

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

## 2026-12-25 — a held name stands wherever an argument does

`&run` names a function partly applied and `a & b` is the bitwise operator.
After any value kanso read `&` as the operator, so `list/map [1 2] &run` and
`[&run &run]` were refused with advice to add a space, which writes a bitwise
operation on a list (#2641). The two were already apart in canonical form: the
operator has a space on both sides and the sigil hugs its name. The lexer now
gives the sigil a token of its own, `Held`, where a space or a bracket comes
before it and a name straight after. `x&y` and `x& y` are refused as before,
and `x &y`, which was refused for its spacing, calls `x`.

The issue says `(&run)` works as an argument. Parentheses around one name
group nothing, so it was refused too, and a bare held name could only be passed
through a binding.

Letting one through found a mistake in the pass that turns
`list/to_list (list/map xs f)` into one walk. It writes a call of `f` itself,
and `&run x` holds `x` where `run x` calls. The list came back full of
functions. The pass calls the name now.
`tests/golden/micro/a_held_call_stands_anywhere.kso` holds a sigil in a list, in
a map and as an argument to each of the functions that pass rewrites.

## 2026-12-25 — an early return may answer an `if`

`return (if a b c) if d` was refused because its parentheses group nothing, and
without them the line was told to parenthesize its inner `if` (#2642). An `if`
could only be returned early through a name. The parentheses are what tells the
two apart, so a `return` line now takes them around an `if`, in its answer and
in its condition, and the bare form is still refused.
`tests/golden/micro/a_return_answers_an_if.kso` holds both. The random programs
that check the order of i/o found it, and return an `if` early now.
They also write functions that answer functions, constants that hold them, and
two functions that call each other. 20,000 such programs print in order.

The sigil's token and the form a `return` takes cost the front end a few
thousand instructions on the corpora CI counts. `entry_instructions` lands on
141,999,888, 6,845 more; `library_instructions` on 73,595,932, 6,292 more; and
`browser_compile_instructions` on 433,748,019, 7,955 more.
`compile_instructions` falls by 269 to 26,443,702.

## 2026-12-26 — a line that does IO hands its answer straight to the lines below

`Expr::App` has carried `piped` since a program could write `a .> f` with
anything for `f`. Taking `.>` out left one source for it, `order::bound`, and
the head there is always a lambda of one parameter: the lines below the line
(#2653). The arms that answered for a piped name, a piped partial or further
arguments were in seven files and none of them could run. They are gone, and
`ast.rs` says what `piped` means.

Both engines also wrapped that lambda in a second function whose whole body was
a call to it, because the head might once have been a name. The lambda is now
the step itself.

A node of its own was considered for the shape. An IO line and an applied
lambda are read alike on purpose by most of the passes, so a second node would
have each of them write that reading twice.

The interpreter built that second function for every IO line it ran, copying
the call it held. `interp_instructions` falls by 4.2% to 689,541,122 and
`interp_allocs` by 12.9% to 957,723. The compile rows fall too:
`compile_instructions` lands on 26,411,252, `emit_instructions` on 5,596,963,
`entry_instructions` on 141,856,004, `library_instructions` on 73,517,331 and
`browser_compile_instructions` on 433,606,975, each a fall of under 0.2%. No
native allocation counter moves.

## 2026-12-26 — a derivation leaves out a body that runs in another program

Clay on #2392 and #2433: "you might as well fix these now."

A senro provider is one function with two halves. The page calls
`item/short 3`, which a derivation writes, and the server runs
`item/short viewer db meals`. Both programs compile `item.kso`, so the page's
entry had to derive the models and import the migrations for a body it never
runs (#2392).

`derive/leave_out origin arity` says that the body runs in another program. The
arms that take that many parameters are set aside before anything reads their
names, with the private functions only they reach, and a call that reaches one
is refused by the pass that refuses a page's call to a socket
(`src/target.rs`). One arm that calls itself stands where they were, so the
call still finds a function and the refusal can name the way there.

**What the committee weighed.** The other design was a build for a page that
skips whatever the page does not reach. It needs no new word, and a misspelled
name in a function nothing calls yet would pass it. It would also have
`kanso check browser.kso` refuse what `kanso build browser.kso --wasm` accepts.
The derivation knows exactly which bodies are the server's, so it says so, and
everything else is checked as before: a private function anything else uses, and
one nothing uses. The book's rule that a derivation cannot remove what an
author wrote now says that it cannot edit it.

A helper is left out only when it is private. A public function belongs to
whoever imports the module, so a derivation has to name it.

senro's `data/asking` uses this, and `examples/pantry/browser.kso` drops
`models` and `./migrations`. The page's module goes from 218,920 bytes to
205,088. The November reading on the issue was a 33,806-byte difference, on senro
907cd59 and kanso 78cd49bb. What accounts for the smaller one today was not
measured.

The compiler page said section 320 where it meant 321 in eight retired notes,
and seven sections that show `.>` or `text/slice!` had no note (#2657). Both are
corrected.

## 2026-12-26 — two checks that outlived the IO box, and a type inside a type

The nightly ratchet went red on two shards after `<T>effect` and `.>` left the
language. Each row broke something to prove a test would notice, and neither
could any more.

One row ran `a_qualified_yield_inside_an_effect_type`, a test deleted with the
effect type it was about. What it guards is still there: `map[string
decimal/decimal]` holds a qualified name inside a shape, and an import named
only there has to count as used. The row runs the micro corpus now, where
`a_type_inside_a_shape` is refused when the check is broken.

The other broke the work-ahead pass's walk over the sides of a group of effect
lines. A body's lines no longer make a group. Only `fiber/beside` does, and
its two sides are plain calls, so a side can never begin with a sleep. The walk
could not find anything, and it is gone with its row. The mem corpus reads the
same without it.

Writing the first fixture turned up two mistakes in annotations that hold other
types. `map[string []int]` was refused for its spacing, and with the space the
message asked for it was refused as a slice written backwards. `map[string
map[string decimal/decimal]]` was told `no type is called map[string`. Both
nest either way round now.

The two changes of this branch, this one and the derivation above it, move the
compile rows together. `compile_instructions` lands on 26,419,143,
`entry_instructions` on 142,047,000, `library_instructions` on 73,533,343 and
`browser_compile_instructions` on 433,676,453, each a rise of 0.13% or less.
Profiled on this container, the entry compile's rise is 190,708 instructions.
About 93,000 of them are in hash tables growing, and 19,760 are the spacing
check asking whether a bracket begins a type. That check first asked the longer
question before the shorter one; the order was turned round, which took the
entry row from 142,096,622 to where it is. `compile_allocs`,
`emit_instructions` and `interp_allocs` fall.

## 2026-12-26 — a function handed out keeps the types its calls give it

Naming a function without calling it used to give each of its parameters every
type, since a value can be called with anything (#2433). A decoder a library
handed to a list reader then had a position that might be a float, and its
record went to the heap for every caller, the direct ones too. The way out was
to write `p:int`, and nothing told the author so.

The reading on the issue in early December was that field sets would have to be kept
per construction site, which is a large analysis. Most hand-outs need much
less. `list/map xs f` names `f` as an argument of a group the program declares,
so inference now records which functions each parameter may hold, and a call
through the parameter is a call of each of them with those arguments. A
function that goes anywhere else, into a list, a record, an answer, a builtin
or a call nobody can name, takes anything as before.

The decoder with no annotation reads 512 bytes of records where it read 3,200,
and makes 15 allocations where it made 57. That is what the annotated one
reads, so the fixture that pinned the slow reading is gone and the other lost
its `:int`. `framed` in runbench lost its `:int` as well.

A random-program comparison of native code with the interpreter was built first
and found two wrong answers that main already gives (#2660). Both need a
function that answers a binding nobody read, which hands back an unforced cell.

- A read off a list was taken to hold no cell unless a constant mentioned
  itself, so `length xs[i]` could be refused for being handed a string. A
  program that binds anything lazily now reads its lists as able to hold one.
- A call through a value reaches a group by its wrapper, which did not force
  what the arms look at, as a direct call does. The group chose by the cell's
  own tag, and `f (made 5)` answered `other` past an `int` arm. The wrapper
  forces those positions, in the programs that can make a cell.

Of 10,001 generated programs the compiler refused 233, and the engines agreed on
the other 9,768. Main's compiler disagrees with the interpreter on 11 of an
earlier 301.

What it costs is compile work, and what it buys is `work_runbench`, down
6,374,324, with its dev build down 13,268,890. `compile_instructions` lands on
26,513,532, `entry_instructions` on 142,552,731, `library_instructions` on
73,786,133, `browser_compile_instructions` on 433,835,554 and
`emit_instructions` on 5,603,909, each a rise of 0.36% or less. On this
container the entry compile rises 473,360: 417,372 of it in inference's own two
functions, which ask at every name whether it holds a function, and 37,162 in
giving up on the ones that cannot be followed. `emitted_other_calls` is 21,042,
46 more: calls that force a cell, where a wrapper's arms look at a position and
where a list's element is used. `work_pendbench` is 147,627,935, 300 more, for
one of the second kind. `interp_allocs` is 957,723, 16 more, since an interpreted run infers
its program first.

## 2026-12-26 — the library has a reference page, written from its own comments

The book's appendix B teaches the everyday names with worked examples, and
nothing on the site listed the rest: 23 modules, 251 public names, about 130 of
them with no comment in the source either (#2658).

`scripts/library_page` reads `lib/` and writes `docs/library.html`: each module
with the comment its file opens with, and each public name with its parameters
or fields and the comment above it. The site's build runs it, so the page is
not committed and there is no second copy to correct. A public name with no
comment, or a module with no opening one, is reported by name and the build
stops. Every name has one now. Comments that spoke to whoever maintains a
function moved down to the part they explain, and what stands above the
function says what a caller needs.

The compiler embeds the library's text and lexes a module on every compile that
imports it, so a longer comment is a cost to every build. `build.rs` now writes
the embedded copy with each comment line cut to its `#`. Checking a two-line
program that imports `std/list` takes 7,813,531 instructions that way and
7,892,871 with the comments left in, and the binary is 61,440 bytes smaller.
The `#` keeps every line at the number a diagnostic names. It also writes the
table the loader reads and the list of shipped modules, from the directories
under `lib/`. Both were kept by hand, with a test to hold them level, and that
test is gone.

The three routes through `kanso check` fall by 27,875, 227,691 and 220,979
instructions, and the tab's compile by 111,714. `compile_allocs` is 13,669 and
`interp_allocs` is 957,728, 3 and 5 more. Built over main's library text the
first reads 13,666 again, so the longer files are what it counts.
`browser_compile_peak_bytes` is 896,990, 2 more.

## 2026-12-26 — the binaries kanso run keeps hold to a gibibyte

`kanso run` keeps the binary of each program it compiles in the temp directory,
so an unchanged one runs again with no clang. Nothing ever removed one. A day
of generated programs left about 106,000 of them, some 30 GB, and filled the
disk (#2663). A compile now adds up what is there and removes the binaries used
longest ago until the rest fit in a gibibyte, which is about two thousand
programs. A warm run looks at none of it.

## 2026-12-26 — gavel: a list's rows carry a key (#2664)

Clay: "it probably does make sense to add a feature to specify the ordering
key for list items. that's not a YAGNI violation." "it's about optimizing
re-rendering." "it's like how react efficiently does list rendering because
you give each item a key."

This is the keyed list matching that senro's `design/live-views.md` had
recorded for later since #2418. A template writes `li key=e.id`, and kata
writes it as `data-key`. senro's page script matches a keyed child by its key,
an element with an id by that, and everything else by its place, as it did
before.

`spec/browser/keyed` draws twenty rows both ways and counts the changes each
update asks of the browser. It was written first, and before the change the
keyed list cost more than the other, since a key was only one more attribute
to rewrite.

| the list changes | by place | by key |
|---|---|---|
| one added at the top | 41 | 1 |
| the first removed | 39 | 1 |
| the last moved to the top | 40 | 2 |
| two exchanged | 4 | 4 |
| reversed | 40 | 38 |

A move is two changes, out of one place and into another. The rows left alone
are the longest run whose old places already rise, so a row dragged from the
top to the end is the one that moves. A script that walks the list once and
puts each row where it belongs would move the nineteen others.

A row's state goes with it. Before, a counter clicked in the second row and
the text half typed there stayed in second place when a row was added above,
so both landed on another record. `moveBefore` keeps the focus where the
browser has it. `insertBefore` drops it, so the script gives it back, and the
spec runs once with `moveBefore` deleted. CI's Chromium is version 141, whose
`moveBefore` keeps the focus and drops the selected text. Version 159 keeps
both. The script puts the selection back itself in either case.

The spec found a second fault, with no key in it. A row that a visit had
brought in lost its first clicks at the next refresh, because the script never
recorded the state the server had sent for it. That is fixed for every row.

The scaffold, the sign-in views and the examples write keys. This is senro
0.15.3.

## 2026-12-26 — gavel: docs carry no note on what was removed (#2666)

Clay: "there's no point having a retired note on anything. people can find
that in the git history if they want to. the point of documentation is to talk
about how things actually work."

The compiler page had 25 notes dated "retired", each saying that the record
below it stays as written. The records described the i/o box, `.>`, `err`,
`rescue`, the `!` readers and `--plan` to a reader who has none of them.

Eighteen sections had nothing left that was true and are deleted: 17, 22, 23,
27, 28, 32, 41 to 43, 71, 85, 156, 177, 182, 187, 189, 246 and 262. The other
sections keep their numbers, so the page now has gaps. Sections 26, 216, 247,
279, 305, 312 and 321 say how the thing works today. Single sentences
elsewhere that described a removed part as current are corrected or gone,
among them the one on what `os/run` answers for a command that never ran.
Appendix A no longer tells the story of `any`.

`prose_check` fails a page with a badge that dates a removal, and a ratchet row
puts one back to watch it fail. CLAUDE.md states the rule, and asks the pull
request that removes a part of the language to fix the pages with it.

About thirty more passages explained a rule of the language by what it used to
be: slices, minus signs, `play`, modules reached two ways, sockets, bytes. They
state the rule. The passages about the compiler's own workings are #2668.

Reading them turned up two examples on the page that no longer compile. The one
with two nodes naming each other read through a map, which may answer `none`,
and it holds the nodes in constants now. The one that gives `money` a rendering
had fallen behind `examples/custom_render.kso`, and `book_panels` reads the
compiler page now, so that panel follows the file.

No compiler source changed, so no counter moved.

## 2026-12-26 — the compiler page's test diary goes (#2668)

The second instalment of #2668. Some fifty passages about the compiler's own
workings now say what it does, with the measurement that chose it where there is
one. Two passages stated things that stopped being true: that native code
refuses an integer past the machine word, and that the front end's instruction
count is held per chip.

Many sections told how a gate, a golden or a measurement was found wrong and
repaired. These are gone: 24, 25, 72, 73, 77, 78, 79, 88, 92, 98, 100, 107,
109, 111, 112, 118, 119, 121 and 123. These say in a few paragraphs what the
thing they are about does: 30, 34, 37, 40, 45, 64, 69, 70, 74, 75, 108 and 160.
The searches behind all of them are in this log.

Sections 33, 58, 113, 114 and 115 were five sittings with one question, which
library loops may carry a value across a rewind. Two of them said a directory
called `lib` changed the answer, which stopped being true on 2026-10-10. Section
58 now gives the rule and the four alternatives that were measured and declined.

No compiler source changed, so no counter moved.

## 2026-12-26 — gavel: shirabe deploys on green

Clay, asked for the go-ahead to merge a shirabe pull request, which deploys the
site: "no you do not need my go-ahead to deploy you just deploy". CLAUDE.md
carries the rule beside the one for merging. No code changed.

## 2026-12-26 — the compiler page says how the compiler works (#2668)

The last instalment of #2668. Every section of docs/compiler.html now says what
the compiler does and why, with the measurement that supports it, and the
declined ideas keep a short entry each. The page goes from 720 KB to 381 KB. Its
history is in this log and in git.

Reading the old text against the compiler found places where the page was wrong:

- Section 6 said a tie allocates into an arena of its own and is freed by one
  count. It does not: its nodes are ordinary arena values and the beat's rewind
  takes them.
- Section 7 said a value that names itself is banned. A constant may name
  itself, as section 14 says.
- Section 8 said the lexer copies its names. A name of up to twenty-two bytes
  is stored in the node.
- Section 58 said a carrying loop copies at every lap. It waits for a quarter
  megabyte of garbage.
- Section 9 said a native build refuses an integer past the machine word.

Sections 212 and 297 had the same id, `reach`, and described the same pass, so
a link to one opened the other. Section 297 keeps the text. A new spec refuses
two sections with one id, and it fails on the page as it was.

No compiler source changed, so no counter moved.

## 2026-12-27 — a template of one piece is a string of its own (#2673)

`"{x}"` answered `x` itself when `x` was a string, the same header. The
linearity analysis takes every template for a string nothing else holds, so a
loop handed `"{x}"` as the string it grows was licensed to join onto it. When
`x` had been built by joining, it had room, and the join wrote into it: a
native build printed the caller's `x` with the loop's pieces on its end. The
interpreter copies a string another name shares and was right.

A caller outside the loop converts the seed it hands in, which copies it, so
the wrong answer needed the loop to hand `"{x}"` to itself, directly or through
a helper that answers it.

A template of one piece now copies the piece when it is a builder, which is the
only string with room. A string with none is copied by the first join, as
before. The renderer asks in its string case, so an int never pays, and a piece
that goes through the `render/to_string` arms is asked by an inlined test of
four instructions. A call in its place cost `pendbench` 6.4 million, 4.3%.
The micro golden prints both shapes and failed on native before the fix.

## 2026-12-26 — a loop written as two functions gives back its laps (#2670)

A loop that grows a list or a map of numbers in place rewinds the arena at each
lap, because the list came in below the mark, its growth is outside the arena
and a number holds no pointer. The rule was applied to a function calling
itself. Two functions tail-calling each other round the same loop were refused,
as growth in a carried slot, and kept every lap's temporaries. The cluster
analysis now reads the same licence round the cycle: a list or map slot crosses
when every edge feeds it in-place pushes or puts of numbers onto the caller's
own such slot, and an entry moves the header into the arena as it does for a
single function.

A loop of 200,000 laps that puts through a helper held 95 arena blocks and
holds 2. Growing a list of strings still keeps its laps, in one function or
several.

A cluster that allocates nothing except its own list has nothing to give back.
Rewinding one ran 32% more instructions, 57.1 to 75.4 million on three million
pushes, so those stay unbracketed.

The same licence did not see a parameter with a type. `push xs (length s + i)`
rewound when the counter was written `i` and did not when it was written
`i:int`, because the analysis looked for the untyped pattern. `Pattern::bound`
answers the name for both, and beat.rs asks it everywhere it read a parameter's
name.

Three mem goldens pin the counts, a unit test pins the typed counter, and a
micro golden runs nine such loops on every engine. The stress sweep, which
rewinds at every lap, finds nothing. No runtime benchmark has a loop of this
shape, so no cost golden moved.

## 2026-12-27 — a read that is finished before a write costs no copy (#2672)

A loop that grows a string with `"{s}..."` joins in place and is linear. Three
ordinary ways of writing the same loop copied the whole string at every lap.
Bytes allocated over 10,000 laps, before and after:

- the parameter says its type, `s:string`: 100,280,112 to 69,310
- the guard asks for the length, `return s if length s >= n`: 100,280,112 to
  69,310
- a separator is chosen first, `sep = if (s == "") "" ","`: 250,134,640 to
  462,691

A record went the same way and further. A loop carrying `st:state` and pushing
onto `st.out` allocated 1,664,948,496 bytes where the loop without the type
allocated 521,168, and the two now match.

The analysis in linear.rs looked for the untyped pattern wherever it asked for
a parameter's name, and now asks `Pattern::bound`. In a condition, a comparison
and a `length` count as reads that let the value go, because they answer a bool
and an int. A name bound above a join counts as finished when the join renders
it, as an operand of a `put` already did. The licence for a join asks the same
question the licence for a push asks. A folder may bind names before its last
line and may answer a new value on one arm.

What still copies: a name bound to the string, a list holding it, a lambda
reading it, and a read after the join. A micro golden prints those four.

The check was a generator of random loops and folds that grow a string, a list
or a map, with aliases, reads, types, helpers and early returns, run native and
interpreted against the interpreter told to copy at every write. It ran 7,048
programs on this branch with no difference. Run against main it finds #2673 in
one program out of 377, and none of the
differences it found on this branch survived that fix.

A string that is now joined in place lives in a buffer from malloc, with room
to grow, where each lap's copy used to come from the arena. That is where these
rows rose:

- the run corpus: `run_bytes_malloc` 19,056, with fewer allocations and 1.5%
  fewer string bytes scanned
- short pads built and thrown away:
  `a_loop_near_a_blocks_end_stages_by_what_it_wrote_alloc_bytes` 45,414,880,
  `a_loop_near_a_blocks_end_stages_by_what_it_wrote_bytes_malloc` 16,000 and
  `a_loop_near_a_blocks_end_stages_by_what_it_wrote_held_peak_bytes` 8,356,000.
  The arena peak fell from 14,680,064 to 9,437,184 and the program runs 1.3%
  fewer instructions
- one wide pad: `a_wide_padding_doubles_its_fill_alloc_bytes` 255,099,
  `a_wide_padding_doubles_its_fill_bytes_malloc` 7 and
  `a_wide_padding_doubles_its_fill_held_peak_bytes` 131,113. The spare
  megabyte is gone, and so is the one freed cohort,
  `a_wide_padding_doubles_its_fill_cohort_frees` 0. It runs 24% fewer
  instructions
- one decimal printed: `a_column_of_decimals_summed_alloc_bytes` 256,291,
  `a_column_of_decimals_summed_allocs` 4,008,
  `a_column_of_decimals_summed_bytes_malloc` 1,
  `a_column_of_decimals_summed_held_peak_bytes` 43,
  `a_column_of_decimals_summed_sh_str` 80,
  `a_column_of_decimals_summed_str_scans` 2 and
  `a_column_of_decimals_summed_str_scan_bytes` 7

The book's word counter pads ten lines, so its counts rose by the ten
buffers: 13,268, 8,522 and 1,046 allocations.

## 2026-12-27 — a string in a record's field is given room before the loop (#2676)

A loop that carries a record and grows the string in one of its fields copied
the string at every lap. `go (state "{st.out}{i}" st.n) (i - 1)` was licensed
to join in place and joined nothing in place, because the string never had
room. A caller of a loop that grows a string parameter converts the string to a
buffer with room before the first lap. A string inside a record was not a
parameter, so nobody converted it. The first join made the buffer on the lap,
and the end of the lap copied it out without its room.

The compiler now lists the fields a loop joins onto, for each parameter whose
record holds one, and the call that enters such a loop gives the field its
room. A loop inside that loop finds the room already there.

A read of the field was also counted more strictly than a read of a name. The
field is now counted by the walk that counts names, so a separator chosen by
reading it, or a guard on its length, is finished before the join. One
difference is kept: a binding that reads a field may run late, so it is
finished only where the join itself forces it.

Bytes allocated over 10,000 laps, before and after:

- the plain join: 400,462,054 to 458,855
- with a separator chosen by reading the field: 250,725,792 to 1,102,819
- with a guard on the field's length: 100,920,240 to 709,502

A map in a record gains from the second half. A machine that reads an address
and then writes one, `run (machine (put m.memory m.pc (n + seen)) next)`,
copied its map at every step, 2,323,568 bytes over 2,000 steps, and allocates
130,880. `a_map_overwritten_each_lap_is_copied_without_its_dead_entries` was
that program and existed to watch a map being copied. It now reads the map
beside the write, so it still copies and its counts are as they were. The
program it held is a golden of its own.

A generator of random loops over a record that holds a string, a list or a map
ran 5,727 programs native and interpreted against the interpreter told to copy
at every write, with no difference.

Three ratchet mutations patched lines these changes rewrote and were repaired,
and two new ones take away the two halves above.

The first build of this work cost a compile in the browser 6.3 million
instructions, 1.5%. Most of it was one search: for every parameter of every
function, does the function hand it on to a string-growing loop? Only a
function that names such a loop can, so only those are now asked. A parameter
typed as a number is no longer asked about either. On the interpreter's corpus
the whole analysis runs 40.5 million instructions where main's runs 41.6
million.

What CI measured for the three changes together, against main. The run corpus
runs 1,005,852,240 instructions, 0.25% fewer, and 2,912,233,389 on the dev
tier. A compile in the browser is 432,395,571, 0.3% fewer, the emitter
5,538,410, 1.2% fewer, and the interpreter's corpus 688,365,492, 0.2% fewer.
Welfare goes from 95.57 to 95.58. These rows rose:

- `work_pendbench` 149,227,935, 1.1%, and `work_encodebench` 2,372,146,414:
  the test for a one-piece template that may need a copy (#2673).
  `work_oneshot` 8,713,636 rose by 1,106 instructions
- emitted text, for the new declarations and that test: `emitted_lines`
  13,317, `emitted_other_lines` 166,226, `emitted_other_calls` 21,054,
  `emitted_other_branches` 16,177, `emitted_other_defines` 2,506, `lines`
  1,503, `module_lines` 6,267, `module_calls` 777, `module_branches` 301,
  `module_defines` 197, `text` 5,681,211 and `codegen_instructions_dev`
  81,341,034
- `browser_run_instructions` 89,980,662 and `browser_compile_peak_bytes`
  897,278, both under 0.1%, and `interp_peak_bytes` 1,509,103
- by 50 instructions or fewer: `compile_instructions` 26,485,707,
  `entry_instructions` 142,325,070 and `library_instructions` 73,565,178
- `run_buf_reuse` 3,456, one fewer

## 2026-12-27 — a function named like an imported type is the program's own (#2679)

`std/list` declares types named `step`, `capped`, `sorted` and about fifteen
more, and an import puts each within reach under its short name. A program that
imports it and declares its own `capped` called its own function, on both
engines, because each of them asked whether the program declared one before
building a record. Inference asked too. The ownership analysis, the record
reuse and the check of a field read did not, and took the call for a record
just built.

A record just built is held by nobody, so a list the function handed back was
written into while its owner still had it. `push (capped xs 1) 9` followed by
`push (capped xs 1) 8` printed `[1 2 3 9 8]` for both answers and for `xs`. The
field check refused a good program: "`step` has no field `out`". The fuzzer for
folds found it, by naming a folder `step`.

The import's type now loses the short name when the program has a function
under it, in the pass beside the one that settles the opposite case, a type of
the program's against an import's function. The three places that asked for
themselves no longer need to, and the question is out of them. A place that
names a type, `fn kind _:capped`, still means the import's: the pass writes
those out in full first, as `list/capped`.

Asking every function's name against the import's type names is what it
costs. CI read `compile_instructions` at 26,497,552, `entry_instructions` at
142,398,508, `library_instructions` at 73,627,922, `compile_allocs` at 13,674,
`interp_instructions` at 688,366,079 and `browser_compile_instructions` at
432,520,207. The first build looked each name up in a hash set and rose four
times as much on `compile_instructions`; the 256-bit filter inference keeps
for the same question answers nearly every name without a hash. The floor
drops by what is left, under the rule for making the language work as
specified.

## 2026-12-27 — a name a module shares with its import (#2681)

A module may declare a function under a name one of its imports exports. The
two sets of arms form one group, the module's first, and a bare call reaches
whichever arm takes what it is given. Two things were wrong with that group.

**Native code ran the import's function.** This is a counted loop, named
`group_by` beside `import "std/list"`:

```
fn group_by acc 0
  acc

fn group_by acc i
  group_by (push acc i) (i - 1)
```

`group_by [] 3` printed `{}` compiled and `[3 2 1]` interpreted. A group with
an arm for a literal compiles to a switch, and the switch sent everything else
to the last arm that takes anything, which was std/list's. The import's arm
could never have been reached, because the module's takes the same arguments
and is asked first. The loader now drops such an arm. When the import has no
other, the module's function has the name to itself.

**Both engines wrote into lists still held.** The group's arms are copies,
under a spelling no source can write, and the ownership analysis left every
copy out. It asked who calls the module's function and who calls the import's,
found no calls to either, and took every write in both as safe:

```
a = added start 9
b = added start 8
```

Both were `[1 9 8]`, and so was `start`, on both engines, whether the arm the
calls reached was the module's or the import's. The analysis now reasons from
a copy whenever some call names it. What it grants is keyed by source
position, which the copies share, so a write is in place only where every copy
proves it.

`tests/shared_names.rs` pins the second on both engines, and
`micro/a_function_named_like_an_imported_function_is_the_programs` the first.
`mem/a_name_shared_with_an_import_still_grows_in_place` pins that a loop under
a shared name, all of whose callers hand their list over, still pushes in
place.

Two fuzzers cover it. One renames a function, a type or a local in the micro
corpus to a name its imports export, and compares the answer with the
original's: 2,500 renames found the first fault, and 1,646 comparable ones now
agree. The other takes the generated loop programs of #2675 and gives every
function an arm of its name in another module, or moves the functions there
and leaves the arm behind. The old compiler got 8 of 37 wrong, and the new one
none of 1,753.

### What the name of a function decided (#2683)

CI's browser differential found the next one. A loop of two functions, one
named `tally` beside `import "std/list"`, ran out of stack in the tab. Four
places in native code or ahead of it decided by the name of a function:

- A loop whose functions call each other takes back its memory each lap. A
  function with a shared name could not, and was taken out of the loop, and
  its partner was left in. The partner then read as a loop of its own that the
  first one enters, and an entry is a plain call, so each lap took a frame. A
  loop is now kept or left out whole.
- A call into the library returns to its caller, so that a death inside the
  library can name the line it was called from. A call counted as one when the
  first function of that name was the library's, so `std/list`'s `tally xs`
  made the program's `tally i m n` a call into the library. It now takes the
  name and the number of arguments, and every arm has to be the library's.
- `random` and `sleep` built the builtin's description, whatever the program
  declared. `fn random n` in a play file printed `<io>`, with no import at all.
- Each call of `debug/see` is handed its line. A program's own `see` was handed
  one too, and the library's ran in its place, on both engines.

Two sweeps looked for more. One writes the same two-function loop of a million
laps under each name the library exports, taking one, two and three arguments,
as a play file and as a module. The other declares a function under each
builtin's name and calls it seven ways, on both engines and both routes, and
compares it with the same function under a name nothing else has. The cases
above are all they found.

`micro/a_loop_through_a_shared_name_keeps_one_frame`,
`micro/a_function_named_see_beside_std_debug` and two files in
`tests/golden/play` pin them.

The loader's older pass for a function named like an imported type did nothing
once #2679 dropped those types earlier, so it is gone, with the ratchet row it
had left blind.

### What it costs

No runtime counter moved. The compiler and the interpreter each do a little
more, and CI read:

- `library_instructions` 73,781,887, up 0.21%
- `entry_instructions` 142,522,754, up 0.09%
- `emit_instructions` 5,539,544, up 0.02%
- `compile_instructions` 26,498,366, up 814 instructions
- `interp_instructions` 689,047,519, up 0.10%
- `interp_allocs` 956,036, up 588
- `interp_peak_bytes` 1,513,967, up 0.32%
- `browser_compile_instructions` 433,069,367, up 0.13%

In the tab, `browser_run_instructions` fell 0.21% to 89,788,022 and
`browser_compile_peak_bytes` fell 0.26% to 894,953.

The browser rows run on wasmi, and wasmi 1.1.0 panicked while translating this
branch's `kanso.wasm`: "failed to create cmp+branch fallback instruction". A
branch further than a 16-bit offset reaches needs a long form, and that version
had none for a branch on a bitwise and. The rows run on wasmi 2.0.6 now. The
count comes from counters written into the module, so wasmi's version is not
part of it, and main's `kanso.wasm` reads its golden to the instruction on both.

Welfare fell by less than 0.01, and the floor moved with it: a program that
runs the function it names is what the language promises.

## 2026-12-27 — the inference pass in its parts

`src/infer.rs` was 4,015 lines, and five things in it were separate already.
They are files of their own now, under `src/infer/`:

- `set.rs`, the set of kinds a value may be, and the bounds on an int
- `facts.rs`, what a condition proves about the expression below it, and what a
  loop's callers prove about its parameters
- `numbers.rs`, that a number is not zero, is spelled out, or has a floor
- `notes.rs`, what the pass writes down for the checker to refuse
- `builtins.rs`, what each builtin takes and answers

The pass itself, 2,400 lines, stays where it was. No line of code changed. The
move puts functions in other places in the compiler's binary, which can move
the compile rows by a few instructions.

## 2026-12-27 — five more loops that copied each lap (#2677, #2678)

A loop that builds a string or a list writes into it where nothing else holds
it. Five ordinary ways to write one still copied the whole thing every lap.
Bytes allocated over 10,000 laps:

| the lap | before | after |
|---|---|---|
| `a = "{s}a"`, then `go "{a}{i}\n" (i - 1)` | 899,597,782 | 466,783 |
| `a = emit s "a"`, then `go (emit a i) (i - 1)` | 499,841,975 | 462,711 |
| `return go st (i - 1) if i % 3 == 0`, then a push onto `st.out` | 317,155,056 | 259,008 |
| `go (step st i) (i - 1)`, where `step` answers `st` on some laps | 317,155,056 | 259,008 |
| `list/fold xs (state "" 0) (st i -> state "{st.out}{i}" (st.n + 1))` | 52,007,056 | 1,289,477 |

The fold's row walks a list of 1,000, and the figure includes building that
list.

**Two joins in a lap.** Only a join onto a parameter was marked. A join onto a
local is marked too, now, when the local holds a string some marked join made
and nothing reads it afterwards. A group whose every arm answers such a string
passes that on to whoever calls it, which is the second row. A local bound to
any other string is left alone: `"{name}px"` over a short fresh `name` is
cheaper copied than given a buffer of its own.

**A record handed on whole by one path.** The count of who holds a value added
up the paths of a body. `return go st ...` hands `st` on once and the lines
below it read two of its fields, so `st` counted three. No call runs both, so
the count is now taken along the paths that lead to the write.

**A fold over a record.** A fold's folder runs once per element, on the value
the fold owns, and a fold over a string or a list already wrote into it. A
folder is now asked the same questions about a field of a record: that the seed
is held by nobody else, and that every answer of the folder is.

### A wrong write, found before it landed

A fold's lambda has no call the ownership walk can find. The first version of
this asked who calls it, found nobody, and took that as leave to write:

```
base = list/fold nums "" (acc n -> "{acc}[{n}]")
down = list/fold [6] base (acc n -> "{acc}-{n}")
"{base} {down}"
```

In a program that also imports `std/io`, this printed `[1][2][3]-6` twice. An existing golden,
`micro/a_fold_joins_onto_its_own_accumulator`, caught it. The fuzzers had not,
because none of them held a fold's string and started another fold from it. A
new one does, and got 9 of its first 40 programs wrong on that compiler. The
walk now refuses a function no call names whether it is an operator, a function
handed on as a value, or a fold's lambda.

### Asking only about the parameters something reads

The first build of this raised the interpreter's rows by 0.6%, because the
interpreter runs the same ownership walk when it starts. The walk was checking
every parameter of the program against each of its callers, for each field any
loop writes. Most of those answers are never read.

It now collects the parameters something asks about first. A written field read
off a parameter, an answer, a binding or a fold's seed asks about its fields. A
write into it, a join onto it, and a constructor that holds it or reads its
fields ask only whether every caller hands it over. A parameter handed on to
another is asked what that one is. On `bench/interp_corpus` the whole ownership
walk went from 45.1 million instructions to 29.3 million; it was 41.1 million
before this change.

The first version of that list left out the constructor that reads a
parameter's fields, which may build into its storage. 631 corpus programs and
570 generated ones compiled to the same code without it, and
`bench/runbench` allocated 28 more records, which its cost golden caught. A
mem golden holds that shape in 40 lines now. The final version compiles 1,258
programs, every benchmark and example among them, to the same code as the walk
that asks about everything.

A string in a record's field still copies each lap when a helper does the
joining, which is #2686.

### What it costs

The interpreter's rows are all lower than main's: `interp_instructions`
677,091,313, `interp_allocs` 931,891 and `interp_peak_bytes` 1,122,328, the
last down by a quarter. `browser_compile_instructions` fell 3.6% to
417,424,559.

- `emit_instructions` rose to 5,546,128, 0.12%.
- `work_runbench` rose to 1,006,252,020 and `work_runbench_dev` to
  2,912,833,386, 0.04% and 0.02%, and `text` by 16 bytes to 5,681,227. One
  constructor in the benchmark's virtual machine now asks whether it may build
  into the record it replaces. A loop carries that record from lap to lap, so
  the answer is no each time and the benchmark pays for the question.

Six mem goldens pin the byte counts, two micro goldens print what each shape
must leave alone, and each rule has a mutation watched red. The sixth guards an
older rule: a template keeps nothing it reads. The golden that used to guard it
no longer depends on it, because the string there is found to be alone by
another route now, and CI's ratchet reported the mutation blind.

A string grown under a map key, and one in a record inside a record, still copy
each lap.

## 2026-12-27 — one way to reach a statement's expression (#2685)

The weekly sweep found one thing to clean in the compiler and one in the
library. A statement is a binding or an expression, and both hold one
expression. The compiler wrote out the pattern that reaches it in 38 files,
and four of them had a helper of their own. `Stmt` has `expr` and `expr_mut`
now, which took out about 250 lines. `std/list` had a private function,
`join_parts`, that nothing called, and it is gone.

The compiler writes the same code for 60 programs, every benchmark and example
among them, once the library's line numbers are masked. Compiling takes a
little less work: `compile_instructions`, `entry_instructions`,
`library_instructions` and both codegen rows fell by less than 0.01% each.
`interp_instructions` rose by 646 to 677,091,959 and
`browser_compile_instructions` by 18,219 to 417,442,778. The rows count the
compiler's own instructions, and it is a differently built binary; nothing
isolates the rises further than that.

The rest of the sweep had nothing to file. No source file is past 3,000 lines,
every script and asset is named by something or is a page that redirects, and
every runtime function has a caller.

## 2026-12-27 — a native length that was wrong, and three more loops that copied (#2686, #2688, #2689)

**A native build answered the wrong length (#2688).**
`go "{acc}{i};{acc}" (i - 1)` joins onto `acc` and reads it a second time. The
join wrote the right text and the wrong character count: each part added its
count to the string's own header, so when the last part was that same string,
it added a count that already held the parts before it. Three laps built 14
characters and `length` said 28. `s[length s]` answered `none`, and any loop
that walks to the end would have walked past it. The count is written once now,
after every part is read.

The fuzzers for writes in place compared printed text, which was right all
along. They print each value's length beside it now, and a new one writes
joins that read their own string again. It finds the old runtime wrong in 29
of 188 programs. The nine together ran 3,274 programs on the fixed build with
none wrong.

**A string in a record's field, joined by a helper (#2686).**
`go (box (add b.out i) (b.n + 1)) (i - 1)`, where `add` is `"{s}{x}"`, copied
the string each lap though the same join written in the loop did not. A field
counts as written now when a function it is handed to writes that parameter,
and the call hands over the string as it is. The loop fell from 39,741,392
bytes to 199,304 at 4,000 laps, which is what the direct version costs. The
same join inside a fold's step fell from 2,050,112 to 133,565: the call there
was judged by the arm the lambda is written in, and is judged by the folder
the lambda belongs to now.

**A way out that reads the string twice (#2689).**
`return "{acc}|{acc}" if i < 1` above `go "{acc}{i};" (i - 1)` copied the
string each lap, 22,200,636 bytes at 3,000 laps. The uses around a join were
counted on every path through the arm, and the way out never reaches the join.
Only the paths that do are counted, and the loop allocates 186,852 bytes. This
is the change that exposed the wrong length: the way out joins in place too,
and reads its string again.

Asking whether every caller hands a parameter over skips the parameters the
first pass settled. That took the ownership walk over the interpreter's corpus
from 29.8 million instructions to 26.3 million, with the new questions
included.

**What it costs.** The interpreter's corpus runs in 674,034,907 instructions,
3.1 million fewer, and compiling in the browser takes 414,109,924, 3.3 million
fewer. The emitter asks the new questions too, and `emit_instructions` rose by
14,924 to 5,561,052. `browser_run_instructions` rose by 9,834 to 89,797,856.

The emitted code of the benchmarks is what it was, so what moved in them is
the runtime, where the join keeps its count beside it until the last part. `text` grew
by 32 bytes in each of the 14 benchmarks, to 5,681,675. `work_basket` landed on 17,424,434, the
largest rise at 0.17%. The rest are within 0.13%: `work_runbench` 1,006,318,594,
`work_runbench_dev` 2,912,912,282, `work_encodebench` 2,372,146,757,
`work_livebench` 921,419,281, `work_digestbench` 2,574,150 and `work_scanbench`
119,463. `codegen_instructions_dev` is 81,341,323 and
`codegen_instructions_release` 282,153,837, a few hundred instructions up each.

## 2026-12-27 — a string kept under a map key grows where it stands, and so does one two records down (#2678, #2691)

A loop that keeps text in a map and adds to it each lap copied the whole
string every time:

```
fn go m i:int
  return m if i < 1
  k = i % 2
  go (put m k "{text_at m[k]}{i};") (i - 1)
```

At 4,000 laps it allocated 19,984,368 bytes, and 198,904 now. The version that
names the old text first, `old = text_at m[k]`, allocates the same before and
after. A loop of 30,000 laps with three keys and some work of its own went from
494 MB resident to 53 MB.

**The proof is the one a list under a key already had.** #2645's analysis
knows when a map holds its elements alone and when an element read out of it
goes back at the same key. It took a write such as `push` as the way back. A
template that starts with the element counts now too, and the key may be a
literal. `put m "log" "{m["log"]}…"` was refused for lists as well, because
only names were compared.

**The join is the one a string builder already had.** The first join that finds
a string with no room makes a builder of it, with a header of its own, and
leaves the string it read alone. The map keeps the builder, so later laps find
it. A first version gave the room to the header the map held. That needed a
runtime function of its own, a separate header for every `"{s}"` in the program,
and a check that kept it off the literals in the source, and it saved 30,632
bytes on the loop above. It is gone, and the join under a key is found with no
change to the runtime or the emitter.

**Fuzzing.** The first generator ran 182 programs clean and contained none of
the joins it was written for, which showed only when bugs were planted and it
found none of them. The generators were rewritten against the emitted code
until the join was in a quarter to two fifths of their programs.

**A string two records down.** This loop allocated 40,016,496 bytes at 4,000
laps, and 455,496 now:

```kso
fn go st i:int
  return st if i < 1
  go (state (inner "{st.box.out}{i};" st.box.tag) (st.n + 1)) (i - 1)
```

The proof tracked the fields of a parameter one level down. It follows a path
now, `box.out`, up to three fields long. The string is alone when the record in
`box` is alone and holds its `out` alone, and a read of `st.box` counts as a
read of the string inside it. A helper that is handed `st.box` and joins there
is followed too: the same loop with the join in a helper went to 199,496 bytes.
Lists and maps two records down take the same path, and gained less, because a
`push` that copies nothing was already cheap: 670,288 bytes to 384,048, and to
128,112 through the helper.

Finding the join was half of it. A string joined inside a loop needs its room
made before the loop starts, since storage made in a lap is copied out at the
end of the lap. With the join alone the loop allocated twice what it did before,
79,828,248 bytes. `k_room_in_field` made room for a string one level down, given
a type and a position. It takes the names of the fields on the way down now, and
builds new records down to the string, so the caller's own record keeps what it
had.

**Two constructors took one record's storage (#2691).** The fuzzer written for
this found a wrong answer already on main, in 19 of its first 92 programs. A
constructor may build into the storage of a record that is finished with. In

```kso
go (state (inner "{st.box.out}|" st.box.tag) i) (i - 1)
```

every read of `st` is inside `inner`, and so inside `state`, and each was given
`st`'s storage. With both types two fields wide, `state` was written over the
`inner` it holds, and the native build stopped on a field it could not find. The
outer constructor takes the storage now, and the ones inside it allocate.

**The generated programs have records in them now (#2694).**
`tests/a_write_in_place_is_a_copy_nobody_sees.rs` compares generated programs
with an interpreter that copies at every write. Its functions held what they
wrote into in a parameter, so it could not have found #2691. A second test in
the file writes loops that hold a string, a list or a map up to three records
down or under a map key. It runs 480 loops in seven seconds. On the build
before this change it stops at its fourth file on #2691, and it finds both bugs
planted in the path analysis. A run of 12,000 loops was clean.

**Two checks that covered for each other.** The first version asked whether the
inner record was alone in two places. Breaking either one changed no program's
code, so neither could be shown to matter. One is gone, and breaking the other
changes an answer that a golden holds.

The build with all three changes ran 2,200 programs from thirteen generators,
and 884 aimed at records built from records, with none wrong. Of the 60
programs in `bench`, `scripts` and `examples`, the ones that join onto a
record's string enter the loop with one call where they had one for each type
with a field of that name. The rest compile to the code they had.

**Ask the cheap half first.** Whether a write may go into a name rests on two
facts: every caller hands the value over, and no other use of the name can still
hold it. The first is a lookup in a set and the second walks the whole body, and
the walk came first. The lookup goes first now. The pass that looks for an
element read out of a parameter walked each body once for every parameter, and
walks it once. `browser_compile_instructions` fell from 414,109,924 to
413,250,936 with the new questions included. The 60 programs and 215 generated
ones compile to the code they had.

**What it costs.** `emit_instructions` rose by 2,076 to 5,563,128, with
`codegen_instructions_dev` at 81,343,750 and `codegen_instructions_release` at
282,156,099, about 2,400 up each. An interpreted run is 592,031 instructions
cheaper and makes 451 more allocations, `interp_allocs` at 931,939. The first
version kept the old runtime function for one level and added another for deeper
ones, which put 848 bytes of `text` in every binary. The one function that
replaced both puts 64, for 5,682,555 in all. The benchmarks moved by a few
hundred instructions: `work_runbench` is 1,006,319,977, `work_runbench_dev`
2,912,913,115, `work_encodebench` 2,372,146,925 and `work_oneshot` 8,713,090.

## 2026-12-27 — the linearity analysis in its parts (#2693)

`src/linear.rs` had grown to 2,833 lines. What a record's fields hold is in
`src/linear/fields.rs` now, and what a map's values hold is in
`src/linear/elements.rs`. Each is a block of `Analysis` methods and the helpers
only they use, and `linear.rs` is down to 1,823 lines. No line changed but the
imports, the visibility of what the parent calls and what `rustfmt` wrapped.
Thirteen mutation scripts patch the files their lines moved to.

## 2026-12-28 — a list kept under a key in a record grows where it stands (#2695, #2697, #2699, #2700)

A loop that files into `st.users[k]`, or into `m[k].log`, copied the list or the
string on every lap. The linearity analysis kept one set of facts for a record's
fields and another for a map's elements, and neither could name a value reached
through both. There is one set now, about paths: `users.[]` is what a key of the
map in `users` leads to, and `[].log` a field of the record under a key. Bytes
allocated, natively:

| laps | `st.users[k]`, a list | `st.users[k]`, a string | `m[k].log`, a string |
|---|---|---|---|
| 4,000 | 239,712 to 175,712 | 20,981,920 to 219,006 | 20,240,496 to 455,032 |
| 8,000 | 476,601,504 to 175,712 | 88,231,280 to 462,056 | 80,732,496 to 910,638 |
| 16,000 | 3,311,901,312 to 831,264 | 436,153,808 to 861,900 | 360,727,040 to 1,830,058 |

A fold's lambda is judged as a function's arm is, so a fold that files each item
into a list under a key writes in place as well. A string that has storage of
its own takes the storage along when its loop rewinds, where the rewind used to
copy it.

**A write in place can strand what it wrote (#2699).** On main a loop that
prints and files into lists under keys read freed memory after a few dozen laps.
The list was older than the lap, the item was the lap's, and the rewind took the
item back with the list still pointing at it. The runtime knew to look only at
the values the loop carries. It now remembers each container written in place
that is older than what went into it, copies the new part out before a rewind or
a loop's end, and repairs the slot.

**A read above an early return counts (#2700).** A lap that returns early was let
off every read its other lines make. A line above the return has run by then.
Main wrote into a record that a name bound above the return still held, and both
engines printed the wrong record.

**A map nothing reads kept every write (#2697).** A `put` appends a pair to the
map's log, and only a sorted view says which pairs are current. A loop that
writes ten keys over and over never builds a view, so its log held every write
and each stage walked all of it. The log is now looked over when it is about to
outgrow its room, at 64 pairs and then each time it is four times as long. The
key being put is looked for first. If the log has it, the log is sorted, and
where at least half of it is repeats it restarts with each key once. The issue's
loop at 1,600,000 steps took 308 seconds and takes 0.1.

**How it was checked.** A generator writes loops that keep, file, drop and start
over lists, maps, strings and records at every depth, and each program is
compared with an interpreter that copies at every write. Main gets 11 of 245
wrong when every lap is rewound. This build got none wrong in about 3,000 under
AddressSanitizer with a check that walks everything reachable after each stage.
One timed out there. An earlier one that did takes 163 seconds, is as slow on
main, and prints the right answer. A second generator writes loops that only
overwrite maps, and 260 of its programs agree.

**Two maps that share a buffer.** A `put` that adds a key to a map still in use
appends to the map's own buffer, so the two maps share it. A stage that repairs
one of them where it stands writes its new addresses into the slots the other
reads. When the stage came to the other map it copied those copies again, and
the check on the buffer's room stopped the program: "a carry copied more than its
sizing walk counted". Main does not repair such a map there and runs it. The
walk now leaves a value alone when it is already in this stage's buffer. The map
generator found it after 260 programs had agreed, in a run of 800 more, and
`two_maps_that_share_a_buffer_are_carried` is the golden.

**Each part of the runtime's half is shown to matter.** Seventeen mutations each
break one part, and for each a program was reduced until only that break showed.
They make six micro goldens, and `sweep.sh stress NAME` runs one of them. One
part survived every program, a second mark kept for where a loop began. A
container in the loop's own tenure is walked itself now, which covers what the
mark was for, and it is gone.

**Two rows the nightly found blind.** The loader drops an imported type when the
program declares a function of that name, so the interpreter's own question
about it could never be answered yes. The question and its row are gone. The
stress pass's row needed a second golden taken away before it could see.

**What the analysis holds.** The facts about paths were a set of (function,
arity, parameter, path), with both names spelled out in every entry, and they
set the interpreter's peak: `interp_peak_bytes` rose from 1,122,328 to 1,305,561
on the first run of this branch. A path is now held once, over the parameters it
is asked of, and most of the rise is gone.

**What the analysis asks twice.** Each lap of the fixpoint walked the bodies of
every caller again for each path of each parameter, to find the same calls. The
calls are gathered once now. A group whose arms read no element and hold no
lambda is passed without a walk, a group called under a lambda is refused
without one, and a group whose last line answers a string or a number is never
filed as one that might answer a record. When an element is not alone, nothing
inside it is asked about. The facts hold each function's name once for all its
paths, where each path had a copy. Compiling and running the interpreter's
corpus took 5,126,487 more instructions than on main and takes 2,572,660 fewer,
and its peak is 1,090,916 bytes on CI against main's 1,122,328. The code written for
662 programs of the two corpora is the same byte for byte.

**Declined.** Asking of every write whether the container is older cost
`work_jsonbench` 16.4% when the runtime worked it out from the loop's marks. One
subtract and compare against where the lap begins, written into the program
beside each push and put, costs 2.45%.

**What it costs, as CI counts it.** The runtime rows pay for remembering what a
write strands, which is what stops #2699. They landed on `work_jsonbench`
560,684,018, `work_encodebench` 2,396,533,476, `work_oneshot` 8,802,329,
`work_basket` 17,657,777, `work_widebench` 27,042,196, `work_deepbench`
211,130,956, `work_pendbench` 152,491,805, `work_digestbench` 2,685,334,
`work_runbench` 1,023,123,455 and `work_runbench_dev` 2,981,820,685. The largest
rise is deepbench's, at 5.7%; the rest are under 4.4%. `work_escapebench` at
40,173,858, `work_indexbench` at 1,731,945, `work_livebench` at 921,508,989,
`work_readbench` at 4,428,727 and `work_scanbench` at 120,536 moved by less than
one percent.

The compiler does more too. `codegen_instructions_dev` is 82,763,958,
`codegen_instructions_release` 291,236,533, `emit_instructions` 5,598,162,
`entry_instructions` 142,518,470, `library_instructions` 73,780,373,
`browser_compile_instructions` 415,753,234 and `browser_run_instructions`
91,428,924. The interpreter's rows fell: `interp_instructions` to 670,988,187,
`interp_allocs` to 923,365 and `interp_peak_bytes` to 1,090,916. The programs it
writes are longer:
`text`, the fourteen binaries added up, is 5,930,529, `emitted_lines` 13,343,
`emitted_calls` 1,521, `emitted_branches` 1,164, `emitted_defines` 180,
`emitted_other_lines` 166,506, `emitted_other_calls` 21,070,
`emitted_other_branches` 16,205 and `emitted_other_defines` 2,517. The
modules the compile corpus reads are at `lines` 1,527, `module_lines` 6,354,
`module_calls` 780, `module_branches` 307 and `module_defines` 200.

The floor falls from 95.62 to 95.58, and the crash fix is what it pays for. The
compiler built just before that fix runs runbench in 1,006,285,113 instructions
where main takes 1,006,321,177, and its codegen is within 0.1% of main's in both
tiers. The analysis on its own scores a small gain, because what the interpreter
saves is worth more than what the browser's compile adds.

In the run program `run_evac_bytes` is 4,589,968, `run_evac_allocs` 1,838,
`run_survive_slots` 6,787, `run_bytes_malloc` 19,138, `run_buf_reuse` 3,415 and
`run_carry_dedup` 1. `pend_carry_dedup` is 0.

Four fixtures now grow in malloc'd storage what they used to copy at every
stage, so they hold more of it. For `a_value_too_large_to_stage_leaves_the_carry`
that is `a_value_too_large_to_stage_leaves_the_carry_perm_peak_bytes` 11,653,280
and `a_value_too_large_to_stage_leaves_the_carry_perm_live_bytes` 9,031,760, with
its arena down from 69,206,016 bytes to 5,242,880. Its
`a_value_too_large_to_stage_leaves_the_carry_bytes_malloc` is 143,
`a_value_too_large_to_stage_leaves_the_carry_put_mut_grow` 251,
`a_value_too_large_to_stage_leaves_the_carry_carry_dedup` 5 and
`a_value_too_large_to_stage_leaves_the_carry_chain_finds` 0. The second is
`a_value_grown_below_a_line_grows_in_place_perm_peak_bytes` 2,146,672 with
`a_value_grown_below_a_line_grows_in_place_perm_live_bytes` 1,491,232,
`a_value_grown_below_a_line_grows_in_place_bytes_malloc` 37,
`a_value_grown_below_a_line_grows_in_place_put_mut_grow` 77,
`a_value_grown_below_a_line_grows_in_place_ten_blocks` 3,
`a_value_grown_below_a_line_grows_in_place_ten_handups` 0 and
`a_value_grown_below_a_line_grows_in_place_chain_finds` 0. The third is
`a_short_list_grown_a_line_at_a_time_alloc_bytes` 2,176,080,
`a_short_list_grown_a_line_at_a_time_bytes_malloc` 1,000 and
`a_short_list_grown_a_line_at_a_time_perm_peak_bytes` 85,008. The fourth is
`a_map_of_records_files_in_place_push_mut_slow` 80. The nodes looked at again
show in `a_carried_value_written_into_an_older_node_survive_slots` 4,230,
`a_carried_value_written_into_an_older_node_carry_dedup` 593,
`a_repaired_node_below_the_mark_holds_tenure_carry_dedup` 80 and
`a_settled_node_is_walked_once_by_a_loop_survive_slots` 1,977.

Three ratchet rows proved nothing once this was in, because the shape each one
breaks now has more than one safeguard. `a_carried_pop_that_prunes_at_a_survivor`
takes the pop's walk of written containers along with its prune, and
`an_accumulator_left_in_the_carry` takes all three things that keep a moved
list's buffer. `an_inner_record_held_while_its_string_grows` was caught by the
count an early return asks for, so a second program ends its loop in an arm:
`a_record_put_in_a_list_keeps_the_string_it_holds_in_an_arm`. Whether the older
safeguards still earn their place has not been measured.

The welfare floor falls by what this measures. A loop that reads freed memory is
a language that does not work, and nothing cheaper found so far stops it.

## 2026-12-28 — A waiting loop that refills batches joins the run program (#2698)

Corpus first, before #2698's fix lands. A printing or waiting loop that gathers
rows into a batch and starts a new batch when one is full kept the dropped
batches in memory until the loop ended, and no phase in `bench/runbench` had
that shape.

`bench/runbench/runbench/refilled/refilled.kso` runs 10,000 steps of that loop
at 4,000 eight-number rows a batch, right after `tally` so no heap value from
the earlier phases rides in its continuation. On main at #2701 it adds
45,004,194 instructions on this container (1,023,277,920 to 1,068,282,114),
4.21% of the program.

`run_instructions` and `dev_run_instructions` baselines in
`bench/welfare_floor.json` are scaled by the new reading over the old to hold
the welfare score at 95.58: `work_runbench` 1,068,127,785 and
`work_runbench_dev` 3,031,322,746. In `bench/cost_golden_run.txt`, `run_allocs` is 2,347,690,
`run_alloc_bytes` 266,079,151, `run_beat_iters` 619,760, `run_evac_allocs`
23,203, `run_evac_bytes` 6,854,320, `run_survive_slots` 608,395,
`run_ten_blocks` 3, `run_ten_frees` 3 and `run_sh_buf` 98,303,312; the peak
memory rows are unchanged. `text` rises to 5,939,201, `emitted_other_defines`
to 2,529, `emitted_other_calls` to 21,145, `emitted_other_branches` to 16,268
and `emitted_other_lines` to 167,015.

## 2026-12-28 — A printing loop starts over when what it holds has grown (#2698)

A loop that writes or waits on every step runs as a bind chain. When a step's
live value is large, the chain floors the arena and takes its next mark above
it, so lists the loop later drops stay in memory until the loop ends. A server
never ends.

Now the chain runs inside a beat of its own (`K_CHAIN`) from the first floor
on, and any long-running loop tracks what it holds in un-rewound storage
(`k_loop_bytes` in `src/runtime/evacuate.c`): for a bind chain, everything
written to the arena since it began; for a tail loop, what settled under its
raised mark; plus tenure and malloc'd buffer growth. Measuring only what a plain
stage will not rewind keeps regular rewinding loops such as
`a_string_that_grows_each_pass_reuses_its_block` from tenuring transient arena
blocks on every pass. Once what a loop holds passes twice what it last found
live plus `K_LOOP_MIN` (1 MiB), `k_loop_start_over` pulls the loop's registered
buffers and views back to its own depth, puts every older container the loop
wrote into or repaired (`given`) back on `k_pend`, resets the mark to where the
loop began, copies what is still live into fresh tenure, and frees the rest.

`KBlock` records `unused` bytes left when a newer block is opened so
`k_drift_to` counts only bytes actually written, and `k_chain_in_a_new_block`
avoids staging on every step that crosses a block boundary. Map buffer grows and
restarts in `src/runtime/collections.c` now free through `k_buf_release` so
`k_perm_live` stays accurate.

**Verification.** `tests/golden/mem/a_printing_loop_drops_its_old_lists.kso`
fills and drops 20,000-element lists across 160,000 printing steps: on main
`perm_peak_bytes` reaches 4,194,432 with `perm_live_bytes` 4,194,432; with this
fix `perm_peak_bytes` stays flat at 2,097,216 and `perm_live_bytes` drops to
524,304. Seven new ratchet rows cover `k_loop_due`, `k_chain_floor`,
`k_loop_start_over`'s permreg pull and `given` revisit, `k_loop_bytes`'s
non-chain mark bound, `k_chain_in_a_new_block` and `k_buf_release` on maps;
four older mutations that moved were updated. 166 generated loop programs and
200 generated map programs match the interpreter and run clean under
AddressSanitizer (plain and `-DKANSO_STRESS`), alongside the full sanitizer
sweep and golden suite.

**Measurements.** On `bench/runbench` (including `refilled`), `work_runbench`
falls from 1,068,127,785 to 1,045,432,674 (-2.12%), `work_runbench_dev` falls
from 3,031,322,746 to 3,007,778,453, `run_evac_allocs` falls from 23,203 to
12,983, `run_survive_slots` falls from 608,395 to 158,111 and `run_peak_bytes`
falls from 8,036,376 to 8,003,928 (welfare rises from 95.58 to 95.62).

Worsened rows accounted for:
- Run and wide counters: `run_allocs` 2,347,705, `run_push_mut_fast` 1,241,471
  and `run_push_mut_slow` 1,708,548 from changed stage cadence;
  `wide_arena_blocks` 2 and `wide_arena_peak_bytes` 2,097,152 from
  `K_CHAIN_WAIT` waiting longer between stages (fewer stages, `beat_iters` 15
  to 14, and `work_widebench` falls to 26,979,667).
- Instruction rows: `work_jsonbench` 560,830,463, `work_oneshot` 8,806,463,
  `work_pendbench` 152,570,166, `work_indexbench` 1,733,835, `work_scanbench`
  121,655, `work_digestbench` 2,685,590, `work_readbench` 4,428,921,
  `work_livebench` 921,512,365 and `browser_run_instructions` 91,678,861
  (+0.27%, from `k_loop_open`, `k_loop_due` and `k_loop_wrote` in the shared
  runtime).
- Codegen and machine code: `codegen_instructions_dev` 82,818,181 (+0.07%),
  `codegen_instructions_release` 291,426,015 (+0.07%) and `text` 6,059,731
  (+8.6 KiB per binary for `KLoop` and `k_loop_start_over`).
- Mem fixtures: `a_decoded_key_is_not_sized_by_a_walk_chain_finds` 14,101;
  `a_map_only_overwritten_keeps_its_log_short_carry_dedup` 20 and
  `a_map_only_overwritten_keeps_its_log_short_put_mut_fast` 4,217 (while its
  `perm_peak_bytes` falls from 201,744 to 133,168);
  `a_value_grown_below_a_line_grows_in_place_alloc_bytes` 17,630,896,
  `a_value_grown_below_a_line_grows_in_place_evac_bytes` 838,240,
  `a_value_grown_below_a_line_grows_in_place_sh_buf` 719,600 and
  `a_value_grown_below_a_line_grows_in_place_ten_blocks` 5 (while its
  `perm_peak_bytes` falls from 2,146,672 to 1,572,896 and `perm_live_bytes`
  falls to 0);
  `a_value_too_large_to_stage_leaves_the_carry_alloc_bytes` 50,986,032,
  `a_value_too_large_to_stage_leaves_the_carry_allocs` 600,391,
  `a_value_too_large_to_stage_leaves_the_carry_arena_blocks` 8,
  `a_value_too_large_to_stage_leaves_the_carry_arena_peak_bytes` 8,388,608,
  `a_value_too_large_to_stage_leaves_the_carry_evac_bytes` 8,035,584,
  `a_value_too_large_to_stage_leaves_the_carry_put_mut_fast` 149,762,
  `a_value_too_large_to_stage_leaves_the_carry_put_mut_grow` 274,
  `a_value_too_large_to_stage_leaves_the_carry_sh_buf` 452,272,
  `a_value_too_large_to_stage_leaves_the_carry_spare_peak_bytes` 5,242,880,
  `a_value_too_large_to_stage_leaves_the_carry_survive_slots` 1,319,788 and
  `a_value_too_large_to_stage_leaves_the_carry_ten_blocks` 13 (while its
  `perm_peak_bytes` falls from 11,653,280 to 5,506,864 and `perm_live_bytes`
  from 9,031,760 to 1,311,856);
  `an_inner_beat_opens_its_tenure_in_the_block_outside_allocs` 173,734,
  `an_inner_beat_opens_its_tenure_in_the_block_outside_evac_allocs` 22,651 and
  `an_inner_beat_opens_its_tenure_in_the_block_outside_ten_blocks` 2.


## 2026-12-28 — A growing list settles only its new tail (#2702)

A printing loop that appends freshly built strings to a list held below its
mark used to walk the entire list on every stage. `k_interior_survives` cached
only a binary verdict for lists surviving the outermost beat, so a list whose
newest slots sat above the current mark missed the cache and re-checked every
slot from index zero; `k_repair_walk` and `k_repaired_settle` also walked from
index zero and charged the settled bytes to `c->last_copy`, which made the
bind-chain wait back off exponentially.

`k_isv_list` now stores a clean prefix length and beat depth `(clean << 6) | d`
for each long list (`>= 64` slots). `k_interior_survives`, `k_repair_walk`, and
`k_repaired_settle` start at that prefix and advance it after settling the new
tail. On a miss inside an inner beat, `k_interior_survives` checks the
outermost mark first so long lists that live outside the outer beat cache at
depth 0. `put` clamps the prefix via `k_isv_clamp(l, i - 1)`, and
`k_isv_max_d = -1` keeps the prefix helpers `noinline, cold` off the scalar
pop and small-list paths. Bytes copied to settle a repaired list
(`k_repair_copied`, lists only) are excluded from `c->last_copy` because they
leave the carry pair on rewind, and `c->last_read` reflects only the walked
tail (`sizeof(KValue) * k_repair_walked`, zero after a floor).

**Verification.** `tests/golden/mem/a_printing_loop_grows_a_list_of_strings.kso`
grows a list to 50,000 strings inside a printing loop: `survive_slots` drops
from 536,382 to 115,289 (~2.3 slots per step, flat through 200,000 steps) and
`arena_peak_bytes` halves from 6 MiB to 3 MiB. `tests/a_line_above_costs_only_itself.rs`
pins the new fixture at `(6220, 1721584)` and tightens
`a_printing_loop_drops_its_old_lists` from `(7, 611376)` to `(3, 279536)`.
Three new ratchet rows cover `k_isv_clean_get`, `k_repaired_settle`'s prefix
advance, and `c->last_copy`'s repair exclusion, and `a_written_lists_verdict_kept`
now mutates `k_isv_clamp` in `src/runtime/collections.c`.

**Measurements.** `work_pendbench` falls from 152,570,166 to 146,531,059
(-3.96%, with `pend_survive_slots` 98,012 to 10,912), `work_runbench` falls
from 1,045,432,674 to 1,044,999,452 (-433,222), `work_runbench_dev` falls from
3,007,778,453 to 3,007,469,240, `work_deepbench` falls from 210,224,996 to
209,799,503, `work_jsonbench` falls from 560,830,463 to 560,774,665, and
`work_widebench` falls from 26,979,667 to 26,934,855. Welfare rises within
95.62 and is banked.

Worsened rows accounted for:
- Instruction rows: `work_basket` 17,645,994 (+4), `work_escapebench`
  40,173,850 (+2), `work_indexbench` 1,733,909 (+74), `work_readbench`
  4,428,923 (+2), `work_scanbench` 121,682 (+27), and
  `browser_run_instructions` 91,739,741 (+0.07%, from the prefix guard in the
  wasm runtime).
- Codegen and machine code: `codegen_instructions_dev` 82,848,311 (+0.04%),
  `codegen_instructions_release` 291,447,442 (+0.01%), and `text` 6,086,163
  (+1.8 KiB per binary for the cold prefix helpers and `k_slots_survive_from`).
- Mem fixtures:
  - `a_carried_value_written_into_an_older_node` and
    `a_repaired_node_below_the_mark_holds_tenure` walk fewer already-clean
    slots (`survive_slots` 3,593 to 1,252 and 3,618 to 1,250), so `stepped`
    stages 8 times instead of 7 and leaves < 256 KiB drift at depth 0 during
    `read_back`, handing depth 0's tenure up on exit instead of staging once
    more: `a_carried_value_written_into_an_older_node_alloc_bytes` 2,461,744,
    `a_carried_value_written_into_an_older_node_buf_reuse` 785,
    `a_carried_value_written_into_an_older_node_carry_dedup` 647,
    `a_carried_value_written_into_an_older_node_evac_bytes` 107,440,
    `a_carried_value_written_into_an_older_node_sh_buf` 566,848,
    `a_carried_value_written_into_an_older_node_ten_frees` 0;
    `a_repaired_node_below_the_mark_holds_tenure_buf_reuse` 785,
    `a_repaired_node_below_the_mark_holds_tenure_sh_buf` 485,280,
    `a_repaired_node_below_the_mark_holds_tenure_ten_frees` 0.
  - `a_long_chain_answers_survival_from_its_index_chain_finds` 95,587 (-1).
  - `a_printing_loop_drops_its_old_lists` stages more frequently now that
    settled list bytes do not inflate `last_copy`, cutting `arena_peak_bytes`
    from 3,145,728 to 2,097,152, `evac_bytes` from 1,298,368 to 911,776, and
    `survive_slots` from 597,887 to 412,360, while moving
    `a_printing_loop_drops_its_old_lists_allocs` 640,102,
    `a_printing_loop_drops_its_old_lists_beat_iters` 78,
    `a_printing_loop_drops_its_old_lists_bytes_malloc` 41,
    `a_printing_loop_drops_its_old_lists_evac_allocs` 346,
    `a_printing_loop_drops_its_old_lists_perm_live_bytes` 1,048,608,
    `a_printing_loop_drops_its_old_lists_perm_peak_bytes` 2,228,304,
    `a_printing_loop_drops_its_old_lists_push_mut_fast` 18,664,
    `a_printing_loop_drops_its_old_lists_push_mut_slow` 141,329, and
    `a_printing_loop_drops_its_old_lists_ten_frees` 4.
  - `a_value_grown_below_a_line_grows_in_place` and
    `a_value_too_large_to_stage_leaves_the_carry` take 3 extra stages without
    `k_ten_bytes[d]` added to `last_copy` on a floor:
    `a_value_grown_below_a_line_grows_in_place_beat_iters` 20,027,
    `a_value_grown_below_a_line_grows_in_place_evac_allocs` 142,
    `a_value_grown_below_a_line_grows_in_place_evac_bytes` 838,720,
    `a_value_grown_below_a_line_grows_in_place_survive_slots` 199,240;
    `a_value_too_large_to_stage_leaves_the_carry_beat_iters` 150,060,
    `a_value_too_large_to_stage_leaves_the_carry_evac_allocs` 413,
    `a_value_too_large_to_stage_leaves_the_carry_evac_bytes` 8,036,160,
    `a_value_too_large_to_stage_leaves_the_carry_survive_slots` 1,583,296.
