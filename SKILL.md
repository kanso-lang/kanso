---
name: kanso
description: Write, check, test, and run Kanso programs. Reference for canonical syntax, types and dispatch, failure values, inferred I/O, modules, the standard library, and the kanso CLI.
---

# kanso

Kanso is a compiled, statically checked language with one canonical source layout, immutable values, inferred I/O, and dispatch-based control flow. Run `kanso guide <topic>` to read one section, or `kanso guide --topics` to list all sections.

## overview

Six rules define how Kanso programs work:

- **Pure values.** Every value is immutable and compared by structure (`==`). Rebinding a local name creates a new value; the previous value must be used before it is replaced.
- **Inferred I/O.** Functions that print, read files, sleep, or open sockets are written like ordinary functions with no effect annotations. Independent I/O expressions run concurrently by default; data dependencies sequence automatically, and `>>` sequences when order matters.
- **Failure as values.** Missing lookups return `none`. Division or modulo by zero returns `divide_by_zero`. Domain errors are ordinary declared types. Letting an unhandled failure reach code that expects a plain value is a compile error.
- **Dispatch as the only eliminator.** Overloaded function arms match on literals, markers, records, wrappers, typesets, or `_`. Use `if` for boolean checks on a value's content, and dispatch arms for shape.
- **Canonical form.** The compiler enforces one exact layout per program (indentation, spacing, line width, ordering, naming). Any deviation is a compile error, so there is no separate formatter.
- **Zero memory syntax.** Programs have no pointers, lifetimes, or GC settings. Immutability and use-before-rebind rules let the runtime reclaim memory directly.

```kanso
import "std/list"

type item
  name
  price

fn label (item name price)
  "{name}: {price}"

order = [(item "tea" 350) (item "cake" 480)]
order . list/map label . list/each print
```

## canonical

The compiler checks layout as part of compilation. Every rule below has one legal form:

- **Indentation:** Use spaces only, 2 spaces per block level. Tabs are rejected.
- **Spacing:** Put exactly one space around `=`, around binary operators, and between a function and its arguments. Write no commas anywhere (`[1 2 3]`, `f a b`) and no call parentheses (`print "hi"`, never `print("hi")`). Use parentheses only to group sub-expressions (`f (g x) y`); redundant parentheses are rejected. Mixing `and` with `or`, or mixing `&`, `|`, and `^`, requires explicit parentheses.
- **Line width:** Keep every line to at most 80 characters. Wrap long pipes on continuation lines indented 2 spaces, each starting with `. step`. Wrap long list or map literals one element per line, with the closing bracket at the opening line's indent. Wrapping a statement or literal that fits on 80 characters is a compile error.
- **Blank lines:** Place exactly one blank line between top-level declarations, none inside a function body, and one after an optional file header comment.
- **Line endings:** Leave no trailing whitespace on any line, and end every file with a single newline.
- **Ordering:** Place imports at the top of the file in alphabetical path order (`"./local"` before `"std/..."`). Place type declarations before functions and constants. List typeset members alphabetically. List keyed record reads (`{ a b } = rec`) alphabetically, omitting at least one field. List anonymous record literal fields alphabetically (`{ a:1 b:2 }` tight on one line; multi-line for block closures or wide records). Order overload arms most-specific first.
- **Naming:** Write all identifiers in lowercase `snake_case`. Predicates returning `bool` end in `?` (such as `even?`, `starts_with?`). Visibility uses `pub`; leading underscores have no privacy meaning.
- **Indexing:** Lists and strings are 1-based (`xs[1]` is the first element). Out-of-bounds reads and missing map keys return `none`. Lists and maps cannot store `none`.
- **No shadowing, nothing unused:** Local bindings and parameters cannot reuse a top-level declaration name. Rebinding in the same scope is allowed only when the previous value has been read. Unused bindings, imports, and private declarations are compile errors.
- **Strings and bytes:** Double quotes `"..."` form strings with `{expr}` interpolation. Single quotes `'a'` form a single byte integer (`97`).

```kanso
import "std/list"

fn even? n
  n % 2 == 0

fn show_first none
  "empty"

fn show_first x
  "first even: {x}"

nums = [3 4 7 8]
evens = nums . list/select even? . list/to_list
print (show_first evens[1])
```

## syntax

**Bindings, rebinding, and constants.** Local bindings use `name = expr`. A name may be rebound in the same scope once its previous value is used. In a library module, top-level `name = expr` (or block form with an indented body) declares a constant visible to every function in the module. In a play file, top-level bindings belong to the entry script and are passed into functions as arguments.

```kanso
fn add_tax rate price
  total = price + price * rate / 100
  total

bill = add_tax 8 250
bill = bill + 50
print "{bill}"
```

**Functions, lambdas, partial application, and pipes.** A function body is indented 2 spaces and returns its last expression. A zero-argument function takes `()` and is called with `()`. Lambdas use `x -> expr`, `(a b) -> expr`, or `() -> expr`. Partial application uses `&fn_name arg` and waits for the remaining arguments; once all arguments are supplied, calling it with `()` runs it. Pipes thread the left value as the first argument (`x . f a` means `f x a`).

```kanso
import "std/list"

fn scale factor n
  factor * n

triple = &scale 3
nums = [1 2 3]
doubled = nums . list/map (n -> n * 2) . list/to_list
tripled = nums . list/map triple . list/to_list
print "{doubled} {tripled}"
```

**Numbers, strings, lists, and maps.** Integers have arbitrary precision; floats are IEEE 754 `float64` (mixing `int` and `float64` in arithmetic produces `float64`); exact decimals live in `std/decimal`. Strings interpolate any expression inside `{...}`. Lists use `[a b c]` with `length`, `push`, `put`, and 1-based `xs[i]`; each list element is one atom, so parenthesize a call inside a list (`[(f 1) (f 2)]`). Maps use `{ "a":1 "b":2 }` (one space inside braces, tight `:`), with `put`, `delete`, `m[k]`, and sorted `entries`, `keys`, and `values`.

```kanso
ages = { "clay":47 "sam":30 }
ages = put ages "mai" 8
print "{keys ages}"
```

**Records, markers, wrappers, and typesets.** Every record is a single-constructor product type whose field types are inferred (field annotations are forbidden). Construct positionally (`point 3 4`), read fields with `p.x`, destructure positionally (`point x y = p`) or by key (`{ x } = p` or `{ x:px } = p`), and update functionally with `merge p { "x":9 }`. A type with no fields is a marker whose bare name is its value. A single-line `type child parent` declares a wrapper. A single-line `type group a b c` declares a typeset (at least two members, alphabetical; builtin type words are `bool`, `done`, `float64`, `int`, `none`, `string`).

```kanso
type point
  x
  y

p = point 3 4
q = merge p { "x":9 }
{ x } = q
print "{p.x},{p.y} -> {x},{q.y}"
```

**Anonymous records and closure records.** Bundle named values or explicit callbacks with `{ a:1 b:2 }` (alphabetical field names, tight `:`, no quotes around keys). When fields hold block lambdas or the literal exceeds 80 characters, write one field per indented line (`field: value`). Functions stored in fields are ordinary closures with no receiver argument: `a.eat "fish"` calls the function stored at `eat`.

```kanso
fn cat name x:int y:int
  {
    eat: food ->
      "{name} eats {food}"
    move: () ->
      "{name} walks to {x},{y}"
  }

fn tend a food
  "{a.eat food}; {a.move ()}"

c = cat "fluffy" 3 4
print (tend c "fish")
```

**Conditionals, early return guards, and comments.** `if cond then_val else_val` is an expression. Use the block form (`if cond` / indented branch / `else` / indented branch) only when a branch binds local names. There is no `else if`; nest `if` or dispatch on shape. `return value if cond` exits the enclosing function early by folding the remaining statements into the untaken branch. Comments start with `#` and run to the end of the line.

```kanso
fn classify n
  return "negative" if n < 0
  return "large" if 100 < n
  if (n == 0) "zero" "small"

print "{classify (0 - 2)} {classify 0} {classify 42}"
```

## dispatch

Multiple `fn` declarations with the same name and arity form one overload group. Groups are closed to the module that defines them: an importer cannot add arms to an imported function. To vary behavior across types from outside a module, pass explicit functions or a record of closures. Pattern forms include literals (`0`, `"tea"`, `'a'`), markers (`none`, `true`, `false`, custom markers), record destructuring (`(circle r)`), tight type or typeset ascriptions (`n:int`, `c:cents`, `s:state`), variables (`x`), and wildcards (`_`).

Overload arms must be written most-specific first:

1. Literals and markers (`0`, `"tea"`, `none`, custom markers)
2. Record destructuring and concrete or wrapper types (child wrapper above its parent)
3. Typesets
4. Generic variable or wildcard `_`

Two arms on the same rung that can match the same value are rejected as overlapping; declaration order never breaks ties. Missing arms for `none`, `divide_by_zero`, or members of a typeset are compile errors.

```kanso
type cents int

type circle
  r

type empty

type square
  side

type shape circle empty square

fn describe 0
  "zero"

fn describe empty
  "nothing"

fn describe (circle r)
  "circle r={r}"

fn describe c:cents
  "{c} cents"

fn describe n:int
  "int {n}"

fn describe _:shape
  "other shape"

fn describe _
  "fallback"

print (describe 0)
print (describe empty)
print (describe (circle 3))
print (describe (square 4))
print (describe (cents 50))
print (describe 7)
```

## errors

Functions report expected failure as ordinary return values:

- **`none`** marks absence: out-of-bounds `xs[i]`, missing `m[k]`, failed `text/to_int`, or empty `list/first`.
- **`divide_by_zero`** (a wrapper under `math_failure`, which wraps `string`) is returned by `/` and `%` when a runtime divisor is zero. A literal zero divisor (`10 / 0`) is rejected at compile time.
- **Named types** carry structured reasons. Declare a marker (`type malformed`) or a record with context (`type unlisted` with field `dish`), and group related failures in a typeset (`type failure ...`).
- **Standard library failures** follow the same pattern: `os/failure` (`file_not_found`, `not_started`, `unreadable`, `unwritable`), `net/failure` (`closed`, `unavailable`, `unreachable`, `untrusted`), `json/parse_failure`, `decimal/malformed`, and `regexp/bad_pattern`.

Handle failures by adding a dispatch arm in the caller, or propagate them by returning the failure value unchanged. At a CLI entry point where continuing is impossible, `os/or_exit` and `net/or_exit` pass non-failures through and print failures to stderr before exiting with status 1.

To isolate an unexpected runtime crash (such as a type error inside one request handler) without terminating the process, run a thunk inside `fiber/contain (() -> ...)`. A crash returns `fiber/crashed` with a `why` field naming the message and location (`fiber/contain` is unavailable in `--wasm` browser builds).

```kanso
import "std/fiber"
import "std/text"

type unlisted
  dish

fn price "tea"
  300

fn price dish
  unlisted dish

fn show_price (unlisted dish)
  "no {dish}"

fn show_price cents
  "{cents} cents"

fn safe_div a b
  show_div (a / b)

fn show_div d:divide_by_zero
  "math error: {d}"

fn show_div n
  "quotient: {n}"

fn show_int none
  "not an int"

fn show_int n
  "parsed: {n}"

fn show_run c:fiber/crashed
  "contained: {c.why}"

fn show_run v
  "ok: {v}"

print (show_price (price "tea"))
print (show_price (price "flan"))
print (safe_div 10 0)
print (show_int (text/to_int "abc"))
print (show_run (fiber/contain (() -> 1 + 2)))
```

## io

Calling any I/O operation (`print`, `io/*`, `os/*`, `net/*`, `time/*`, `math/random`, `fiber/*`, `pool/*`) makes the enclosing function an I/O function automatically. Higher-order functions such as `list/fold` and `list/each` become I/O when handed an I/O function and stay pure otherwise.

Inside a body, independent I/O bindings, independent call arguments, and sibling I/O lines run concurrently by default. Data dependencies (`b` reads a binding from `a`) sequence automatically, and `a >> b` enforces causal order when `b` does not read `a`'s return value (`a`'s I/O finishes, its value is discarded, and `b` runs and supplies the result). Named bindings referenced only in one branch of `if` or a guard run lazily only when that branch is taken. Use `std/pool` (`pool/make`, `pool/take`, `pool/give`, `pool/with`) to share a bounded set of resources across fibers, and `fiber/contain (() -> ...)` to isolate crashes.

Two places forbid I/O by design:

- **Constants.** A constant is evaluated once, so repeatable I/O belongs in a zero-argument function `fn read_config ()`. Only top-level `play` and `test_*` entry constants may perform I/O.
- **Lazy sequence adapters.** `list/map`, `list/select`, `list/reject`, `list/iterate`, `list/sort_by`, and `list/tie` refuse I/O callbacks because lazy elements run on demand rather than at the line written. Use `list/each` or `list/fold` for sequential I/O over a collection.

Set `KANSO_SEED=<int>` to replay `math/random` deterministically across runs (`os/random_bytes` always reads OS entropy).

```kanso
import "std/time"

fn task label ms
  time/sleep ms >> "done:{label}"

a = task "a" 5
b = task "b" 5
print "{[a b]}"
```

## modules

**Play files vs. projects.** A single `.kso` file mixing declarations and top-level statements runs with `kanso play file.kso` and may import only `"std/..."` modules. A project places its entry statements in `main.kso` at the project root and puts library modules in subdirectories. All non-test `.kso` files in a module directory share one namespace with no intra-module imports. Give the library directory a different name from the project directory so `kanso build` can write the binary beside it.

**Visibility, imports, and re-exports.** Top-level declarations are module-private by default; prefix with `pub` to export. Imports go at the top of the file in alphabetical path order:

- `import "std/list"` — qualified by last path segment (`list/sort`)
- `import "./local"` — local module directory or `.kso` file
- `import l "std/list"` — custom qualifier (`l/sort`)
- `import { sort:order } "std/list"` — rename imported names
- `pub name` or `pub theirs:yours` — re-export an imported name on this module's surface

**Tests.** Put tests in `*_test.kso` files beside the module they test. Each test file compiles as an outside importer (seeing only `pub` names) and defines `test_*` constants that evaluate to `true` (or an I/O action yielding `true`). Run them with `kanso test <file|dir>`. For nested test suites, matchers, and shrinking property tests, import `std/spec`, `std/expect`, and `std/prop` qualified (for example `import e "std/expect"` and `import s "std/spec"`).

**Packages (`hako`).** A package is a GitHub repository imported directly by path (such as `import json "kanso-lang/kanso-json"`). Releases are `vX.Y.Z` git tags. `kanso install <dir>` resolves imports, fetches packages into `~/.hako` (`KANSO_HAKO` overrides), and writes `hako.lock` with exact SHAs. Check status with `kanso list <dir>`, advance pins with `kanso update <dir> [owner/repo]`, or pin a branch with `kanso install <dir> --from owner/repo@branch`.

**Compile-time derivation.** `derive` declarations run compile-time generators built with `std/derive`. Inspect generated declarations with `kanso derived <file|dir>`.

```kanso
import l "std/list"
import { to_int:parse_int } "std/text"

fn or_zero none
  0

fn or_zero n
  n

total = ["10" "20" "x"] . l/map (s -> or_zero (parse_int s)) . l/sum
print "{total}"
```

## stdlib

**Ambient names (no import required):** `delete`, `entries`, `if`, `keys`, `length`, `merge`, `print`, `push`, `put`, `values`.

Every module in `lib/`:

- **`std/base64`** — `encode`, `decode`.
- **`std/bits`** — `complement`, `shl`, `shr`, `xor`.
- **`std/debug`** — `see` (prints a value to stderr and returns it).
- **`std/decimal`** — exact base-10 arithmetic: types `decimal`, `malformed`; functions `of`, `scaled`, `fixed`, `round`, `divide`, and overloaded operators `+`, `-`, `*`, `<`, `>`, `<=`, `>=`, `==`.
- **`std/derive`** — compile-time derivation API: types `program`, `module`, `call`, `function`, `param`, `record`, `constant`, `type_declaration`, `definition`, `omission`, `refusal`, `call_refusal`; functions `declare`, `declare_type`, `define`, `leave_out`, `refuse`, `refuse_call`.
- **`std/expect`** — test matchers: types `mismatch`, `not_true`, `unmet`; functions `expect`, `to`, `not_to`, `equal`, `contain`, `have_length`, `start_with`, `end_with`, `satisfy`; matchers `be_true`, `be_false`, `be_none`.
- **`std/fiber`** — crash containment: type `crashed`; function `contain`.
- **`std/io`** — standard streams: `stdin`, `read_line`, `write`, `write_err`.
- **`std/json`** — JSON codec: types `json_null`, `parse_failure`; functions `decode`, `encode`.
- **`std/list`** — lazy sequences, consumers, and map helpers: adapters `map`, `select`, `reject`, `take`, `drop`, `zip`, `cycle`, `repeat`, `iterate`, `naturals`, `spread`, `tie`; consumers `to_list`, `fold`, `each`, `sum`, `min`, `max`, `mean`, `count`, `find`, `first`, `last`, `all?`, `any?`, `argmin`, `argmax`, `tally`, `group_by`, `index_by`; ordering/combining `sort`, `sort_by`, `to_sorted`, `reverse`, `concat`; map helpers `to_h`, `transform_keys`, `transform_values`; cursor protocol `iter`, `next`, `yield`, `step`, `cursor`, `sorted`.
- **`std/math`** — `random`, `round`, `sqrt`.
- **`std/net`** — TCP and TLS sockets: types `failure` (`closed`, `unavailable`, `unreachable`, `untrusted`), `listener`, `conn`; functions `listen`, `port`, `accept`, `dial`, `dial_tls`, `secured`, `read`, `read_bytes`, `write`, `peer`, `close_conn`, `close_listener`, `or_exit`.
- **`std/net/http`** — HTTP/1.1 server and parser: types `request`, `response`, `turn`, `stopped`, `bad_request`; helpers `ok`, `text_page`, `html_page`, `page`, `not_found`, `respond`, `reply`, `stop`, `parsed`, `rendered`, `serve_once`, `serve_until`, `serving`.
- **`std/os`** — files, processes, environment, and entropy: types `process`, `failure` (`file_not_found`, `not_started`, `unreadable`, `unwritable`); functions `args`, `env`, `exit`, `exists`, `is_dir`, `list_dir`, `make_dir`, `read_file`, `read_bytes`, `write_file`, `modified`, `run`, `start`, `kill`, `random_bytes`, `cannot_read`, `or_exit`.
- **`std/p256`** — ECDSA P-256 verification: `verified?`.
- **`std/path`** — path manipulation: `basename`, `dirname`, `extension`, `stem`, `join`.
- **`std/pool`** — bounded resource pools for fibers: type `pool`; functions `make`, `take`, `give`, `with`.
- **`std/prop`** — property-based testing with integrated rose-tree shrinking: types `settings`, `falsified`; generators `int`, `int_between`, `bool`, `char`, `ascii`, `text`, `list_of`, `constant`, `one_of`, `map`, `map2`, `map3`, `such_that`, `and_then`; runners `config`, `check`, `for_all`, `for_all_n`.
- **`std/regexp`** — regular expressions: types `pattern`, `hit`, `bad_pattern`; functions `to_pattern`, `match?`, `find`, `find_all`, `match_at`, `matches`, `groups`, `replace_all`, `split`.
- **`std/render`** — value rendering: `to_string`.
- **`std/sha256`** — hashing and key derivation: `digest`, `hex`, `hmac`, `pbkdf2`.
- **`std/spec`** — structured test suites: type `failed`; functions `describe`, `context`, `it`, `given`, `before`, `after`, `around`.
- **`std/text`** — strings, bytes, spans, and parsing: type `span`; functions `split`, `join`, `trim`, `slice`, `chars`, `bytes`, `to_bytes`, `utf8`, `char_code`, `from_code`, `to_int`, `to_float`, `starts_with?`, `ends_with?`, `uppercase`, `lowercase`, `pad_start`, `pad_end`, `replace`, `append`, `to_span`, `find2`, `find2_below`, `span_to`, `span_to_below`, `number_span`.
- **`std/time`** — clock and timers: `now`, `sleep`.

## cli

```text
kanso run <file|dir> [--interp] [-- <args>...]     compile and run; --interp uses the oracle
kanso play <file> [--interp] [-- <args>...]        run a single play file (std imports only)
kanso check <file|dir>                             type- and canonical-check without running
kanso derived <file|dir>                           print declarations generated by derive lines
kanso test <file|dir> [--seed <n>|--replay <n>] [--virtual-time]
                                                   run test_* constants in *_test.kso files;
                                                   --virtual-time runs sleep on a virtual clock
kanso build <file|dir> [--release|--counters|--wasm]
                                                   emit a native binary or --wasm browser module
kanso repl                                         interactive session (:help for directives)
kanso lsp                                          language server over stdin/stdout
kanso guide [topic|--topics]                       print this reference or one topic section
kanso install <dir> [--from owner/repo@branch]     resolve hako imports and write hako.lock
kanso list <dir>                                   show locked hakos and newer upstream tags
kanso update <dir> [owner/repo]                    advance release pins in hako.lock
```

Environment variables:

- `KANSO_COUNTERS=1` — print deterministic compiler or runtime allocation and thunk counters to stderr.
- `KANSO_NOW=<ms>` — fix `time/now` (or the starting clock under `kanso test --virtual-time`).
- `KANSO_SEED=<int>` — fix the seed for `math/random` and `std/prop`.
- `KANSO_HAKO=<dir>` — override the hako package cache directory (default `~/.hako`).
