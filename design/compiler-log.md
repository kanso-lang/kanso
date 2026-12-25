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

## 2026-12-22 — gavel: a division by zero is handled, or it does not compile

Clay, 2026-12-22: "of course something today makes you deal with division by
zero. if you get back that value and there's not any handler that receives it,
that would be a compiler error." It had been put to him as an open question
and was not one: it is the ruling of 2026-07-24, that a value arriving where
no arm accepts it is a compile error, asked of what `/` answers. The compiler
did not enforce it. `share 100 0 + 1` checked clean and stopped at run time.

A division whose divisor may be zero now carries that fact the way a lookup
carries its none, through bindings, calls, fields and `.>`. Handed to an
operator, a field read, a function or a builtin that takes no text, it is
refused: "this can be a `divide_by_zero` and `+` does not take one". An arm
for `divide_by_zero`, for `math_failure` above it or for `string` above that
takes it. A bare name and `_` do not, as they do not take a none. Printing one,
comparing it with `==` and returning it are all left alone.

The compiler leaves out a division whose divisor it can show is not zero: a
number worked out from literals and constants, a length plus one, the length
of a constant list, a value a guard or an `if` tested, or a parameter whose
zero an arm above takes. A literal `0` takes no `0.0`, so a parameter written
`b:float64` is not excused by that arm. A bare `b` is, and a `0.0` that
reaches it still stops at run time: an arm that divides there has to say
`b == 0`, which holds of both. Two floats that are each not zero
can still multiply to `0.0`, so a product is excused only where one side is
one or more.

Thirty-one places in the tree needed an answer: twenty-four in scripts, two in
benchmarks, one in an example and four in fixtures. No library module was
among them. Three of the fixtures pinned the run-time failure this refuses.
Two reach it through a list now, which forgets what it was handed, and one
through a field that two records share. The two benchmarks drain a map by `i * 7919 % n + 1` and return early where `n` is
zero. The book's voting programs divide by the spread of a ballot, which is
zero for a voter who likes every candidate the same, and their `or_zero`
takes that case now.

**Rows**, this entry's and the field read's together, since they are one
change. The front end carries a second outcome and asks about it at each
operator, call and field read: `compile_instructions` rises to 23,233,367,
`entry_instructions` to 120,930,290, `library_instructions` to 64,624,147,
`emit_instructions` to 5,663,344, `browser_compile_instructions` to
416,894,630, `browser_compile_peak_bytes` to 985,208, `compile_allocs` to
13,550 and `compile_peak_bytes` to 551,254. The benchmarks' early returns
write `emitted_other_lines` 186,480, `emitted_other_calls` 22,383 and
`emitted_other_branches` 19,910, a `text` of 6,043,545 and a
`work_runbench_dev` of 3,050,157,570, where the release build reads 1,258
fewer. The interpreter's corpus lands on `interp_allocs` 1,065,797,
`interp_peak_bytes` 1,491,792 and `browser_run_instructions` 100,372,464, with
`interp_instructions` at 741,341,019, which is 906,169 below the stage before
this one. The floor goes down by what this costs, because the ruling asks for
it.

## 2026-12-22 — three ratchet rows watch code that runs again

Three rows of the nightly ratchet had stayed green under their mutations since
the nightly began finishing (#2577). Each named a gate that no longer runs what
the mutation breaks.

- `the_whole_module_searched_for_the_closure_jump` and
  `a_narrowing_that_searches_by_the_word` break the tail-call narrowing, and
  were read by the browser's compile row. The tab has not narrowed its module
  since 2026-10-24. The native build still does, so `emit_instructions` is
  their witness now. In this container the first moves it from 5,636,302 to
  5,703,484.
- The second mutation undid one of the narrowing's three byte searches, and
  that one is worth nothing on its own: 308 instructions fewer without it. It
  undoes all three now, which costs 29,713.
- `a_playground_reading_high_pointers_as_negative` breaks how the page reads
  an answer from the engine's memory. The site's smoke test asked by running a
  program, and a program's output comes from the runtime's own memory since the
  tab began running compiled modules. The test calls the interpreter by name,
  which is what a browser without wasm tail calls runs, and the mutation throws
  the RangeError it is named for.

No row of any golden moves.

## 2026-12-23 — inference reads a group's arms in the order dispatch tries them

A function's arms may sit apart in a file, and dispatch tries the most
specific one first wherever it is written. Inference read them in the order
they are written. A `string` arm under a catch-all looked like an arm nothing
reaches, so the string it answers was left out of what the group can answer.
Codegen then read the answer as a number and multiplied the text's address:

```
fn sized _
  7

fn doubled n
  n * 2

fn sized s:string
  "size {s}"
```

`doubled (sized "x")` printed `280536532705856` from a compiled build, where
the interpreter refuses it, "`*` is not defined for these values". The check
that asks arms to appear most specific first compares neighbours, and these
two have another function between them.

The members of each group are sorted once, most specific first, by what
`Pattern::rank` says of each parameter. A group already in that order, which
is nearly all of them, is only looked at.
`runtime/an_arm_written_under_the_catch_all` pins the refusal on both engines
and was red without the sort.

Looking at each group costs the compiler a little everywhere:
`compile_instructions` rises by 9,175 to 23,242,542, `emit_instructions` by
872 to 5,664,216, `entry_instructions` by 45,814 to 120,976,104,
`library_instructions` by 25,231 to 64,649,378 and
`browser_compile_instructions` by 128,840 to 417,023,470. No compiled
benchmark moves.

The refusal of an outcome nobody handles (#2580) found it: senro's
`migrations_of` is written this way, and the check asked for an arm that is
there.

## 2026-12-23 — an outcome of the program's own is handled, or it does not compile

The last part of #2580. `os/read_file` answers a string or a
`file_not_found`, and nothing asked what became of the second:
`os/read_file "notes.txt" .> (t -> print (length (text/chars t)))` checked
clean and stopped at run time saying "chars takes a string". Inference had one
bit for every record, so a value that had been past a `file_not_found` arm
still read as a string or a record, and a check on it would have refused the
programs that do handle the file.

A type some declaration answers beside another kind of value is an outcome,
and each now has a bit of its own. An arm that names one, or a type above it,
or a typeset it belongs to, takes that bit from the arms below, so what a
handled outcome leaves behind is only the rest (#2575). Where one still
arrives at an operator, at a builtin that takes no record, at a field it does
not have, or at a function with no arm for it, the program is refused: "this
can be a `os/file_not_found` and `text/chars` has no arm for it".

A bare name takes an outcome, unlike a `none` or a `divide_by_zero`, because
storing a record or handing it on is ordinary. What the body does with the
name decides. `fn shout t` over `"{t}!"` is left alone, and over `length t` it
is refused, at the call that handed it the outcome. A parameter joins the
values of every caller, so the outcome is held against each call and never
carried into the body, where one caller's missing file would be read as
everybody's.

A value nothing is known about is not asked: what comes out of a list or a map,
a function's argument with no caller in sight, a field two unrelated types
share. There is room for 103 outcomes. The largest program here has 47 among
its 675 types, and one past the last bit is read as a plain record, which
refuses less.

A lazy sequence held by a name is caught by the same question. It had been
refused only where the call was written out, and `length seq` two lines later
stopped at run time. The message says what it said there, that a lazy sequence
becomes a list with `list/to_list`.

**What it found.** senro's page of assets answered a request for a file that
was not there with a run-time error where it now answers 404. senro's
generator stopped the same way when the directory it copies from had no such
file, and says which file is missing (senro#206). `std/regexp` had a parsed
class reach a step that knew only compiled ones, and a pattern's flags shared
a type with its parse. Four scripts, a benchmark's build test and one fixture
read a file with no thought for its absence.

A program that declares a function under the name of one of std/list's types,
such as `bounded`, had the type read in place of its function. Asking about
types by name showed it, and the function is what the name means now.

`errors/a_missing_file_nobody_takes`,
`errors/an_outcome_of_the_programs_own_nobody_takes`,
`errors/a_lazy_sequence_held_by_name` and `micro/an_outcome_an_arm_takes` pin
what is refused and what is not. The ratchet's
`an_outcome_reaches_past_its_arm` forgets what an arm took, and the last of
those goes red.

**Rows.** Following what each body does with a name costs the front end about
5% on small programs and more on large ones: `compile_instructions` rises by
1,268,009 to 24,510,551, `entry_instructions` by 8,464,322 to 129,440,426,
`library_instructions` by 4,364,592 to 69,013,970, `emit_instructions` by
63,495 to 5,727,711 and `browser_compile_instructions` by 11,325,186 to
428,348,656. A set of what a value may be is 16 bytes where it was 8, and
`compile_peak_bytes` rises to 584,158. `compile_allocs` lands on
13,959, `browser_compile_peak_bytes` on 1,001,184, `front_end_visits` on
6,913 and `module_visits` on 5,179.

A string that has passed a `file_not_found` arm is known to be a string where
a function has one arm to give it, and more is freed and shared for it. The
run program frees one more block it had handed up (`run_ten_blocks` 1) and
copies a little more to do so: `run_evac_allocs` 2,815, `run_evac_bytes`
4,631,776, `run_survive_slots` 4,807, `run_allocs` 2,573,635 and
`run_alloc_bytes` 269,478,819. Its instructions rise by 343,146 to
1,059,022,495 (`work_runbench`), and by 119,587 to 3,050,277,157 at the dev
tier. `interp_instructions` rises by 446,296 to 741,787,315. The regular
expressions' new arms are the emitted rows: `emitted_other_defines` 2,423,
`emitted_other_calls` 22,396, `emitted_other_branches` 19,919,
`emitted_other_lines` 186,701 and `text` 6,055,342.

The book's second `wordfreq` shows both sides of that. On its 12.7 KB text the
allocations go from 3,307 to 8,511, because the words are copied out of what
`words` built so that it can be freed, and the run costs 15% more
instructions. On 1.27 MB the peak falls from 244 MB to 154 MB.

#2573 and the rest of #2570 were the other rulings open. This came first
because #2570 takes the failure channel away, and the check is what takes over
from it.

## 2026-12-23 — a file that is not there is always an answer, and its text keeps its type

`os/read_file!` and `os/read_bytes!` are gone, as #2570 asks, after the four
`!` functions of 2026-12-22. They turned a missing file into a failure that
carried on to the end of the program. `os/read_file` and `os/read_bytes`
answer `os/file_not_found`, and since the entry above a caller with no arm for
it does not compile.

A script, a benchmark or a gate that has nothing to do without its file reads
it through `scripts/needed`, which prints `cannot read <path>: no such file`
and exits 1. A program that has something to say about the missing file has an
arm: `hako install` and `update` do, and so do the book's samples, which now
teach the arm where they taught the bang. The effects chapter shows its failure with `os/list_dir`,
which still fails with an `err`; that goes when the rest of the channel does.
kq's three benchmark programs (kq#254) and two of senro's specs (senro#207)
were the other callers.

**Two disagreements between the engines came out of rewriting the fixtures.**
The interpreter called a path that runs through a file (`menu.txt/inside`)
unreadable, where a compiled program answered `file_not_found`; both answer
`file_not_found`. A compiled program asked to read a directory said it was out
of memory from `read_file` and answered no bytes at all from `read_bytes`,
because opening a directory succeeds and only the read fails; both refuse it
as unreadable, as the interpreter did.
`micro/a_path_under_a_file_is_not_found` and
`micro/a_directory_is_not_read_as_a_file` pin them.

**What a wrapper reads kept its type (#2585).** Reading through a wrapper cost
the compiler what it knew about the text, for two reasons. `effect x` was
taken to hand on anything at all, where it hands on `x`. And every arm of a
function was compiled with what the whole function is handed, so the text
under a `_:os/file_not_found` arm was still "a string or that record" to the
backend, though inference had already taken the record away. Both are fixed: a
box made by hand is remembered by the place it is written, and an arm's body
is compiled with what the arms above it left. In `tests/cohort.rs` a decode of
400,000 escapes under such an arm frees what it built (`cohort_frees` 2, from
1) and so does one whose text came from `effect "null"` on one branch (1, from
0). `an_arm_forgets_the_arms_above_it` joins the ratchet for the first, and
`a_wrapped_read_loses_its_beat` still turns oneshot red.

Following `effect x` also refuses more. A senro spec encoded a round of
answers that may be `none`, and says so now (senro#208).

**Rows.** Reading through `needed` rather than through the bang costs a
benchmark ten allocations and sixteen copies, once, when it starts. That is
allocs 1,125,024, alloc_bytes 152,572,784, evac_allocs 32 and evac_bytes 1,104
on the decoder; digest_allocs 6,932, digest_alloc_bytes 674,266,
digest_evac_allocs 65 and digest_evac_bytes 4,752; encode_allocs 5,332,660,
encode_alloc_bytes 665,662,896, encode_evac_allocs 41 and encode_evac_bytes
1,488; live_allocs 8,324, live_alloc_bytes 114,152,640, live_evac_allocs 35
and live_evac_bytes 1,184; oneshot_allocs 7,527, oneshot_alloc_bytes
1,487,856, oneshot_evac_allocs 35 and oneshot_evac_bytes 1,200; read_allocs
424, read_alloc_bytes 199,152, read_evac_allocs 32 and read_evac_bytes 1,104;
wide_allocs 128,028, wide_alloc_bytes 5,591,264, wide_evac_allocs 142 and
wide_evac_bytes 516,576. The mixed run went the other way on every counter:
run_allocs 2,573,581 from 2,573,635, run_evac_allocs 2,633 and run_evac_bytes
4,625,936, and it no longer promotes a tenured block, so run_ten_frees and
run_ten_handups read 0.

The emitted decoder grew by `needed`: emitted_calls 1,547, emitted_defines
167, emitted_lines 14,393, emitted_other_calls 22,482, emitted_other_defines
2,466, emitted_other_lines 187,139 and text 6,069,842. The work those
benchmarks do moved with it: work_digestbench 2,970,096, work_encodebench
2,335,231,024, work_jsonbench 547,558,560, work_livebench 938,504,942,
work_oneshot 9,829,438, work_readbench 4,442,882, work_widebench 28,561,219,
work_runbench 1,061,413,961, work_runbench_dev 3,052,935,394, and
work_basket 18,142,567, work_pendbench 153,909,249 and work_scanbench 118,383
by under fifty instructions each.

Remembering what a box holds, and settling an arm's sets before its body, is
work in the compiler: compile_instructions 24,512,899, entry_instructions
129,456,653, library_instructions 69,022,908, emit_instructions 5,775,339,
codegen_instructions_dev 85,878,599, codegen_instructions_release 319,745,858,
browser_compile_instructions 429,592,435, browser_run_instructions
100,407,690 and interp_allocs 1,067,155.

## 2026-12-23 — an index asks what it was handed

`menu[k][1]` compiled where `menu[k]` may be `none`, and stopped when it ran:
`indexing takes a list or string with a 1-based position, or a map with a
key`. A field read of the same value has been refused since 2026-12-22, and so
has an operator. An index was the read left out, found while moving senro to a
`json/decode` that answers `json/parse_failure`: `(json/decode raw)["user"]`
would have gone on compiling with a record where the map should be.

The rule is Clay's of 2026-12-22, that a value with nothing to receive it is a
compile error, so nothing new was decided. Inference notes a `none`, a
`divide_by_zero` or a named outcome that reaches the base of an index as it
notes one that reaches a field read, and a parameter a body indexes is asked
of whoever handed it the value (`outcomes::Refusals`). The index itself is not
asked, because a map may hold any value for a key. A lazy sequence is an
outcome too, so `(list/map xs f)[1]` is told about `list/to_list` when it is
compiled, where it was told when it ran.

`errors/an_outcome_has_nothing_to_index` holds the four refusals and the four
reads that are settled, `errors/a_lazy_sequence_has_no_index` the sequence,
and `an_index_takes_any_outcome` joins the ratchet, watched red.

Read over everything in reach it refused fourteen lines of three scripts,
eleven of senro's (senro#209) and five fixtures, and nothing in `lib/`, kq,
vse or kanso-json. One of senro's was live: a stylesheet map that is not JSON
ended the request with a run-time error. The diff port in
`entryfile/a_view_left_in_a_carry_buffer` had one too, for a file with no
lines.

**Rows.** The question costs `library_instructions` 33,491, to 69,056,399, and
`entry_instructions` 58,756, to 129,515,409. `emit_instructions` lands on
5,775,621, which is 282 more. Two rows fall: `compile_instructions` by 2,613,
to 24,510,286, and the browser's compile by 179,652, to 429,412,783. Neither
fall was traced to a cause.

## 2026-12-23 — json/decode says what was wrong

`json/decode!` is gone, as #2570 asks. `json/decode` answered `none` for text
that is not JSON and `json/decode!` was the only way to learn why, so taking
the second away would have taken the reason with it. The committee's decision,
on #2570: **`json/decode` answers the document or a `json/parse_failure`**,
the record with the `position` and the `reason` that `json/decode!` raised. A
caller with something to say about bad input has both in its arm, and one
without writes `_:json/parse_failure`. Two alternatives were weighed. Keeping
`none` and adding a second function that explains a refusal would parse the
text twice, or give the library two answers to one question again. Making the
reason a string would take the position away from whoever wants to point at it.

Nothing in the decoder raises a failure now. Each step answers a `parsed` or
the refusal, and hands a refusal on by an arm of its own. The one failure it
still meets is `std/text`'s, for bytes that are not utf-8.

**A step that may refuse still comes back in registers.** The decoder's
`parsed` was returned by value because it was the only kind of value any of
its groups answered, and a failure had words of its own. With a second record
in the answer the rule gave the convention up, and the decode built a record
for every value it read. The rule is now per type: when everything a type's
groups answer beside it is another value, that value crosses in the same three
words with a bit set above both tags. An arm that takes the type asks for the
bit and an arm for the rest reads the words as they are. A group that only
ever answers other records, as `fail` does, sets the bit without asking what
it holds.

`micro/a_step_answers_its_record_or_says_why_not` takes such an answer apart
several ways on both engines, and `mem/a_step_that_may_refuse_is_answered_by_value`
holds a loop of fifty steps to the one record it needs. The two are ratchet
rows, `a_field_read_off_the_words_of_another_record` and
`a_step_that_may_refuse_is_boxed`.

**A program that was right did not build.** The first fixture mapped a list
through a function whose record comes back in registers. A lambda folded into
its loop joins its answer with a failure passing through, the join holds one
boxed value, and the record was put into it unbuilt: clang refused the module.
main does the same with a record and no refusal. The three joins that could do
it, a folded lambda, an `if` read for its value and a guard read for its value,
build the record first. `micro/a_record_in_registers_leaves_a_fused_lambda_built`
and the ratchet's `a_fused_lambda_joins_a_record_in_registers` hold it.

A beat that carries such a record across its rewind builds it, stages it and
takes it apart again, once a turn. It did before this too, and it is filed as
#2590.

The library's `test_plain_decode_answers_none` became a test of the reason.
The fixtures that met a bad document with a `none` arm meet it with the
record, and two micro fixtures are gone:
`foreign_err_trap` and `a_field_read_twice_through_an_err` were about an err
whose reason is a record, and `json/decode!` was the last thing in the library
that raised one. The fixtures for the chain words read `text/to_bytes`, which
still raises. The book's json chapter, its unicode sample and two of appendix
D's recipes are rewritten, and the playground's sample with them. kq, vse
and kanso-json needed nothing, and senro was moved in #209.

**Rows.** This entry and the three before it land in one pull request, and the
values here are where every row they share ends up. The decoder's records now
share their answers with a refusal, and each one asks the bit before it is
taken apart. That is `work_jsonbench` 548,829,327, up 1,270,767,
`work_oneshot` 9,837,853, `work_livebench` 938,508,520 and `work_encodebench`
2,335,231,227. The run program pays most, `work_runbench` 1,072,243,993 and
`work_runbench_dev` 3,062,271,468. A profile of it before and after puts 8.4
of the 10.8 million in `array_items`, the state that takes each element's
answer apart, and 1.7 in the object states. It also hands one block up and
frees it: `run_allocs` 2,573,640, `run_alloc_bytes` 269,478,963,
`run_evac_allocs` 2,835, `run_evac_bytes` 4,632,400 and `run_survive_slots`
4,811.

More types qualify for the registers, so more is written for them:
`emitted_calls` 1,562, `emitted_defines` 168 and `emitted_lines` 14,399 in the
decoder, and `emitted_other_branches` 20,309, `emitted_other_calls` 22,747,
`emitted_other_defines` 2,473 and `emitted_other_lines` 192,274 across the
others. The machine code is smaller for it where the record used to be built:
`text` falls in the decoders and in the run program, by 10,864 bytes there.

Working out what each group answers beside its record is the compiler's own
cost: `emit_instructions` 5,778,283, `compile_instructions` 24,659,161,
`entry_instructions` 129,518,553, `library_instructions` 69,062,975,
`compile_allocs` 13,999, `compile_peak_bytes` 589,265,
`codegen_instructions_dev` 85,880,975 and `codegen_instructions_release`
319,825,165. The library's new arms take the front end to `front_end_rounds`
21 over 6,902 `front_end_visits`. The interpreter lands on
`interp_instructions` 744,067,249 and `interp_peak_bytes` 1,496,324, and the
browser on `browser_compile_instructions` 434,319,814,
`browser_compile_peak_bytes` 996,985 and `browser_run_instructions`
100,558,657. The floor goes down by what this costs, because #2570 asks for
it.

## 2026-12-23 — a loop near a block's end stages by what it wrote, and walks a settled node once

Taking `!` out of the run program's `insist` made that part cheaper and the
program 19% dearer: 1,072,532,690 instructions before and 1,275,886,237 after.
Nothing in `insist` was to blame. It used to run inside a bind and became a
plain loop, which moved where later parts start in the arena and what was
waiting when it ran. Three measures in the runtime were wrong for the new
position, and each is one a program can fall into by changing an unrelated
line.

**A settled node was walked on every lap.** A pop can repair a record older
than the loop it runs in, and the record goes on a list so that the loop's
rewind does not strand what it points at (2026-10-23). The first rewind moves
that below the loop's mark. The record stayed listed for the enclosing loop,
so every later lap found it and walked it again. `pend` leaves 30 cards with an
unread field, a walk cannot stop at one of those, and 5,000 laps each walked
all 30. The list now holds the depth a node was settled at. A plain rewind at
that depth or inside it leaves the node alone, unless something is registered
to be freed there. That was 131,282,815 of the instructions.

**A new block counted at its full size.** `k_cohort_pop` copies a call's
answer out when the call left half a megabyte behind, and it read that from
the blocks opened. A call that starts at a block's end opens one for a few
hundred bytes, and `padded` was evacuated on 62 of its 75 rows. It asks what
was written now.

**So did a loop that carries its state.** `k_beat_lap_carry` waits for a
quarter megabyte before it stages, except that a loop whose stages copy little
staged whenever a block opened. The stage puts the arena back at the block's
end, the next lap opens the block again, and `framed` staged on 96,000 laps in
a row. The measure that counts a new block by what it holds was already there
for loops with a large carry. Every loop uses it now, unless it has sorted views or
unread fields registered, which would be held through the wait: letting those
loops wait too raised the run program's held memory from 384,382 bytes to
538,030. The staging was 77,395,899 of the instructions. The first lap to end
in a new block adds up what was written and moves the loop's starting point
into that block, so the laps after it ask one subtraction as before. The two
cases that call something left the function a lap runs, which no longer opens a
frame, and a lap costs less than it did: `basket` spends 40,000 fewer.

On main, where nothing had moved yet, the run program goes from 1,072,243,993
instructions to 1,070,111,584, most of it the shorter lap. Tenure is not reached in it any more, so `run_ten_frees` goes 1 -> 0 and
`run_ten_handups` 6 -> 0 with the block they counted. `run_cohort_frees` goes
12 -> 13.

`mem/a_loop_near_a_blocks_end_stages_by_what_it_wrote` evacuated 859 values and
freed 30 cohorts before, and 3 and none after.
`mem/a_settled_node_is_walked_once_by_a_loop` read 55,683 slots and reads
1,683. Three ratchet rows put the old rules back one at a time.

**Rows.** The runtime is longer by the walk that adds up the blocks and the two
functions a lap no longer holds, so `text` is 6,063,757. The programs that run
none of it move by what the longer file does to their layout:
`work_digestbench` 2,970,102, `work_encodebench` 2,335,231,453,
`work_escapebench` 40,160,318, `work_indexbench` 1,739,195, `work_pendbench`
153,909,347, `work_scanbench` 118,312 and `work_widebench` 28,561,223.
Compiling it takes `codegen_instructions_dev` to 85,881,766 and
`codegen_instructions_release` to 319,855,635.

## 2026-12-23 — no name takes a `!`

The last three forms are gone, as #2570 asks: `xs[i]!`, `text/to_int!` and
`text/slice!`. The ruling names every `!` in the library, and left open what
becomes of one a program writes for itself. The committee's reading, on
#2570: **a `!` ends no name.** It said that a function might end the program
through the error channel, and with the channel going there is nothing for it
to say. Leaving it legal as decoration would keep a convention nobody can
check.

The lexer refuses it in two places, and each refusal says what to write
instead. After a name: "a name takes no `!`: `to_int` answers what went wrong
as a value, and an arm takes it". After a subscript: "an index takes no `!`: a
read that finds nothing answers `none`, and an arm takes it". `n!=4` is still
a comparison. `errors/a_name_takes_no_bang`, `errors/an_index_takes_no_bang`
and `errors/a_call_takes_no_bang` hold them.

**What the compiler lost.** `xs[i]!` was an index with a flag, and the flag
reached the parser, inference, the checker, the three engines and the runtime.
`text/slice!` had a pass of its own from #1943, which took apart the slice and
the box when the answer went straight into `to_int` or `utf8`. Its benchmark,
`insist`, reads the same three ranges with `text/slice` and an arm for the
range past the end. Built alone, 5,000 laps cost 8,881,862 instructions before
and 5,066,935 now, against 349,884 for an empty program, so nothing replaces
the pass. The emitter's own fusion of a conversion written directly over a
slice is untouched.

The fixtures that used a `!` as a handy failure use another. The ones about
the form itself are deleted, and three ratchet mutations with them. A golden
row the welfare script cannot find is named and exits 2, where it was a
failure at the endpoint. The book's samples say in an arm what they insisted
on before. The failure chapter keeps its shape until `err` goes, when it is
rewritten.

kanso-json had a `decode!` too. Its `decode` answers a `parse_failure` as
`std/json`'s does (kanso-json#33), and v0.2.0 is the release that compiles
here. kq, vse, senro and shirabe used none of this.

A test file can name a library function bare and cannot name its type bare in
an annotation, and a hako whose directory has a hyphen has no other spelling
for it. A pattern that takes the type apart works, and that is what
kanso-json's tests use. The gap is filed as #2592.

**Rows.** `insist` is a plain loop now, where it was a chain of binds, and the
run program allocates 45,003 fewer values. The loop's laps count as beats, so
`run_beat_iters` is 619,802, and its slices are values rather than steps, so
`run_sh_bytes` is 1,267,392 and `run_sh_rec` 10,866,784. `run_perm_peak_bytes`
is 1,887,537, `run_survive_slots` 4,919 and `run_cohort_frees` 16.
`run_sh_buf` is 96,484,096, which is 2,080 bytes more. Two more rows rose by less than a fifth of a percent, and nobody has isolated why:
`browser_run_instructions` to 100,635,681 and `work_livebench` to
938,430,521. The other rows CI measured fell, `runbench` by 5,319,337
instructions and its machine code by 17,056 bytes. `emit_instructions` is
5,791,027, which is 16,355 below where the entries of the same day after this
one left it.

## 2026-12-23 — a file, a command or a connection that fails answers a named type

The outside world's refusals leave the error channel, as #2570 asks. The
committee's decision, on the issue, is which types they take. `std/os` has
`file_not_found`, `unreadable`, `unwritable` and `not_started`, and `std/net`
has `closed`, `unavailable`, `unreachable` and `untrusted`. Each module
gathers its own in a typeset called `failure`, so `f:os/failure` takes any of
them and `f:os/unwritable` takes one. A `reason` is a phrase for a person,
and the three engines give the same one.

A typeset was chosen over a parent type because a type under a parent holds
only the parent's value, and `unreadable` needs a path and a reason. It is also
closed, so an arm for `os/failure` is known to have taken everything.

**A write answers too.** `os/write_file` answers `done` or an `os/unwritable`,
and a line that drops the second does not compile: "this can answer a
`os/unwritable`, and nothing reads a line's answer". `.> (_ -> …)` is refused
in the same way. `os/or_exit` and `net/or_exit` are for the program that has
nothing left to do: they hand any other answer on, and for a failure they
write it to standard error and end with status 1. `scripts/needed` is written
over the first, where it had looked only for a missing file.

`http/serve_until` answers `net/unavailable` when it cannot have its port. A
client that hangs up before its answer is written loses that answer and
nothing else. Killing a process that has already ended does what was asked.
Listing a missing directory answers `os/file_not_found`, as reading a
missing file does.

**What inference had to learn.** A chain step's lambda says what the whole
chain hands on, and `(_ -> r)` was read as handing on anything, which the
checker takes to mean nothing is known. The lambda's own answer is recorded
now, and it is what let `http/serving`'s failures reach the programs that call
it. A type may sit under a parent from another module, or in a typeset beside
one, where the declaration is the only place the import is named: the import
read as unused, and the parent kept a name nothing was called. An outcome a
function hands straight back is still lost, and is filed as #2595.

Building senro against it found two refusals of programs with nothing wrong.
Its `pg` has a function called `failure`, which was taken for the typeset
`os/failure`. It also has a `run` of its own that takes anything, and running
its answer was held to hand on what `os/run` does. Inference has known since
#2473 which of an import's arms a call never reaches, and the lookup for what
an effect hands on did not ask. `micro/a_function_named_like_an_imports_typeset`
and `micro/a_catch_all_of_its_own_hides_an_imports_arm` pin both.

Its `jobs` found a third. It runs a `perform` it is handed and drops the
answer, and an app that calls `jobs` has a `perform` of its own, so the
parameter's call was held to answer what the app's function does. That is
#2553's slip in inference's half of the work, and
`import_scope/a_parameters_answer_is_not_the_importers` pins it. An answer that
is only ever of one type may be dropped, because there is nothing in it to tell
apart. A public arm for `net/failure` on `http/serving` competed with the
`serving` senro declares, so that arm is on a private function now.

`errors/a_failure_nobody_reads`, three programs in `entryfile/` and the
runtime corpus pin the refusals. `runtime/list_missing_dir` and
`runtime/run_cannot_start` were reports at the endpoint and are now a line
that `os/or_exit` writes. The fixtures that used a missing directory as a handy
failure use bytes that are not text, which the channel still carries.

What is left of #2570 is what pure code gives up on (`text/split` with an empty
separator, `text/to_bytes`, `text/utf8`, the patterns `std/regexp` refuses),
the pools and joins, and then `err`, `.?` and `.!` themselves.

**Rows.** `mem/a_reader_waits_on_its_socket` hands each answer of its sockets
to `net/or_exit`, so it runs a longer program:
`a_reader_waits_on_its_socket_allocs` 54,
`a_reader_waits_on_its_socket_alloc_bytes` 2,256,
`a_reader_waits_on_its_socket_evac_allocs` 18 and
`a_reader_waits_on_its_socket_evac_bytes` 624.

## 2026-12-23 — the text functions answer values

`std/text` has no failure left in it. #2570 sorted the errs pure code raised
into the ones that were a caller's mistake with an answer all along, and the
ones a caller has to look at.

`text/utf8`, `text/to_bytes` and `text/from_code` answer `none`: for bytes
that are not text, for a number past a byte, and for a number that is no
character. Each has one thing to say and the caller holds the argument, so
there is no reason to carry. The checker asks for the arm, as it does for
`text/to_int`.

`text/split` and `text/replace` answer every separator now. An empty one is
between every two characters, so `split "abc" ""` is `["a" "b" "c"]` and
`replace "abc" "" "-"` is `a-b-c`. That is what `join (split s from) to` has
always meant for the separators that were allowed, and it leaves neither
function with a case that fails.

`std/json` met both kinds. A string whose bytes are not text still answers
the decoder's `parse_failure`, by an arm for `none`. An escape or a value that
begins with half a character is spelled by its number, "a backslash before
byte 195", because it cannot be printed. `text/from_code` also tells the
decoder which `\u` escapes are surrogates, so the range test it made first is
gone.

**The runtime.** The validators answered a `KValue` holding an err or a none,
and took the place to blame. They answer an int, and the origin is gone from
`text.c` and `numbers.c`. The two passes the utf-8 check chooses between are
copied whole into `scripts/utf8_differential`, which no longer rewrites them on
the way: 45,589,025 strings against the reference, 8,346,016 character counts
and 400,000 counts the validator itself makes, with no mismatch. A builtin
that could raise kept its wrapper, so the report named `text/split` rather than
its caller. None can, so the inliner has no list to keep, and a call handed the
wrong kind of thing is reported at the line that made it.

The ratchet's row for `text/to_bytes`'s wrapper went with that list, since
there is nothing left to mutate. The fixtures that wanted a failure from
another package use a pattern `std/regexp` cannot read, which is the last one
pure code raises.

Sixteen fixtures in the runtime corpus carried a `.stderr` beside the
`.imported.stderr` that is their golden. No test read the first, and at least
one still quoted a message that had been reworded. They are gone, and the
corpus refuses a pair as the error corpus does.

## 2026-12-23 — a pattern is a value, and one written out is read as the program compiles

`std/regexp` was the last of the library that raised. `find`, `split` and
their neighbours read the pattern's text themselves, so each of them could
fail, and each answered an effect to carry the failure. A program that split
a line into words had a box to open for it.

`regexp/to_pattern` reads the text and answers a pattern, or a
`regexp/bad_pattern` with a reason. The other functions take a pattern and
answer a plain value. A call whose argument is written out in the program is
settled while it compiles: `to_pattern "[a-z]+"` is known to be a pattern and
asks for no other arm, and `to_pattern "("` is refused with what is wrong
with it, "the pattern ends inside a group, class, count or escape". A pattern
put together at run time can be bad, and the checker asks for the arm.

The committee took the maker over a literal syntax for patterns. A new
literal would need its own escapes, and the check it buys comes from reading a
constant, which the compiler can do for any string.

`errors/a_pattern_that_cannot_be_read` and
`errors/a_pattern_put_together_at_run_time` pin the two refusals, and
`micro/an_unclosed_pattern_is_a_bad_pattern` the reasons.

The book's `wordfreq` makes 13,257 allocations on its 12.7 KB text where it
made 15,856, and splitting alone makes 7,876 where it made 15,677. The chapter
used to end by dropping the regular expression for speed. Measured again, the
version without it takes the same time on a 1.27 MB text and holds a third
more memory, so the chapter now measures the replacement and keeps the
original. The cost golden that chapter shows a reader was written over with
half a line by #2591, and nothing said so, because nothing ran the script that
makes it. `book_check` runs it now.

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
binary's `text` falls by 128 bytes.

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
