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

## 2026-11-30 — an import's twin holds no claim on the module's name

senro's README lists `note/where db field value` among the reads a model
module answers, and its model derivation writes that finder. In shirabe it
was refused: "`where` is private to module `track`" (kanso#2522).

A module whose imports export a name gets a bare twin of each export, so a
bare call inside it dispatches over them. When the module also declares
the name, the twins share its overload space, and the qualified spelling
belongs to the module's own declaration (the 2026-08-29 ruling). When the
module declares no such name, `qualify` gave the twin the qualified
spelling instead, marked private. On the load a derivation reads, before
it has written anything, a caller's `note/where` then read as private
rather than as missing, and the check refused it. `qualify` now treats a
name that only a twin carries the way it treats a mixed one. The twin goes
to the bare space, and the qualified spelling is left for a declaration of
the module's, which here is the derived one.

A twin survives into `qualify` only for some names. In the reduced case it
survives when two of the module's imports export the name; with one import,
the module holds no twin and nothing is refused. senro's `comment`, in a
copy of `spec/db/finders` that imports `models`, held twins of `all`,
`found`, `shown`, `tables` and `where`, and not of `find`. What selects
that set there is not isolated yet.

`tests/golden/derive/a_derivation_writes_a_name_two_imports_export`
is the reduced case: a module importing two libraries that both export
`where`, a derivation that writes the module's own `where`, and a second
module that calls it. Without the change it is refused with the same
error on both engines. With it, both print the derived arm's answer.

CI moved eight rows, all on the front end, where `qualify` now builds the
set of twin-only names for every module it qualifies. compile_instructions
went 22,843,810 -> 22,864,036, entry_instructions 120,155,062 ->
120,394,535, library_instructions 64,189,756 -> 64,308,459, and
browser_compile_instructions 412,896,154 -> 413,010,153. Beside them,
interp_allocs went 1,067,977 -> 1,067,991, interp_peak_bytes 1,501,749 ->
1,501,765 and browser_compile_peak_bytes 984,870 -> 984,883, and
interp_instructions fell 741,118,066 -> 741,117,683. The fix makes the
2026-08-29 ruling hold for a name only an import carries, so the floor is
lowered by what these cost.

## 2026-12-08 — a connection out waits 30 seconds on its peer, then gives up

On 2026-12-06 at 21:35 UTC shirabe.xyz stopped answering for 31 hours.
Caddy stayed up, the app answered nothing, `/senro.js` included, and the
process used 8.5 minutes of CPU over four days, so it was waiting rather
than spinning. The request that stopped it has no line in the log, because
the server writes a request's line as it answers.

In the native runtime a connection out was blocking with no time limit:
`k_dial` called `connect` on a blocking socket, `k_secure` ran `SSL_connect`
on it, and a read through TLS called `SSL_read`. A read with nothing arrived
already yields its fiber (#2208), but the TLS handshake blocks, and so does
an `SSL_read` that has part of a record. senro runs a server's requests and
its jobs on one thread, so a peer that stopped mid-answer held every caller.
shirabe asks Cloudflare (Turnstile) and Gmail (SMTP) over TLS from inside
requests and jobs. Which one stalled on 2026-12-06 can't be read after the
fact.

Each connection out now waits on its peer for `KANSO_NET_WAIT` seconds, 30
without it. The connect is non-blocking with a `poll` for the wait. Once
connected, the socket gets the wait as `SO_RCVTIMEO` and `SO_SNDTIMEO`, so
a blocking handshake, read or write past it fails. The interpreter does the
same with `connect_timeout` and the stream's read and write timeouts. A
read that waited out says "no answer within N seconds" on both engines.

`tests/a_program_dials_out.rs` dials a server that accepts and never speaks,
and asks for TLS on the connection, with the wait at one second. Both
engines refuse it, "cannot secure the connection to 127.0.0.1", within two
seconds. Without the change the native program was still waiting when the
test killed it at 15 seconds. A plain read from a silent peer is left as it
was: its fiber yields and waits, and the rest of the program runs. Opened as
kanso#2528; Postgres statement timeouts on senro's pool, for a query waiting
on a lock, follow there.

CI moved the rows the runtime's new code reaches. Every benchmark binary
gained 1,040 bytes of text, so the text row, summed over the benchmarks,
went 6,014,985 -> 6,029,545. Compiling the new code cost
codegen_instructions_dev 85,822,279 -> 85,846,519 and
codegen_instructions_release 319,811,536 -> 319,814,931. compile_instructions
went 22,864,036 -> 22,864,394 and emit_instructions 5,636,195 -> 5,636,330.
The work rows shifted by layout, a few hundred instructions either way:
work_encodebench rose 2,335,190,635 -> 2,335,190,768, work_livebench
938,505,524 -> 938,505,741 and work_oneshot 9,829,937 -> 9,831,085. The
other twelve fell, among them work_runbench 1,059,683,061 -> 1,059,683,047
and work_runbench_dev 3,057,096,249 -> 3,057,096,190. Three more rows fell
by layout: browser_run_instructions 100,428,858 -> 100,331,351,
entry_instructions 120,394,535 -> 120,393,907 and library_instructions
64,308,459 -> 64,308,351. The sum fell by about 0.00001, and the floor is
lowered by that cost, under the rule for a change that makes the language
work.

## 2026-12-08 — a string builder's storage is freed with its header

shirabe's server grew in a straight line with traffic, about 450 bytes for
each request that wrote a session cookie (#2526). A server built on
`std/net/http` alone and nothing else showed the same: 208 bytes a request
for a plain page and 880 for one that hexed an HMAC. Under valgrind the
blocks that grew were all string builders: the storage
`k_b_str_builder` mallocs when a join makes a builder. Joining a fold's
accumulator does that, and `sha256/hex` joins eight times a call.

A builder's storage is malloc'd so a rewind cannot reach it, and nothing
freed it, in a server or anywhere else. A loop of 1,000 laps that folds a
string in each lap read `bytes_malloc=1001` and `bytes_freed=0`. A list's
escaped buffer has the same arrangement and an owner: `k_permreg_add`
registers it with the beat whose rewind reclaims the list's header, and
that rewind frees it. A builder now registers in the same registry. The
entry names the header, marked by its low bit, and the rewind frees the
storage while the header still holds a positive cap. A copy of a builder
already never shares its storage, because the copy strips the cap and
takes the characters.

The one place that copies a builder's header and keeps the storage is
`k_carry_stage_kept`, which moves a carried builder's header off the arena
before a lap's rewind. The arena header's registration then freed storage
the promoted header still wrote into, and the micro golden
`a_builder_seeded_with_a_value_not_a_string` printed bytes from freed
memory. The arena header now gives up its cap when it is promoted, so the
promoted header keeps the storage as it did before.

`k_concat_arr_mut` counted a regrow's malloc and not its free. It counts
both now.

The new mem golden `a_string_joined_in_a_lap_is_freed_with_the_lap` folds a
string in each of 200 laps and pins `bytes_malloc=200` and
`bytes_freed=200`. With the registration removed it reads
`bytes_freed=0`. Fourteen other mem goldens and four cost goldens move
only in `bytes_freed`, upward: basket 13 -> 28, digest 0 -> 10, run
7,783 -> 7,856 and scan 0 -> 6. The std-only server now holds its
resident size across 12,000 requests on either route, and the ASan sweep
is clean on all 165 programs it runs.

CI's rows, which read the same on the Intel and AMD runners the branch ran
on. Freeing
costs instructions where storage is now released: work_digestbench
2,957,816 -> 2,960,355, work_scanbench 116,912 -> 118,572, work_basket
18,145,315 -> 18,145,389, work_encodebench 2,335,190,768 -> 2,335,191,142,
work_livebench 938,505,741 -> 938,506,626 and work_runbench_dev
3,057,096,190 -> 3,057,245,407. work_runbench fell 1,059,683,047 ->
1,059,664,945, and the other rows moved by ten instructions or less. Each
benchmark binary gained 96 bytes of text, so the text row, summed over the
benchmarks, went 6,029,545 -> 6,030,889. Compiling the new code cost
codegen_instructions_dev 85,846,519 -> 85,859,815 and
codegen_instructions_release 319,814,931 -> 319,815,470, and
browser_run_instructions went 100,331,351 -> 100,331,377. The sum fell by
about 0.000005, and the floor is lowered by that cost under the rule for a
change that makes the language work: a value nothing can reach is
reclaimed. The objective could not see the leak itself, because no memory
term counts a string builder's storage; that is #2532.

## 2026-12-08 — a string builder's storage counts as held memory

`held_peak_bytes` counts storage only `free` releases: a byte builder's
buffer, a map's sorted view, a cell. A string builder's storage is the
same kind and wasn't counted, so `run_peak_bytes`, which adds the arena,
held and permanent peaks, couldn't see it. The leak #2530 fixed was
invisible to the objective for that reason, and a regression that brought
it back would have been too (#2532). The storage now counts when
`k_b_str_builder` mallocs it, when `k_concat_arr_mut` grows it, and when a
rewind frees it.

`a_string_joined_in_a_lap_is_freed_with_the_lap` now pins
`held_peak_bytes=41`, one builder's storage at a time, where the leak would
have held 200 of them. The rows that move are all `held_peak_bytes`, in
four cost goldens and twenty-two mem goldens: `basket_held_peak_bytes`
64,016 -> 121,408, `digest_held_peak_bytes` 0 -> 449,
`scan_held_peak_bytes` 0 -> 246,
`a_builder_handed_on_is_still_a_builder_held_peak_bytes` 0 -> 109,
`a_class_asks_by_the_byte_held_peak_bytes` 2,788 -> 3,177,
`a_digest_holds_every_block_it_walked_held_peak_bytes` 0 -> 449,
`a_fold_that_joins_onto_its_accumulator_grows_one_string_held_peak_bytes` 0
-> 34,846, `a_join_below_a_guard_is_still_a_builder_held_peak_bytes` 0 ->
109, `a_join_handed_on_as_an_argument_is_still_a_builder_held_peak_bytes` 0
-> 109, `a_long_chain_in_a_fiber_reclaims_as_it_goes_held_peak_bytes` 0 ->
200, `a_name_at_two_counts_keeps_its_builder_held_peak_bytes` 0 -> 107,
`a_node_repaired_by_an_inner_pop_outlives_the_outer_stage_held_peak_bytes`
0 -> 163, `a_record_field_joined_in_place_held_peak_bytes` 0 -> 4,203,
`a_repaired_node_below_a_loop_that_copies_nothing_held_peak_bytes` 0 -> 41,
`a_repaired_node_below_a_loop_that_returns_a_number_held_peak_bytes` 0 ->
41, `a_scan_keeps_its_place_in_the_text_held_peak_bytes` 346 -> 715,
`a_scan_that_finds_nothing_keeps_nothing_held_peak_bytes` 302 -> 671,
`a_split_into_words_asks_each_letter_for_nothing_held_peak_bytes` 3,682 ->
4,021, `a_split_stops_where_the_separator_does_held_peak_bytes` 562 -> 685,
`a_string_joined_in_a_lap_is_freed_with_the_lap_held_peak_bytes` 0 -> 41,
`a_string_that_grows_each_pass_reuses_its_block_held_peak_bytes` 0 ->
2,097,193,
`an_interpolated_state_string_is_not_kept_under_the_mark_held_peak_bytes` 0
-> 2,097,193, `append_of_a_slice_boxes_nothing_held_peak_bytes` 0 -> 545,
`builder_counts_once_held_peak_bytes` 184 -> 11,655,
`string_builder_shape_held_peak_bytes` 0 -> 4,199, and
`run_held_peak_bytes` 248,688 -> 384,382. Nothing the programs do
changed. The rows now read storage they always held, so the
`run_peak_bytes` baseline is scaled by the new reading over the old,
296,571,416,079 -> 301,665,915,214, as the baselines were scaled when
cells joined held memory (kanso#2412). The index and the floor stay where
they were.

## 2026-12-08 — a group whose arms take several counts is one native value

A shirabe build failed twice with `models/applied cannot be used as a
function value`. The message named the right group: senro's `applied`
folds the migrations with two arguments, and a public `applied` with
three runs them. The native backend handed a group out as a value only
when all its arms took one count, so it refused `applied`, while the
interpreter called it with whichever count the call brought. senro's fold
was never reached until shirabe's new code reached it, which is why the
error seemed to point at innocent code (#2525).

A group value is now one `KFnref` per count, chained from the smallest
through a new `next` field. `k_call0` to `k_call4` and the wide call walk
to the descriptor for the count they bring. The first one answers on every
call to a group of one count, so that path does the same single compare it
did before. A count that no arm takes dies as before: no overload of the
group matches. A partial over such a group is still refused at build time,
with the message that says so.

`tests/golden/micro/a_group_of_two_counts_is_one_value` passes a group of
two and three arguments to `twice` and `thrice`, and prints `8 12` on both
engines. Before, native refused the build. `tests/golden/runtime/
a_group_value_called_with_a_count_no_arm_takes` calls it with one, and both
engines refuse with the same message. No allocation counter moved.

CI's rows. A group-value call now walks to the descriptor for its count,
and the run programs call group values often: work_runbench went
1,059,664,945 -> 1,059,762,662 and work_runbench_dev 3,057,245,407 ->
3,057,342,207, about 0.009% each. Each benchmark binary gained 624 bytes
of text, so the summed text row went 6,030,889 -> 6,039,625. Compiling it
cost codegen_instructions_dev 85,859,815 -> 85,864,263 and
codegen_instructions_release 319,815,470 -> 319,821,656, and
browser_run_instructions went 100,331,377 -> 100,333,681. encodebench,
oneshot and livebench fell by a few hundred instructions, as did
emit_instructions and browser_compile_instructions. The sum fell by about
0.0002, and the floor is lowered by that cost under the rule for a change
that makes the language work: native now runs programs the interpreter
runs.

## 2026-12-08 — a module built for the browser comes with its runtime

An app's browser module runs on kanso's runtime built for wasm32. That
runtime came only from `scripts/build_runtime_wasm.sh` in a kanso checkout,
and senro's `browser/build.sh` took its path as an argument, so an app made
with `senro new` could not build a module at all (#2533). It was also
possible for an app's `runtime.wasm` to come from another kanso than its
`app.wasm`.

`build.rs` now runs that script when the compiler is built and embeds the
runtime, as it already embeds the dev tier's runtime object. `kanso build
<file> --wasm` writes it as `runtime.wasm` beside the module, so the two
always come from one compiler. A compiler built on a machine without a WASI
sysroot, wasi-libc and `wasm-ld` carries none. It says so in a note and
still writes the module. A module named `runtime` is refused, because its
runtime would overwrite it.

`tests/build_wasm.rs` now expects the second line, checks that the runtime
written is byte for byte the script's, and runs the module linked against
it. With the write removed, the test fails on the missing line. A second
test builds `runtime.kso` and asserts the refusal's whole stderr and exit
2; with the refusal removed it exits 0. The driver corpus does not read
Rust tests, so the refusal is listed in `unpinned_diagnostics.txt` with
where its pin lives, and the IO error on writing the runtime is listed
beside the other host IO errors. The compiler grows by the runtime, 325,760
bytes as clang 18 builds it here, and building it adds about seven seconds
to a cargo build that changes the runtime.

## 2026-12-08 — reason phrases are arms again

kanso#2520. On 2026-11-26 the 26 reason phrases in `lib/net/http` became one
map, `reasons`, because two more arms of `reason_of` had moved the compile
rows: compile_instructions by 314 and entry and library by 120 each, all by
layout, since neither corpus imports `std/net/http`. The map was a constant
built on its first read, so every program that answered a request paid for
building it. senro's `bench/pages` rose by 36,653 instructions on each server
row under the commit that made it.

The phrases are arms again, with a last arm answering the empty phrase.
`tests/golden/mem/a_reason_phrase_builds_no_table` answers one request with
201 and pins its counters. Recorded with the map, then run with the arms, it
moved: perm_allocs 30 to 4, allocs 7 to 5, alloc_bytes 1,216 to 336,
evac_bytes 960 to 80. A layout move in rows that do not import the module
is a smaller cost than a table every server builds.

CI read the arms as cheaper for the front end too, all three rows falling:
compile_instructions 22,864,394 -> 22,864,194, entry_instructions
120,393,907 -> 120,393,793 and library_instructions 64,308,351 ->
64,308,237. The map's 26 entries were checked as a constant on every compile
of the library, where an arm with a literal pattern costs less.

## 2026-12-14 — the runner image moved to glibc 2.39-0ubuntu8.13

The cost-goldens job on kanso#2554 refused every glibc-keyed gate, and the
nightly ratchet has noted the same rows unproven since 2026-12-08: the rows
were measured on glibc
2.39-0ubuntu8.12 and the runner now carries 8.13, with clang 19.1.1 and
rustc 1.98.1 unchanged. kanso#2555 changes nothing but the record, so its
CI sitting is main's tree on the new image.

CI measured every row on 8.13, and two sittings agree to the instruction
(kanso#2555's, and kanso#2554's for the rows that branch does not move).
Three work rows rose: `work_pendbench` 153,944,188 -> 153,944,277,
`work_runbench` 1,059,762,662 -> 1,059,762,738 and `work_runbench_dev`
3,057,342,207 -> 3,057,342,283. The nightly ratchet's sittings since 2026-12-10 read the same
three. Both codegen rows fell: `codegen_instructions_dev` 85,864,263 ->
85,860,167 and `codegen_instructions_release` 319,821,656 -> 319,821,640.
The compile, entry, library, start-up, interpreter, interpreter-memory and
emit rows read exactly their goldens. The rows are copied from the job log,
the ten measured-on lines name 8.13, and the welfare floor is re-based by the
small rise the codegen rows give, as a measurement of outside state (#2017).

## 2026-12-14 — a parameter's call reaches no function of the same name

kanso#2553. The effect check follows a description into the parameter it is
handed, and to do that it looks a call's head up among the program's function
groups. It looked up a name the declaration binds as well. In a module check
the importer's own functions sit in that table under bare names, so a call
to an imported module's parameter could find one of them. senro's `mail`
imports `web` and declares `fn reply c had`. A parameter `reply` in `web`
that was handed a description made `kanso check mail` refuse mail's `reply`
for holding an effect it never receives.

A call whose head the declaration binds is now left alone, as a call to any
other local already was when no function shared its name. The check
under-refuses there, which is the policy the second reading states for a
name bound twice. `tests/a_parameter_is_not_the_importers_function.rs` runs a
three-file program, where `lib/run f` calls `f (effect 1)` and app declares
`fn f n`, on both engines and expects `2`. Before the change both engines
refused it with "`n` holds an effect — `lib/run` hands `f` one".

The check now does less work. CI, on glibc 8.13: `compile_instructions`
22,864,194 -> 22,863,091, `entry_instructions` 120,393,793 -> 120,387,295,
`library_instructions` 64,308,237 -> 64,305,216, and
`browser_compile_instructions` 413,004,985 -> 413,003,609. A call whose
head is a parameter or a local now returns before the group table is asked.

## 2026-12-15 — the nightly ratchet has been red since October, on two gates

The nightly ratchet last passed on 2026-09-30, 74 runs ago. The entry for
2026-12-14 said it had failed since 2026-12-09 because of the glibc move. That
was wrong twice: the 8.13 rows were only a note ("UNPROVEN THIS RUN"), which
never fails the run, and the run had been failing for two months before. Its
baseline pass finds gates red before any mutation, and a red baseline gate
fails the shard. `site_smoke` was red on every night sampled from 2026-10-08
on, one in six; `book_check` was red on each of the three nights read for it
(2026-10-14, 2026-12-03 and 2026-12-15).

`site_smoke` has answered `cannot read docs/kanso-runtime.wasm: no such file`
since 2026-10-06, when the playground moved onto runtime.c built for wasm32
(82071b068). ci.yml's site job builds that blob in a step of its own. The
ratchet's setup for the site rows, `with_blob`, built only `kanso.wasm`. It
now builds the runtime too, with the wasm clang `toolchain.sh` already
installs. Reproduced in a clean worktree of main: the old setup, then the
gate, answers the same error; with the runtime built the gate prints `PASS`.

`book_check` has named two sample panels MISMATCH every night, `suite_test`
and `using`, under ch08 in October and under json now. Both run lib/json
through links. The same gate passes in CI's book job and in this container,
with the same clang 19 and lld 19 the ratchet box selects, and the gate
printed only the names, so nothing in two months of logs says what differed.
`book_check` now prints the first eight lines of each panel's diff under its
MISMATCH line. The ratchet keeps a gate's last 24 lines, which leaves room
for both. Watched with a wrapper that adds a line to one sample's output: the
gate printed `3a4` and `> an extra line` under the panel's name.

The cause turned up in a second worktree whose target directory was a link to
the first's, which is how the ratchet lays its worktrees out. The json
samples reach lib/json through links, and `book_check` makes them absolute
in a scratch copy. The compiler treats a file as the standard library only
under `KANSO_STD`, the lib/ two directories above its binary, or `./lib`
(`in_shipped_library` in src/check/shadow.rs). From a scratch copy, with a
binary built in another checkout, the links match none of them, so lib/json
reads as a program's own code and may not name its builtins:
"`builtin_built_text` is internal to the standard library". `book_check` now
sets `KANSO_STD` to its own checkout's lib/. In that second worktree the gate
named both panels MISMATCH without the line and printed `all outputs
verified` with it.

## 2026-12-15 — four mutations get their rows, and a script with no row is refused

The weekly sweep found four scripts under `scripts/ratchet/mutations/` that no
row named, so no run of the ratchet had ever applied them (#2558). Three came
with "a pass-through helper is judged at each call" (bc1aaa050) and one with
the concat licence for scalar literals (339d4200e), all on 2026-10-25.

Each was watched red before its row was written: with the mutation applied
and the compiler rebuilt, `micro_corpus_agrees_across_engines` failed on the
fixture its comment names. `a_concat_of_strings_crosses_the_rewind` turned
`a_list_concatenated_in_place_keeps_its_items` red natively. The three linear
mutations each turned `an_inner_map_held_elsewhere_keeps_what_it_held` red
natively. The unmutated tree passed the same gate.

The ratchet's cheap pass, which CI runs on every change, now lists the
mutations directory and refuses a script no row's mutation names. With one of
the new rows left out of its list it said `1 mutation scripts no row names`
and named the script; with the row back it passed.

## 2026-12-16 — the nightly's baseline is green, and its rows outgrew eight shards

The first nightly after kanso#2556 found every gate green before any
mutation, 35 of them on shard 1, for the first time since 2026-09-30. With
rows proved at last, all eight shards were cancelled at their ninety-minute
limit. Shard 1 spent about three minutes on setup and fourteen on the
baseline, then proved 32 of its 67 rows in 73 minutes; the slowest shard
proved 20. A row costs about 2.2 minutes on average and 3.7 on the slowest
shard, and the table has grown from 244 rows when it was split to 536.

The matrix now lists sixteen shards with a three-hour limit: about 34 rows a
shard, near two hours at the slowest pace seen. `a_nightly_that_skips_a_shard`
anchors on the matrix's text and moves with it. With it applied,
`the_matrix_numbers_its_shards_one_through_its_length` failed; restored, the
spec passed.

## 2026-12-22 — gavel: there is no error channel, and no `!`

Ruled on #2570, over two sittings. Clay, 2026-12-15: "the more I think about
it the more there's not even really any sense in the concept of exceptions",
and of `!`: "you wouldn't want to have your web server just literally stop".
On 2026-12-22 he settled it.

**The ruling.** A failure is an ordinary value in a flat union, and dispatch
handles it, the way `xs[i]` answers `none` and `10 / 0` answers
`divide_by_zero`. These go, from the checker, every engine and the runtime:

- `err`, the box's failure half, and failures passing through calls,
  operators and patterns;
- `.?` (rescue), `.!` (annotate) and the foreign-only rescue licence;
- `xs[i]!`, `m[k]!` and the nine `pub fn ...!` in lib/.

`os/exit` becomes an ordinary effect. IO failures are named types in the
return union. A stack overflow and running out of memory stay hard aborts,
outside the type system. The core has no `Ok`/`Err` or `Some`/`None`; a
library may define its own.

**Declined, not to be proposed again:** implicit bubbling in any form,
built-in result wrappers, an operator that forwards a union across calls
(`foo x y` with a failure in both has no answer that is not invented),
ranking overlapping unions by size, and algebraic effect handlers.

**Supersedes** 2026-10-26 "an err is born boxed", 2026-09-15 "the box is
explicit, an err is a value, and a bare err halts where it lands", the bang
half of 2026-09-03 "failures are for the exceptional", and 2026-11-01 "a
server rescues its handler's failure in library code". What #2570 owes is
listed there.

**A correction.** My comments on #2570 said `7 / 0` stops the program, and
proposed `infinity` and `not_a_number` as its answers. Both engines print
"division by zero" and go on, as the 2026-08-10 gavel has it. The proposal is
withdrawn.

## 2026-12-22 — gavel: a build target declares which host effects exist

Ruled on #2573. `native` and `browser` each declare the host capabilities
they have, and reaching one a target lacks is a compile error. The runtime
stubs that answer "the playground has no filesystem" go, and no failure union
carries a member on account of a target. Modules that touch no host
capability compile unchanged everywhere. Whether the refusal falls on the
import or on what the entry reaches is open on the issue. It follows #2570.

## 2026-12-22 — `os/exit` is an effect that ends the program

The first step of #2570. `os/exit` was a failure carrying a status, and the
two endpoints read the reason to tell it from a real one. That made three
things wrong. A rescue caught it. In a group, `io/write "a"` beside
`os/exit 3` printed nothing. And `os/exit 256` was a success from a compiled
program, where the shell sees the low eight bits, and a 1 from the
interpreter.

It is now an effect like any other, which runs in its turn and ends the
program there. Whatever ran before it has happened and nothing after it
does. The status is an int from 0 to 255, and anything else is refused with
`exit takes a status from 0 to 255, got 256` on both engines. A test that
exits is reported as failed, with the status it ended on.

The endpoints lose `deliberate_exit` and `k_exit_status`, which picked an
exit out of the failures. `scripts/effects_differential` compares 26
arrangements of effects and an exit across the engines, and none differ.

The runtime gains the effect and every benchmark's machine code carries it,
so `text` rises by 128 bytes in each of the fourteen, 6,039,625 to 6,041,417
over all of them. The decoder and seven other programs emit three lines
fewer.

The instruction rows are CI's. The interpreter's corpus falls by 149,950 to
740,967,733 and the release build by 101,792 to 319,719,848. The compiler
has one more builtin to know, and its rows rise by thousandths of a percent:
`compile_instructions` to 22,865,108, `entry_instructions` to 120,396,844,
`library_instructions` to 64,309,189, `emit_instructions` to 5,637,047,
`browser_compile_instructions` to 413,033,476 and `browser_run_instructions`
to 100,345,688. The programs move by a few instructions each way. Those that
rose are `work_oneshot` by 714 to 9,830,829, `work_livebench` by 77 to
938,505,485, `work_runbench_dev` by 29 to 3,057,342,312, and by 21 each
`work_jsonbench` to 549,188,907, `work_widebench` to 28,551,552,
`work_digestbench` to 2,960,376 and `work_readbench` to 4,434,737. The score
rises.

## 2026-12-22 — four `!` functions nobody needed are gone

The second step of #2570. `math/round!`, `base64/decode!`, `text/to_float!`
and `list/tie!` each called a plain function and failed where that one
answers a value: `none` for the first three, and `list/broken_link` for the
fourth. The only caller outside the tests was the Postgres sign-in in senro,
which now takes the `none` in an arm (senro#202).

The specs that covered them keep what they say about the plain forms. A
fixture that needed a failure from a conversion gets it from `text/to_int!`,
which stays for now with `text/slice!`, `json/decode!`, `os/read_file!`,
`os/read_bytes!`, `xs[i]!`, `.?` and `.!`. Those have callers, and
`text/slice!` a compiled path of its own, so each goes with the rewrite of
its callers. The ratchet row that broke `math/round!` is removed with it.

## 2026-12-22 — a `none` that nothing takes is refused where it arrives

The first part of #2580. The 2026-07-24 ruling made a value arriving where
no arm accepts it a compile error, and the check behind it asked only about
calls written in place: `length (text/slice t 2 9)` was refused, and
`xs[1] + 1`, `os/env "X" .> greet` and a read bound to a name two lines
earlier were not. Each stopped the program at run time instead.

Inference now carries the none itself. A bit beside `NONE` says the none is
known to have come from somewhere: a read nothing bounds, a conversion that
can miss, an unset variable. It follows the value through a binding, a
call's answer, a `.>` and a record's field, and it goes where a `none` arm, a
test against `none`, or a bound on the index has settled it. Where one still
arrives at an operator, a builtin or a group with no `none` arm, the program
is refused at the argument. `==`, `!=` and text take one, as before.

Reading a field of the none itself, `u.name` where `u` is a lookup that found
nothing, is still the runtime's sentence. Refusing it names about 75 more
places here, in senro and in kq, and it follows as its own change.

Two cases are left to run time, since a none there is possible and not known.
`put` on a value that may be a map or a list answers none only for the list.
And a field read off a value whose type nobody wrote is refused when every
record with a field of that name can hold a none, so another type's empty
field never refuses the program. A pattern that takes a record apart asks
nothing, because an arm above it may have taken the none.

What it found, in programs that passed every test they had:

- kq answered `kq .missing` with a runtime error where jq prints `null`, and
  compared a byte that was not there for a path cut off inside an index
  (kq#252).
- senro's sign-in stopped with a runtime error on a stored digest whose
  rounds were not a number, and on a passkey whose key map had a null key
  (senro#203).
- `kanso install` and `kanso update` stopped with a runtime error on a machine
  that sets neither `HOME` nor `KANSO_HAKO`. They say which to set.

The rest were reads their program had bounded some way the compiler cannot
see. The library, the scripts, the benchmarks, the book and the examples say
what each one means, mostly through an `or_zero` or an `or_empty` with two
arms.

An `or_empty` was wrong in one of those places. `kanso list` read an unset
`KANSO_HAKO_REMOTE` as an empty address, where the none had meant GitHub, and
called every pin unreachable. Every test of the listing set the variable, and
the book's samples in CI caught it.
`a_name_is_asked_for_at_github_when_no_remote_is_set` now holds the default.

That helper also cost a loop its rewind. `put m "k1" (or_zero m["k1"] + n)` stores
a number wherever `m["k1"] + n` does, and the licence that rewinds the arena
between passes could not see through an arm that hands its argument back, so
sixteen times the passes took four times the arena.
`tests/accumulator_growth.rs` caught it. The licence now reads such an arm as
answering what it was given. `a_list_written_in_place_is_not_copied` gained a
rewind its loop never had, so
`a_list_written_in_place_is_not_copied_beat_iters` goes from 0 to 4,000, with
every allocation row where it was.

A module checked alone still holds its field reads as field reads, where a
whole program holds getter calls, and the two routes gave one program two
verdicts. Both now ask the records that have the field.
`check_gives_a_library_and_its_entry_one_verdict_on_a_field_read` holds each
verdict, the accepting one and the refusing one.

The rows are CI's, and the moves are from the entry above. The compiler
carries one more bit through every binding, call and field, and
`compile_instructions` rises by 211,830 to 23,076,938, `emit_instructions` by
18,497 to 5,655,544, `compile_allocs` by 39 to 13,547 and
`browser_compile_instructions` by 738,064 to 413,771,540. The two larger
compiles fall, `entry_instructions` by 205,054 to 120,191,790 and
`library_instructions` by 74,186 to 64,235,003. The corpus those rows compile
gained seven lines of arms as well, and nothing here separates its share. The
benchmark that both
interpreters run was given its arms, and `interp_instructions` rises by
1,279,455 to 742,247,188 and `browser_run_instructions` by 24,033 to
100,369,721. The compiled programs fall: `work_runbench` by 1,080,997 to
1,058,680,607, `work_runbench_dev` by 7,186,404 to 3,050,155,908 and
`work_jsonbench` by 1,640,067 to 547,548,840.

The front end visits 30 more declarations on that corpus, `front_end_visits`
to 6,900, and holds 3,771 bytes more at its widest, `compile_peak_bytes` to
550,597. The interpreter holds 10,420 fewer, `interp_peak_bytes` to
1,491,345. The library's arms add machine code to the programs that read
JSON, 1,344 bytes in each of three, and `runbench` loses 2,064, so `text`
lands on 6,043,401. The decoder is written in 72 more lines:
`emitted_lines` 14,308, `emitted_calls` 1,534 and `emitted_branches` 1,314.
The other programs together come to `emitted_other_lines` 186,469,
`emitted_other_calls` 22,382 and `emitted_other_branches` 19,908. The score
rises.

## 2026-12-22 — a field read off a none is refused

`u.name`, where `u` is a lookup that found nothing, checked clean and stopped
the program at run time. The check had left it out on purpose: a program run
directly was asked before its field reads became getter calls and an imported
one after, so the same line would have been refused through an import and run
direct. #2582 made both routes read a field alike, and that reason went with
it.

A none known to arrive at a field read is refused at the value being read:
"this can be a none, and a none has no field `name`". An index a guard
bounds, or a name tested against `none` first, is settled as it is before an
operator. A read off a parameter is not asked, because the call that hands
the parameter a none has to answer for it.

About 75 reads here and in senro's `pg` needed an answer, and none was a bug
on its own. Most were loops that dispatched on `at > length xs` as a bool and
indexed in the second arm. They return early on the bound instead, and lose
an arm apiece. `list/find`, which answers the element or a none, replaced a
select, a copy and an index in two places.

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
`run_sh_bytes` is 1,248,192 and `run_sh_rec` 10,866,784. `run_perm_peak_bytes`
is 1,887,537, `run_sh_buf` 97,301,568, `run_survive_slots` 4,919 and
`run_cohort_frees` 16. Two more rows rose by less than a tenth of a percent, and
nobody has isolated why: `browser_run_instructions` to 100,612,994 and
`work_livebench` to 938,430,885. The other rows CI measured fell, `runbench` by
5,320,135 instructions and its machine code by 17,056 bytes.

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
  They arrived with the same work, and `run_cohort_frees` went from 13 to 16
  over the three steps before it.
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
`compile_allocs` from 13,999 to 13,871 and `interp_allocs` from 1,060,900 to
1,060,729.

## 2026-12-23 — a name bound again is a binding of its own

A body may bind a name it has bound already, a parameter's included, so long
as each version is read before the next. The interpreter gives each version its
own value. The native engine did not always. A loop that rebuilt what it
carried and read one part of the last turn's value answered wrongly without a
word: over a list, `s = push [i i] s[1]` ended at `[199999 199999 199999]`
where the interpreter ends at `[199999 199999 199998]`. Over a record it
failed on a field the record has. And `y = add y 2` under an earlier `y` sent
the compiler round forever (#2604).

`beat` compares names. A self-tail-call passing `s` read as one passing the
parameter `s` on unchanged, whose value needs no carrying out of the arena
before a rewind, so the rewind freed what the turn had just built. And a local
is followed through a map with one binding for each name, where the second `y`
found itself.

Two of `beat`'s questions were wrong, and other analyses read names the same
way, so the names are made to answer. Before anything behind the emitter
reads the program, `src/versions.rs` renames a binder that covers a name in
scope, with the reads of it, to a name no program can spell. A body with
nothing to rename is left as it is.

`micro/a_name_bound_again` holds the loops, a lambda's parameter over a local,
a destructured name and a binding under a guard.
`micro/a_name_bound_again_from_itself` holds the compile that never ended. Both
failed on main. The new row `bound_again` puts the shared names back. The
comment over the shadowing check said it refused a name bound twice, which it
never did, and says now what it refuses.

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
