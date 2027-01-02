use crate::ast::*;
use crate::hash::Map as HashMap;

mod builtins;
mod facts;
mod notes;
mod numbers;
mod set;

pub use builtins::*;
use facts::*;
use notes::*;
use numbers::*;
pub use set::*;
// `ast` names a `REFUSED` of its own, and a glob does not choose between them.
pub use set::REFUSED;

pub struct Inference {
    /// Every declaration's argument sets, end to end, with `param_starts`
    /// saying where each one begins. A `Vec<Set>` apiece was one heap block
    /// per declaration for one to three `u16`, and `Set` is a `u16`. Read it
    /// through `param` rather than by index.
    params: Vec<Set>,
    /// One more entry than there are declarations, so a declaration's slice is
    /// always `params[starts[i]..starts[i + 1]]`.
    param_starts: Vec<u32>,
    /// per fn-decl index: return set
    pub returns: Vec<Set>,
    /// per fn-decl index: what the IO it does hands on, where it does any
    yields: Vec<Set>,
    /// per type index, per field: joined set seen at construction sites
    pub type_fields: Vec<Vec<Set>>,
    /// Where a none or a zero divisor's answer is known to arrive; see
    /// `MISS` and `ZERO`.
    pub arrivals: crate::hash::Set<Arrival>,
    /// Beside each `Outcome::Unfit` arrival, what the operand is. Beside each
    /// `Outcome::Named` one, the bits nothing there takes, and
    /// `RUN` where what arrives is an effect nobody opened. That is refused as
    /// one, and what it would hand over has not arrived.
    pub untaken: HashMap<Arrival, Set>,
    /// The type each of those bits names, by its index in the program.
    pub named: Vec<u32>,
    /// What a call written out in full answers, where that is a record, by the
    /// declaration it stands in and the place its name is written.
    pub told: HashMap<(usize, crate::diag::Span), String>,
    /// The functions something names without calling, so a call can reach one
    /// through a value. That call hands over boxed words, and no parameter of
    /// theirs may ask for anything else.
    handed_out: crate::hash::Set<String>,
    /// Beside an `Outcome::Unfit` arrival caused by calling a tracked callback
    /// (named function, builtin, partial, or lambda), which callee rejected the
    /// argument and at which parameter position.
    pub unfit_callees: HashMap<Arrival, UnfitCallee>,
}

/// The concrete callee that rejected an argument passed through a callback
/// parameter or forwarded to one.
#[derive(Clone)]
pub enum UnfitCallee {
    Named { name: String, arity: usize, pos: usize },
    Builtin { name: String, pos: usize },
    Lambda { decl: usize, span: crate::diag::Span, pos: usize },
    Arity { name: Option<String>, expected: usize, got: usize },
}

/// An outcome the checker asks somebody to take.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// a none
    Missing,
    /// what `/` and `%` answer for a zero divisor
    ZeroDivisor,
    /// a number, a string or a bool that no arm written for its kind takes
    Unlisted,
    /// a value of a kind its operator or its builtin never takes, or a pair an
    /// operator never orders
    Unfit,
    /// a type of the program's own; `Inference::untaken` says which
    Named,
}

/// What an index hands its base to, as an `Arrival` names it.
pub const INDEXED: &str = "[]";

/// Where an answer goes that nothing reads, as an `Arrival` names it: a line
/// of a body, and the `_` of a `.>` step.
pub const DROPPED: &str = "_";

/// A place a value is handed to something: a declaration by index, the
/// operator or the name called and where it is written, and which operand or
/// argument. The name is part of it because a pass that fuses two calls gives
/// both of the calls it writes one span.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Arrival {
    pub decl: u32,
    pub at: crate::diag::Span,
    called: u32,
    pos: u8,
    pub outcome: Outcome,
}

impl Arrival {
    pub fn new(
        decl: u32,
        called: &str,
        at: crate::diag::Span,
        pos: usize,
        outcome: Outcome,
    ) -> Arrival {
        let called = called.bytes().fold(0u32, |h, b| h.wrapping_mul(31) ^ u32::from(b));
        Arrival { decl, at, called, pos: pos.min(255) as u8, outcome }
    }
}

impl Inference {
    /// Whether something names `name` without calling it.
    pub fn handed_out(&self, name: &str) -> bool {
        self.handed_out.contains(name)
    }

    /// The set inferred for one parameter of one declaration.
    pub fn param(&self, decl: usize, at: usize) -> Set {
        self.params[self.param_starts[decl] as usize + at]
    }

    /// What a call of one declaration gives the line it stands on: what it
    /// returns, or what its IO hands on.
    pub fn answer(&self, decl: usize) -> Set {
        match self.returns[decl] {
            does if does & DESC != 0 => (does & !EFFECT) | self.yields[decl],
            only_computes => only_computes,
        }
    }
}

struct Ctx<'a> {
    /// Whether this pass records checker-only diagnostics (owed, unlisted,
    /// turned_down, arrivals, untaken, told). Codegen passes `false` and only
    /// consumes `params`, `returns`, `type_fields`, and `handed_out`.
    for_check: bool,
    /// The string-literal constants, for the literal test a call makes on
    /// each arm of the group it reaches (`arm_can_run`).
    consts: HashMap<&'a str, &'a str>,
    /// Whether a list or a map in this program may hold a cell nobody has
    /// forced: it binds something lazily, and that binding can be stored
    /// unread, or a constant mentions itself, and the mention is stored as one.
    /// A read off a container then answers a cell. No other program pays for
    /// asking.
    cells_in_containers: bool,
    /// What the body of the lambda walked last can answer. A call reads it
    /// straight after its arguments, so for a lambda written as the last
    /// argument it is that lambda's answer; see `folded`.
    lambda_answer: Set,
    program: &'a Program,
    demand: crate::demand::DemandInfo<'a>,
    /// (name, arity) of the decl currently being walked, for lazy-bind lookup.
    current: (&'a str, usize),
    /// Which function is being evaluated, so a read of somebody's return set
    /// can record who wanted it.
    current_index: usize,
    /// For each function, the functions that have read its return set. A
    /// return that widens only ever changes the answer of a function that
    /// asked for it.
    /// Who to wake when a declaration's answer changes, as a bitset: one row
    /// of `reader_words` u64 per declaration, the row's bit `r` set when `r`
    /// reads it. A `HashSet<usize>` apiece was 1,072 of the front end's
    /// allocation blocks, and waking cloned one to release the borrow.
    readers: Vec<u64>,
    reader_words: usize,
    /// One row, copied out so the wake loop can take `ctx` mutably. Kept
    /// between wakes, so it allocates once.
    reader_scratch: Vec<u64>,
    /// Functions to visit next round. A field of a declared type widening can
    /// reach any function through pattern binding, so that one blankets.
    dirty_next: Vec<bool>,
    /// The current round's work list. It lives here rather than in the loop
    /// so a change can wake a reader the walk has not reached yet, and that
    /// reader runs in this round instead of costing a whole extra one.
    dirty: Vec<bool>,
    /// Per declared type, the functions whose patterns destructure it — see
    /// `field_readers`. A field's set growing wakes these and nothing else.
    field_readers: Vec<Vec<usize>>,
    /// The arms a (name, arity) dispatches over, as a half-open range into
    /// `group_members`. A range is two words and copies, so a call site can
    /// take one and leave `ctx` free to be borrowed mutably while it walks
    /// the arms — where holding the group itself meant cloning its `Vec` on
    /// every call the pass inferred, 2,693 heap blocks on `lib/json`.
    groups: HashMap<(&'a str, usize), (u32, u32, u32)>,
    group_members: Vec<usize>,
    /// By position in `group_members`: whether a call never reaches that arm.
    /// Dispatch takes the first arm that matches, so once an arm whose every
    /// parameter is a binder has been passed, a later arm runs only for a
    /// none or a `done` it names. A module's own arms stand ahead of an import's of
    /// the same name in a bare call, and the import's arm behind the module's
    /// own `fn id_of n` never answers (#2473). It depends on the declarations
    /// alone, so it is worked out once here rather than per call per round.
    passed_over: Vec<bool>,
    /// What a desc-valued local would yield to a bind, tracked through one
    /// binding level so `x = os/read_file p` then `x . f` gives f the STR.
    yields: HashMap<&'a str, Set>,
    /// What each `effect x` written in the program was handed, by the
    /// declaration it stands in and the place its name is written. `effect x`
    /// answers a description whatever `x` is, so only this says what running
    /// that description hands on. A step of a chain written as a lambda is here
    /// too, by the place the lambda is written, with what its body answers:
    /// `(_ -> r)` hands on the `r` the body can see, and a yield is asked for
    /// where nothing in scope can. A call to a name the declaration binds is
    /// here by the place that name is written, for the same reason.
    boxed: HashMap<(usize, crate::diag::Span), Set>,
    type_names: HashMap<&'a str, usize>,
    /// A 256-bit necessary condition for `type_names` holding a name, so the
    /// common answer — no — costs a byte load and a bit test instead of a
    /// hash. Every identifier in a body asks that map, and it is a type only
    /// where the program constructs or names one: 4,229 of 4,847 asks on the
    /// module corpus miss, and 13,936 of 16,546 on the entry corpus. The slot
    /// is `tn_slot`, which both sides call, so the two cannot disagree.
    type_name_slots: [u64; 4],
    params: Vec<Set>,
    param_starts: Vec<u32>,
    /// Per parameter, beside `params`: the bits an arm EARLIER in its group
    /// takes first at that position, so they never arrive here. Dispatch is
    /// in source order, so `held none` answers every none handed to `held` and
    /// the arm below it sees a string. Without this the arm below inherits the
    /// none it can never be given, and hands it back as its own answer, all
    /// the way down to whatever the caller did with it.
    shadow: Vec<Set>,
    returns: Vec<Set>,
    /// Per declaration: what a description this one answers hands the
    /// continuation bound to it. `returns` says what calling it produces;
    /// this says what running that produces, and the two are different
    /// questions for every effect wrapper in `lib`. Grows monotonically
    /// beside `returns` and wakes the same readers.
    decl_yields: Vec<Set>,
    type_fields: Vec<Vec<Set>>,
    changed: bool,
    /// What the enclosing `if`s have established about the reads under them,
    /// innermost last; see `Fact`.
    facts: Vec<Fact<'a>>,
    arrivals: crate::hash::Set<Arrival>,
    untaken: HashMap<Arrival, Set>,
    /// What each group's parameters owe, by the row `groups` names third.
    owed: Vec<crate::owed::Owed>,
    /// Unconditional calls `f ... x ...` inside each group (by row) where `f`
    /// and `x` are parameters of that group.
    param_calls: HashMap<u32, Vec<crate::owed::ParamCall>>,
    /// Whether any operand has been noted as one its operator never takes.
    unfit: bool,
    /// Beside an `Outcome::Unfit` arrival at a higher-order call, which
    /// concrete callee rejected the argument.
    unfit_callees: HashMap<Arrival, UnfitCallee>,
    /// Whether some type of the program is built on a number or a string, so a
    /// record may be one.
    stands_for_a_value: bool,
    outcomes: crate::outcomes::Outcomes,
    /// What a call to the shipped library with every argument written out
    /// answers, by the declaration it stands in and the place its name is
    /// written; see `written_out`. The interpreter is made for the first one.
    settled: HashMap<(usize, crate::diag::Span), Option<Set>>,
    oracle: Option<crate::eval::Interp<'a>>,
    told: HashMap<(usize, crate::diag::Span), String>,
    /// By group and parameter position, the outcomes nothing in the group
    /// handles there. The third word of a `groups` value is where a group's
    /// row starts.
    turned_down: Vec<Set>,
    /// By group and parameter position, in the rows `turned_down` uses, the
    /// kinds that position's arms take only as written values. Empty where no
    /// group in the program has one.
    unlisted: Vec<Set>,
    /// By parameter, the outcomes a body hands back to its caller.
    returned: crate::outcomes::Returned,
    /// By call, what its arguments are that it hands back, and which of the
    /// group's first 64 arms are answered by that alone, or not run by it.
    handed: HashMap<(usize, crate::diag::Span), (Set, u64)>,
    /// The functions something names without calling, and whether one went
    /// where its calls cannot be followed (`called_by_anyone`).
    handed_out: HashMap<&'a str, bool>,
    /// By parameter, the callees a call may hand it. A call through the
    /// parameter is then a call of each of them, with these arguments.
    holds: HashMap<u32, Vec<Callee<'a>>>,
    /// The parameters of the declaration being walked that `holds` has an
    /// entry for, each by where its binding sits in the environment. A name
    /// is one of them only where the latest binding of it is that one.
    holding: Vec<(u32, u32)>,
    /// Cached return sets of lambdas evaluated in their defining environments,
    /// keyed by `(decl_index, lambda_span)`.
    lambda_answers: HashMap<(usize, crate::diag::Span), Set>,
    /// Cached `owed` vectors for lambdas passed as callbacks.
    lambda_owed: HashMap<(usize, crate::diag::Span), Vec<crate::owed::Owed>>,
    /// One bit per parameter slot: set when an untracked function value may
    /// reach that parameter (or its declaration escaped via `called_by_anyone`).
    unknown_holds: Vec<u64>,
    /// Allocation sites of records that hold function-valued fields, keyed by
    /// `(decl_index, ctor_span, type_index)` -> `site_id`. Empty when no record
    /// in the program stores a function, keeping zero overhead on pure data code.
    record_sites: HashMap<(usize, crate::diag::Span, usize), u32>,
    /// Per `(site_id, field_index)`, the concrete callees stored in that field.
    site_callees: HashMap<(u32, usize), Vec<Callee<'a>>>,
    /// Per `(site_id, field_index)`, set if an untracked function may be stored.
    site_unknown: crate::hash::Set<(u32, usize)>,
    /// For each `site_id`, its `type_index` in `program.types`.
    site_types: Vec<usize>,
    /// For each `site_id`, the declarations that read a field of it and must
    /// wake when `site_callees` grows.
    site_readers: Vec<Vec<usize>>,
    /// For each `site_id`, set if the record escaped into a list, map, nested
    /// record, or untracked call so its stored callbacks must be checked with TOP.
    site_escaped: Vec<bool>,
    /// By parameter slot, the record `site_id`s that may reach that parameter.
    param_records: HashMap<u32, Vec<u32>>,
    /// By declaration index, the record `site_id`s its body may return.
    return_records: HashMap<usize, Vec<u32>>,
    /// By `(decl_index, span)`, the record `site_id`s returned by a block or
    /// beta-reduced lambda.
    block_records: HashMap<(usize, crate::diag::Span), Vec<u32>>,
    /// In the current declaration: `(env_slot, site_ids)` for bindings holding
    /// tracked callback-bearing records.
    local_records: Vec<(u32, Vec<u32>)>,
    /// In the current declaration: `(env_slot, callees, has_unknown)` for
    /// locals bound to a field read (`f = a.eat`) or copied from one.
    local_callees: Vec<(u32, Vec<Callee<'a>>, bool)>,
}

/// A concrete function value tracked through a parameter.
#[derive(Clone, Copy)]
enum Callee<'a> {
    Named(&'a str),
    Lambda {
        decl: usize,
        params: &'a [(String, crate::diag::Span)],
        body: &'a Expr,
        span: crate::diag::Span,
    },
    Partial {
        name: &'a str,
        bound: u8,
    },
    Unknown,
}

impl PartialEq for Callee<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Callee::Named(a), Callee::Named(b)) => a == b,
            (
                Callee::Lambda { decl: d1, span: s1, .. },
                Callee::Lambda { decl: d2, span: s2, .. },
            ) => d1 == d2 && s1 == s2,
            (Callee::Partial { name: a, bound: b1 }, Callee::Partial { name: b, bound: b2 }) => {
                a == b && b1 == b2
            }
            (Callee::Unknown, Callee::Unknown) => true,
            _ => false,
        }
    }
}

impl Eq for Callee<'_> {}

/// A function read as a value: a concrete callee, or a parameter that holds some.
#[derive(Clone, Copy)]
enum Function<'a> {
    Callee(Callee<'a>),
    Parameter(u32),
}

impl<'a> Ctx<'a> {
    fn types(&self) -> Held<'_, 'a> {
        Held { fields: &self.type_fields, names: &self.type_names, outcomes: &self.outcomes }
    }

    fn without_field(&self, set: Set, field: &str) -> Set {
        without_field(self.program, &self.type_names, &self.outcomes.named, set, field)
    }
}

/// Each type by the names it is written under. The loader enrolls an import's
/// types under their short names too, so `step` is `list/step`.
fn type_names(program: &Program) -> HashMap<&str, usize> {
    let mut names: HashMap<&str, usize> =
        program.types.iter().enumerate().map(|(i, t)| (t.name.as_str(), i)).collect();
    for t in program.types.iter().filter(|t| t.synthetic && !crate::ast::has_slash(&t.name)) {
        let Some(origin) = &t.origin else { continue };
        if let Some(&at) = names.get(origin.as_str()) {
            names.insert(t.name.as_str(), at);
        }
    }
    names
}

/// What compiling actually did, as opposed to what it wrote. Emitted text
/// measures the product; these count the process — the fixpoint rounds and
/// the expression visits that produce it.
pub mod work {
    use std::cell::Cell;
    thread_local! {
        static ROUNDS: Cell<u64> = const { Cell::new(0) };
        static VISITS: Cell<u64> = const { Cell::new(0) };
        static PASSES: Cell<u64> = const { Cell::new(0) };
    }
    pub fn reset() {
        ROUNDS.with(|c| c.set(0));
        VISITS.with(|c| c.set(0));
        PASSES.with(|c| c.set(0));
    }
    /// One whole-program inference. Rounds and visits say what a pass costs;
    /// this says how many the front end asks for, which is the number a new
    /// diagnostic can raise without either of the others moving.
    pub fn pass() {
        PASSES.with(|c| c.set(c.get() + 1));
    }
    pub fn passes() -> u64 {
        PASSES.with(Cell::get)
    }
    pub fn round() {
        ROUNDS.with(|c| c.set(c.get() + 1));
    }
    pub fn visit() {
        VISITS.with(|c| c.set(c.get() + 1));
    }
    /// (fixpoint rounds, expression visits)
    pub fn taken() -> (u64, u64) {
        (ROUNDS.with(Cell::get), VISITS.with(Cell::get))
    }
}

/// Which functions can be affected when a declared type's field set grows.
///
/// Only a `Pattern::Ctor` reads `type_fields` — destructuring `(cell v)` is
/// what turns a field's accumulated set into a binding — so the answer is
/// static: every function whose patterns, in its head or anywhere in its body,
/// destructure that type. Before this index existed a field growing marked
/// EVERY function dirty, and lib/json spent three extra full sweeps of 407
/// functions to let seven of them move.
/// Where a name sits in the type-name filter. First byte, last byte and
/// length — the three the miss distribution separates on. Whole-name hashing
/// rejects 94.5% of the module corpus's misses against this one's 91.5% and
/// costs a walk of the name to do it, which is the hash this test exists to
/// avoid. An empty name takes slot 0 like any other, so the builder and the
/// reader agree by construction rather than by a matching guard.
#[inline]
fn tn_slot(name: &str) -> usize {
    let b = name.as_bytes();
    match b.is_empty() {
        true => 0,
        false => {
            (b[0] as usize).wrapping_add((b[b.len() - 1] as usize) * 7).wrapping_add(b.len() * 13)
                & 255
        }
    }
}

/// The filter over a set of type names. Public so a spec can build one from
/// the same names the compiler does and check it admits every one of them.
pub fn type_name_slots<'a>(names: impl Iterator<Item = &'a str>) -> [u64; 4] {
    let mut out = [0u64; 4];
    for name in names {
        let h = tn_slot(name);
        out[h >> 6] |= 1u64 << (h & 63);
    }
    out
}

/// Whether `name` could be in a map whose filter is `slots`. A false answer
/// is proof of absence; a true answer still needs the map.
#[inline]
pub fn may_be_type(slots: &[u64; 4], name: &str) -> bool {
    let h = tn_slot(name);
    slots[h >> 6] & (1u64 << (h & 63)) != 0
}

/// The declared types, by name and in order.
type Types<'a> = (&'a HashMap<&'a str, usize>, &'a [crate::ast::TypeDecl]);

fn ctor_types(pat: &Pattern, types: Types<'_>, out: &mut Vec<usize>) {
    if let Pattern::Ctor { ty, fields, .. } = pat {
        if let Some(&i) = types.0.get(ty.as_str()) {
            out.push(i);
        }
        for field in fields {
            ctor_types(field, types, out);
        }
    }
}

fn stmt_ctor_types(stmt: &Stmt, types: Types<'_>, out: &mut Vec<usize>) {
    match stmt {
        Stmt::Bind { pattern, expr } => {
            ctor_types(pattern, types, out);
            expr_ctor_types(expr, types, out);
        }
        Stmt::Expr(expr) => expr_ctor_types(expr, types, out),
    }
}

fn expr_ctor_types(expr: &Expr, types: Types<'_>, out: &mut Vec<usize>) {
    match expr {
        Expr::Block(stmts, _) => {
            for stmt in stmts {
                stmt_ctor_types(stmt, types, out);
            }
        }
        Expr::Field { name, .. } => {
            let holds = |t: &crate::ast::TypeDecl| t.fields.iter().any(|(f, ..)| f == name);
            out.extend((0..types.1.len()).filter(|&i| holds(&types.1[i])));
        }
        Expr::App { head, args, piped: false, .. } if args.len() == 1 => {
            if let Expr::Ident(g, _, _) = head.as_ref() {
                if let Some(field) = crate::ast::getter_field(g) {
                    let holds =
                        |t: &crate::ast::TypeDecl| t.fields.iter().any(|(f, ..)| f == field);
                    out.extend((0..types.1.len()).filter(|&i| holds(&types.1[i])));
                }
            }
        }
        _ => {}
    }
    crate::for_each_child(expr, |child| expr_ctor_types(child, types, out));
}

fn field_readers(program: &Program, type_names: &HashMap<&str, usize>) -> Vec<Vec<usize>> {
    let types = (type_names, program.types.as_slice());
    let mut readers = vec![Vec::new(); program.types.len()];
    for (i, decl) in program.fns.iter().enumerate() {
        let mut seen = Vec::new();
        for pattern in &decl.params {
            ctor_types(pattern, types, &mut seen);
        }
        for stmt in &decl.body {
            stmt_ctor_types(stmt, types, &mut seen);
        }
        seen.sort_unstable();
        seen.dedup();
        for ty in seen {
            readers[ty].push(i);
        }
    }
    readers
}

pub fn infer(program: &Program) -> Inference {
    infer_with(program, true).0
}

/// Type inference for codegen: computes identical `params`, `returns`,
/// `type_fields`, and `handed_out` without spending time or memory on
/// checker-only tables (`owed`, `unlisted`, `turned_down`, `arrivals`,
/// `untaken`, `told`), and returns the `DemandInfo` already computed so
/// codegen does not run `demand::analyze` a second time.
pub fn infer_for_codegen(program: &Program) -> (Inference, crate::demand::DemandInfo<'_>) {
    infer_with(program, false)
}

fn infer_with(program: &Program, for_check: bool) -> (Inference, crate::demand::DemandInfo<'_>) {
    work::pass();
    // The arms of each dispatch group, as one flat vector and a range apiece.
    // The range table is what the fixpoint reads; the per-group `Vec` this
    // used to build on the way to it was 529 allocation blocks that existed
    // only to be flattened on the next line. The counting pass of #1161: count
    // per group, turn the counts into starts, then place each declaration at
    // its group's cursor. Arms come out in declaration order either way.
    let mut groups: HashMap<(&str, usize), (u32, u32, u32)> =
        HashMap::with_capacity_and_hasher(program.fns.len(), Default::default());
    for decl in &program.fns {
        groups.entry((decl.name.as_str(), decl.params.len())).or_insert((0, 0, 0)).1 += 1;
    }
    let mut at = 0;
    // `caught_at` runs alongside: one Set per parameter position per group,
    // and a group's arity is the second half of its own key.
    let mut caught_at = 0;
    for (key, slot) in groups.iter_mut() {
        let count = slot.1;
        *slot = (at, at, caught_at);
        at += count;
        caught_at += key.1 as u32;
    }
    let mut group_members: Vec<usize> = vec![0; program.fns.len()];
    for (i, decl) in program.fns.iter().enumerate() {
        let slot = groups
            .get_mut(&(decl.name.as_str(), decl.params.len()))
            .expect("every group was counted");
        group_members[slot.1 as usize] = i;
        slot.1 += 1;
    }
    // Dispatch tries the most specific arm first, wherever it is written, and
    // what the arms above one take is read in that order. A `string` arm in a
    // file under the catch-all's read as an arm nothing reaches, its answer
    // was left out of the group's, and native did arithmetic on the text.
    let weight = |&i: &usize| -> usize {
        program.fns[i].params.iter().map(|p| [3, 2, 0][p.rank() as usize]).sum()
    };
    for &(start, end, _) in groups.values() {
        let arms = &mut group_members[start as usize..end as usize];
        if arms.len() > 1 && !arms.is_sorted_by_key(|i| std::cmp::Reverse(weight(i))) {
            arms.sort_by_key(|i| std::cmp::Reverse(weight(i)));
        }
    }
    let mut passed_over = vec![false; program.fns.len()];
    for &(start, end, _) in groups.values() {
        let mut caught_all = false;
        for (k, passed) in
            passed_over.iter_mut().enumerate().take(end as usize).skip(start as usize)
        {
            let params = &program.fns[group_members[k]].params;
            if caught_all && params.iter().all(|p| pattern_catches(p) == 0) {
                *passed = true;
                continue;
            }
            caught_all |=
                params.iter().all(|p| matches!(p, Pattern::Var(..) | Pattern::Wildcard(_)));
        }
    }
    let type_names = type_names(program);
    let type_name_slots = type_name_slots(type_names.keys().copied());
    let outcomes = crate::outcomes::Outcomes::of(program, &type_names, &groups, &group_members);
    let field_readers = field_readers(program, &type_names);
    // A row of bits per declaration, rounded up to whole words.
    let reader_words = program.fns.len().div_ceil(64).max(1);
    // Where each declaration's argument sets begin in the flat vector below,
    // with a final entry so the last declaration's slice reads the same way as
    // every other one's.
    let mut param_starts: Vec<u32> = Vec::with_capacity(program.fns.len() + 1);
    let mut at = 0u32;
    for d in &program.fns {
        param_starts.push(at);
        at += d.params.len() as u32;
    }
    param_starts.push(at);
    // An earlier arm settles a position only when its OTHER positions accept
    // anything: `f 1 none` catches a none at position two for a 1 alone, so
    // it says nothing about what the arm below it can be handed there.
    let mut shadow: Vec<Set> = vec![0; at as usize];
    // WHAT AN ARM TAKES IS A RUNNING TOTAL, so each arm reads what the arms
    // above it have taken and then folds in its own, rather than re-deriving
    // the union from the top of the group. Asking it afresh per position read
    // every earlier arm's whole parameter list once per position of the arm
    // being answered, which is the group's length times two arities of work
    // for an answer that grows by one arm at a time.
    //
    // And whether an arm settles a position does not depend on the position
    // except in one way: it settles pos when every OTHER parameter accepts
    // anything. So count the parameters that do not, once per arm. None of
    // them and it settles everywhere; exactly one and it settles only there;
    // two or more and it settles nowhere.
    //
    // A GROUP OF ONE IS SKIPPED WHOLE, and that is what makes the running
    // total pay. Most groups are one arm: they shadow nothing, their entries
    // are the zeros the vector already holds, and the first cut of this loop
    // counted their parameters anyway — which cost 294,981 instructions more
    // than the derivation it replaced, because the work it saves is in the
    // groups nobody has and the work it adds is in the groups everybody has.
    // The first arm of a real group reads zeros for the same reason, and the
    // last one's contribution is read by nobody below it.
    let mut taken: Vec<Set> = Vec::new();
    // the same question asked of a literal zero, for a division by the name
    let mut zeros: Vec<bool> = Vec::new();
    let mut zero_taken = vec![false; shadow.len()];
    for (start, end, _) in groups.values().copied() {
        let (start, end) = (start as usize, end as usize);
        if end - start < 2 {
            continue;
        }
        taken.clear();
        taken.resize(program.fns[group_members[start]].params.len(), 0);
        zeros.clear();
        zeros.resize(taken.len(), false);
        for (k, &i) in group_members[start..end].iter().enumerate() {
            let params = &program.fns[i].params;
            if k > 0 {
                let at = param_starts[i] as usize;
                for (pos, held) in taken.iter().enumerate().take(params.len()) {
                    shadow[at + pos] = *held;
                    zero_taken[at + pos] = zeros[pos];
                }
            }
            if k + 1 == end - start {
                break;
            }
            let mut loose = 0usize;
            let mut only = usize::MAX;
            for (q, pat) in params.iter().enumerate() {
                if !matches!(pat, Pattern::Var(..) | Pattern::Wildcard(..)) {
                    loose += 1;
                    only = q;
                }
            }
            if loose == 0 {
                for (pos, pat) in params.iter().enumerate() {
                    taken[pos] |= pattern_catches(pat);
                }
            } else if loose == 1 {
                taken[only] |= pattern_catches(&params[only]);
                taken[only] |= outcomes.caught(&params[only], &type_names);
                zeros[only] |=
                    matches!(&params[only], Pattern::IntLit(n, _) if num_traits::Zero::is_zero(n));
            }
        }
    }
    let mut turned_down: Vec<Set> = Vec::new();
    let mut returned = crate::outcomes::Returned::default();
    if !outcomes.named.is_empty() {
        let mut taken: Vec<Set> = vec![0; caught_at as usize];
        for (key, &(start, end, base)) in groups.iter() {
            for &i in &group_members[start as usize..end as usize] {
                for (pos, pat) in program.fns[i].params.iter().enumerate().take(key.1) {
                    taken[base as usize + pos] |= outcomes.taken(pat, &type_names);
                }
            }
        }
        let refusals = crate::outcomes::Refusals {
            program,
            groups: &groups,
            members: &group_members,
            starts: &param_starts,
            shadow: &shadow,
            taken,
            without_field: &|set, field| {
                without_field(program, &type_names, &outcomes.named, set, field)
            },
        };
        returned = crate::outcomes::Returned::of(&refusals, &type_names, &outcomes);
        if for_check {
            turned_down = refusals.solve();
        }
    }
    let unlisted = if for_check {
        unlisted(program, &groups, &group_members, &passed_over, &type_names, caught_at as usize)
    } else {
        Vec::new()
    };
    let demand = crate::phase::watched("infer/demand", || crate::demand::analyze(program));
    let names_itself = |d: &crate::ast::FnDecl| {
        fn mentions(expr: &Expr, name: &str) -> bool {
            if let Expr::Ident(n, _, _) | Expr::Partial(n, _) = expr {
                if n == name {
                    return true;
                }
            }
            crate::any_child(expr, |c| mentions(c, name))
        }
        d.params.is_empty() && d.body.iter().any(|stmt| mentions(stmt.expr(), &d.name))
    };
    let cells_in_containers = demand.lazy_bind_count() != 0 || program.fns.iter().any(names_itself);
    let owed_info = if for_check {
        crate::phase::watched("infer/owed", || {
            let arms = crate::owed::Arms {
                program,
                groups: &groups,
                members: &group_members,
                demand: &demand,
                declared: &|ty| type_takes(ty, program, &type_names, 0),
            };
            crate::owed::owed(&arms, caught_at as usize)
        })
    } else {
        crate::owed::OwedInfo { owed: Vec::new(), param_calls: HashMap::default() }
    };
    let mut ctx = Ctx {
        for_check,
        consts: literal_consts(program),
        cells_in_containers,
        lambda_answer: TOP,
        program,
        demand,
        current: ("", 0),
        current_index: 0,
        readers: vec![0u64; program.fns.len() * reader_words],
        reader_words,
        reader_scratch: Vec::with_capacity(reader_words),
        dirty_next: vec![false; program.fns.len()],
        dirty: Vec::new(),
        field_readers,
        groups,
        group_members,
        passed_over,
        yields: HashMap::default(),
        boxed: HashMap::default(),
        type_names,
        type_name_slots,
        params: vec![0; program.fns.iter().map(|d| d.params.len()).sum()],
        param_starts,
        shadow,
        returns: vec![0; program.fns.len()],
        decl_yields: vec![0; program.fns.len()],
        type_fields: program.types.iter().map(|t| vec![0; t.fields.len()]).collect(),
        changed: true,
        facts: Vec::new(),
        arrivals: Default::default(),
        untaken: HashMap::default(),
        owed: owed_info.owed,
        param_calls: owed_info.param_calls,
        unfit: false,
        unfit_callees: HashMap::default(),
        stands_for_a_value: program.types.iter().any(|t| t.parent.is_some()),
        outcomes,
        settled: HashMap::default(),
        oracle: None,
        told: HashMap::default(),
        turned_down,
        unlisted,
        returned,
        handed: HashMap::default(),
        handed_out: HashMap::default(),
        holds: HashMap::default(),
        holding: Vec::new(),
        lambda_answers: HashMap::default(),
        lambda_owed: HashMap::default(),
        unknown_holds: vec![
            0u64;
            (program.fns.iter().map(|d| d.params.len()).sum::<usize>()).div_ceil(64)
        ],
        record_sites: HashMap::default(),
        site_callees: HashMap::default(),
        site_unknown: crate::hash::Set::default(),
        site_types: Vec::new(),
        site_readers: Vec::new(),
        site_escaped: Vec::new(),
        param_records: HashMap::default(),
        return_records: HashMap::default(),
        block_records: HashMap::default(),
        local_records: Vec::new(),
        local_callees: Vec::new(),
    };
    // seed: entry points (main, constants, tests) run with no arguments
    let mut rounds = 0;
    // The program outlives the context, so an arm's name is borrowed rather
    // than cloned: this loop runs once per function per round, and a round
    // count in the twenties turns a clone here into thousands of allocations
    // that only ever serve as a lookup key.
    let fns = &program.fns;
    let mut env = Env::default();
    let mut param_sets: Vec<Set> = Vec::new();
    // Every function is visited the first round; after that only the ones a
    // change can reach. Four fifths of the visits in a settled fixpoint find
    // nothing, and a visit costs a walk of the whole body.
    ctx.dirty = vec![true; fns.len()];
    // A round reads whatever earlier visits in the same round already wrote,
    // and the two flows want opposite orders: returns travel callee-to-caller,
    // params caller-to-callee. The first sweep runs callee-first so leaf
    // returns land before any caller asks; after that the direction
    // alternates, and each sweep carries one flow the whole way instead of
    // one hop per round.
    let (order, mentions, mention_starts) = callee_first(program);
    let floors = counter_floors(program, &mentions, &mention_starts);
    let lengths = handed_lengths(program, &mentions, &mention_starts);
    // `"{x}"` and `print x` call the render group on a value of any kind, and
    // neither is a call site this walk visits. So its parameters start at
    // every kind a value can be. Read from the explicit calls alone, a
    // `render/to_string 11` elsewhere proved the parameter an int, the
    // backend passed it as a raw word, and an interpolated record arrived as
    // its tag. A lazy cell is left
    // out, which the interpolation site forces before the call:
    // forcing in the dispatcher instead cost every render a call.
    for (i, decl) in fns.iter().enumerate() {
        if decl.name == "render/to_string" {
            for p in 0..decl.params.len() {
                let at = ctx.param_starts[i] as usize + p;
                ctx.params[at] |= TOP & !THUNK & !ctx.shadow[at];
            }
        }
    }
    while ctx.changed && rounds < 200 {
        ctx.changed = false;
        rounds += 1;
        work::round();
        let mut moved = 0usize;
        ctx.dirty_next.fill(false);
        let mut visited = 0usize;
        let forward = rounds % 2 == 1;
        let order_len = order.len();
        for step in 0..order_len {
            let i = order[if forward { step } else { order_len - 1 - step }];
            let decl = &fns[i];
            if !ctx.dirty[i] {
                continue;
            }
            visited += 1;
            ctx.current_index = i;
            ctx.current = (decl.name.as_str(), decl.params.len());
            ctx.yields.clear();
            env.clear();
            param_sets.clear();
            param_sets.extend_from_slice(
                &ctx.params[ctx.param_starts[i] as usize..ctx.param_starts[i + 1] as usize],
            );
            // An arm that takes a record apart may stand below one that took
            // the none, so only a getter says the field it reads can miss.
            let known = match crate::ast::getter_field(&decl.name) {
                Some(_) => !0,
                None => !KNOWN,
            };
            ctx.holding.clear();
            ctx.local_records.clear();
            ctx.local_callees.clear();
            for (at, (pattern, joined)) in decl.params.iter().zip(&param_sets).enumerate() {
                let param = ctx.param_starts[i] + at as u32;
                if joined & FN != 0
                    && matches!(pattern, Pattern::Var(..))
                    && ctx.holds.contains_key(&param)
                {
                    ctx.holding.push((env.0.len() as u32, param));
                }
                let sites = if !ctx.param_records.is_empty() {
                    ctx.param_records.get(&param).cloned().unwrap_or_default()
                } else {
                    Vec::new()
                };
                if sites.is_empty() {
                    bind_pattern(pattern, *joined, &ctx.types(), &mut env, known);
                } else {
                    bind_pattern_with_records(&mut ctx, pattern, *joined, &sites, &mut env, known);
                }
            }
            let mark = ctx.facts.len();
            ctx.facts.extend(floors[i].iter().map(|&(name, k)| Fact::NamedLower(name, k)));
            ctx.facts.extend(lengths[i].iter().map(|&(n, xs)| Fact::NamedLength(n, xs)));
            for (at, pattern) in decl.params.iter().enumerate() {
                if !zero_taken[ctx.param_starts[i] as usize + at] {
                    continue;
                }
                // A literal zero takes no `0.0`, so an arm for floats still
                // has one to answer for. A bare name may be handed one too,
                // and is let through: its set grows as the fixpoint runs, and
                // an arrival noted on an early round is never taken back.
                match pattern {
                    Pattern::Var(name, _) => ctx.facts.push(Fact::NamedNonZero(name)),
                    Pattern::Annotated { name, ty, .. } if ty == "int" => {
                        ctx.facts.push(Fact::NamedNonZero(name))
                    }
                    _ => {}
                }
            }
            let ret = eval_body(&mut ctx, &decl.body, &mut env);
            if let (crate::ast::ENTRY, Some(Stmt::Expr(line))) =
                (decl.name.as_str(), decl.body.last())
            {
                note_dropped(&mut ctx, crate::ast::last_line(line));
            }
            ctx.facts.truncate(mark);
            let mut widened = false;
            if ret | ctx.returns[i] != ctx.returns[i] {
                ctx.returns[i] = joined(ctx.returns[i], ret);
                ctx.changed = true;
                widened = true;
            }
            if !ctx.record_sites.is_empty() {
                if let Some(Stmt::Expr(tail)) = decl.body.last() {
                    let sites = expr_records(&ctx, tail, &env);
                    if !sites.is_empty() {
                        let entry = ctx.return_records.entry(i).or_default();
                        let before = entry.len();
                        for s in sites {
                            if !entry.contains(&s) {
                                entry.push(s);
                            }
                        }
                        if entry.len() != before {
                            ctx.changed = true;
                            widened = true;
                        }
                    }
                }
            }
            // A description's yield is a second answer, and it is asked of
            // the body's tail rather than of the body: `net/read c` returns a
            // description whichever bytes it hands over, so `returns` cannot
            // carry it. `ctx.yields` still holds this walk's locals, so the
            // tail reads them.
            //
            // Asked only of a description whose yield can still move: the walk
            // is not free, and a yield that has reached the top of its lattice
            // cannot grow again.
            if ret & DESC != 0 && ctx.decl_yields[i] != TOP {
                if let Some(Stmt::Expr(tail)) = decl.body.last() {
                    let y = desc_yield_of(&mut ctx, tail);
                    if y | ctx.decl_yields[i] != ctx.decl_yields[i] {
                        ctx.decl_yields[i] = joined(ctx.decl_yields[i], y);
                        ctx.changed = true;
                        widened = true;
                    }
                }
            }
            // One wake for both answers. They travel the same edges, and a
            // visit that widened each of them would otherwise walk the reader
            // bitset twice to reach the same declarations.
            if widened {
                moved += 1;
                wake_readers(&mut ctx, i);
            }
        }
        if std::env::var_os("KANSO_PHASES").is_some() {
            eprintln!("round {rounds}: {moved} moved of {visited} visited");
        }
        std::mem::swap(&mut ctx.dirty, &mut ctx.dirty_next);
    }
    let folded = |set: &mut Set| {
        *set &= !(KNOWN | RUN);
        if *set & NAMED != 0 {
            *set = (*set & !NAMED) | REC;
        }
    };
    ctx.returns.iter_mut().for_each(folded);
    ctx.type_fields.iter_mut().flatten().for_each(folded);
    (
        Inference {
            params: ctx.params,
            param_starts: ctx.param_starts,
            returns: ctx.returns,
            yields: ctx.decl_yields,
            type_fields: ctx.type_fields,
            arrivals: ctx.arrivals,
            untaken: ctx.untaken,
            named: ctx.outcomes.named,
            told: ctx.told,
            handed_out: ctx.handed_out.keys().map(|name| name.to_string()).collect(),
            unfit_callees: ctx.unfit_callees,
        },
        ctx.demand,
    )
}

/// Post-order over the call graph: every function lands after the functions
/// it mentions, so within a round the shared params and returns are already
/// fresh where the graph is acyclic, and a cycle costs rounds only for its
/// own knot.
fn callee_first(program: &Program) -> (Vec<usize>, Vec<usize>, Vec<u32>) {
    // The declarations sharing a name, as one flat vector and a range apiece.
    // `by_name.entry(..).or_default().push(i)` allocated a `Vec` per DISTINCT
    // name — 937 blocks for a table that is built once and only ever read.
    // Sorting the pairs groups the arms of a name together, and within a name
    // the indices stay ascending, which is the order the push loop gave them.
    let mut by_name: HashMap<&str, (u32, u32)> =
        HashMap::with_capacity_and_hasher(program.fns.len(), Default::default());
    for decl in &program.fns {
        by_name.entry(decl.name.as_str()).or_insert((0, 0)).1 += 1;
    }
    let mut at = 0;
    for slot in by_name.values_mut() {
        let count = slot.1;
        *slot = (at, at);
        at += count;
    }
    let mut members: Vec<usize> = vec![0; program.fns.len()];
    for (i, decl) in program.fns.iter().enumerate() {
        let slot = by_name.get_mut(decl.name.as_str()).expect("every name was counted");
        members[slot.1 as usize] = i;
        slot.1 += 1;
    }
    fn gather<'a>(expr: &'a Expr, names: &mut Vec<&'a str>) {
        if let Expr::Ident(n, _, _) | Expr::Partial(n, _) = expr {
            names.push(n.as_str());
        }
        crate::for_each_child(expr, |child| gather(child, names));
    }
    // One flat vector and a start per declaration, rather than a `Vec<usize>`
    // apiece. The loop below fills each declaration's slice completely before
    // moving to the next, so appending to the flat vector and recording where
    // each one began is the same walk with one allocation instead of four
    // hundred. #1140 did this to the dispatch table for the same reason.
    let mut flat: Vec<usize> = Vec::new();
    let mut starts: Vec<u32> = Vec::with_capacity(program.fns.len() + 1);
    // Outside the loop and cleared, rather than built inside it. The vector
    // holds borrowed names and dies at the end of each declaration, so a fresh
    // one per declaration was 1,367 allocation blocks for a buffer that is the
    // same size and shape every time round. Reused, it grows once to the
    // largest declaration and stays there.
    let mut names: Vec<&str> = Vec::new();
    // The buffer one step further on: the ranges those names resolve to, reused
    // for the same reason. The two stay separate on purpose. Asking `by_name`
    // from inside `gather` instead, so that this is the only buffer and the
    // names are never collected at all, measured 574,065 instructions WORSE on
    // the summed corpus — it is the same number of lookups either way, and
    // threading the table and the buffer down through the recursion costs more
    // than the one allocation it saves. Built, measured, reverted.
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for decl in &program.fns {
        names.clear();
        for stmt in &decl.body {
            gather(stmt.expr(), &mut names)
        }
        // A mention is deduplicated by the range it names, not by its own
        // bytes. Sorting the names meant a string comparison per step of an
        // insertion sort, run once per declaration, over every local and
        // builtin the body mentions as well as the names that resolve — the
        // lookup below drops those before the sort ever sees them.
        //
        // The same declarations reach `flat` — one name means one range and two
        // names mean two — but no longer in the same ORDER, since ranges are
        // handed out in `by_name`'s iteration order where the old sort put them
        // in name order. Neither order means anything: the only reader is the
        // depth-first walk below, which takes this slice as the set of a
        // declaration's callees and guards every node with `state`, and the
        // fixpoint it orders is monotone, so a different visit order reaches
        // the same least fixed point by a different route. It is the round
        // count and the dirty sets that move, not the answers — and on the
        // compile corpus the visit count moved by three in 22,727, with
        // `emitted_code` byte-identical across the change.
        ranges.clear();
        for name in &names {
            if let Some(&slot) = by_name.get(name) {
                ranges.push(slot);
            }
        }
        ranges.sort_unstable();
        ranges.dedup();
        starts.push(flat.len() as u32);
        for &(start, end) in &ranges {
            flat.extend_from_slice(&members[start as usize..end as usize]);
        }
    }
    starts.push(flat.len() as u32);
    let calls = |i: usize| &flat[starts[i] as usize..starts[i + 1] as usize];
    let n = program.fns.len();
    let mut order = Vec::with_capacity(n);
    let mut state = vec![0u8; n];
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut stack = vec![(root, 0usize)];
        while let Some(frame) = stack.last_mut() {
            let (node, next) = *frame;
            if next < calls(node).len() {
                frame.1 += 1;
                let child = calls(node)[next];
                if state[child] == 0 {
                    state[child] = 1;
                    stack.push((child, 0));
                }
            } else {
                state[node] = 2;
                order.push(node);
                stack.pop();
            }
        }
    }
    (order, flat, starts)
}

/// The locals a declaration has bound, newest last.
///
/// This was a `HashMap<&str, Set>`, and it is the wrong shape for what it
/// holds: a declaration binds a handful of names, and hashing a five-byte
/// string costs more than walking a handful of them. Every child scope —
/// a block, a lambda, a guard's untaken side — took a clone of it, which
/// allocated a table and rehashed every entry into it; the clone is a
/// memcpy now.
///
/// A bind pushes rather than replaces, so a name written twice appears
/// twice and the search reads back to front. Lookup answers the same as
/// the map did, and the vector cannot grow past the bind sites written in
/// the declaration.
///
/// A name bound by an annotated parameter, `r:letter`, also carries the type
/// it names, so a field read through it answers that type's field alone
/// (kanso#2350). The types sit in a second vector, keyed by where their
/// binding sits in the first, so the bindings stay as small as they were and
/// a scope that binds no annotated name copies an empty vector.
#[derive(Clone, Default)]
struct Env<'a>(Vec<(&'a str, Set)>, Vec<(u32, &'a str)>);

impl<'a> Env<'a> {
    fn clear(&mut self) {
        self.0.clear();
        self.1.clear();
    }

    fn insert(&mut self, name: &'a str, set: Set) {
        self.0.push((name, set));
    }

    fn insert_typed(&mut self, name: &'a str, set: Set, ty: &'a str) {
        self.1.push((self.0.len() as u32, ty));
        self.0.push((name, set));
    }

    fn get(&self, name: &str) -> Option<Set> {
        self.0.iter().rev().find(|(n, _)| *n == name).map(|&(_, s)| s)
    }

    /// The record type a name was annotated with where it was bound, if the
    /// latest binding of it was an annotated one.
    fn pinned(&self, name: &str) -> Option<&'a str> {
        if self.1.is_empty() {
            return None;
        }
        let at = self.0.iter().rposition(|(n, _)| *n == name)? as u32;
        self.1.iter().find(|(i, _)| *i == at).map(|&(_, ty)| ty)
    }

    fn contains_key(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// A child scope: these bindings, with room for the ones it will add.
    /// A plain clone sizes the vector to what it copied, so the child's
    /// first bind reallocated it — 216 allocations over a compile.
    fn child(&self, extra: usize) -> Env<'a> {
        let mut out = Vec::with_capacity(self.0.len() + extra);
        out.extend_from_slice(&self.0);
        Env(out, self.1.clone())
    }
}

/// What binding a pattern reads of the program's types.
struct Held<'g, 'a> {
    fields: &'g [Vec<Set>],
    names: &'g HashMap<&'a str, usize>,
    outcomes: &'g crate::outcomes::Outcomes,
}

impl Held<'_, '_> {
    /// The records an arm naming `ty` is handed.
    fn matched(&self, ty: &str) -> Set {
        let below = self.names.get(ty).map_or(0, |&i| self.outcomes.below(i));
        let built = self.names.get(ty).map_or(REC, |&i| self.outcomes.built(i));
        below | built
    }
}

fn bind_pattern<'a>(
    pattern: &'a Pattern,
    joined: Set,
    types: &Held<'_, 'a>,
    env: &mut Env<'a>,
    known: Set,
) {
    match pattern {
        Pattern::Var(name, _) => {
            env.insert(name, joined & known);
        }
        Pattern::Wildcard(_) | Pattern::IntLit(..) | Pattern::StrLit(..) | Pattern::Nullary(..) => {
        }
        Pattern::Annotated { name, ty, .. } => {
            let set = match annotated_set(ty) {
                REC => types.matched(ty),
                set => set,
            };
            env.insert_typed(name, set, ty);
        }
        // destructuring a declared type refines each field to the join of what
        // construction sites stored there — so `_parsed p v` gives p its real
        // int-ness instead of TOP, which is what unblocks the scanner's hot path
        Pattern::Ctor { ty, fields, whole } => {
            // the as-pattern's name is the value that matched
            if let Some(whole) = whole {
                let matched = if ty == crate::ast::REFUSED { REFUSED } else { types.matched(ty) };
                env.insert(&whole.0, matched);
            }
            let field_sets = types.names.get(ty.as_str()).map(|i| &types.fields[*i]);
            for (fi, field) in fields.iter().enumerate() {
                let s = field_sets.and_then(|fs| fs.get(fi)).copied().unwrap_or(TOP);
                bind_pattern(field, s, types, env, known);
            }
        }
        Pattern::Keyed { entries, .. } => {
            for entry in entries {
                env.insert(&entry.bind_name, TOP);
            }
        }
    }
}

fn pattern_catches(pat: &Pattern) -> Set {
    match pat {
        Pattern::Nullary(name, _) if name == "none" => MISSING,
        Pattern::Nullary(name, _) if name == "done" => DONE,
        Pattern::Ctor { ty, .. } if ty == crate::ast::REFUSED => REFUSED,
        _ => 0,
    }
}

fn eval_body<'a>(ctx: &mut Ctx<'a>, body: &'a [Stmt], env: &mut Env<'a>) -> Set {
    let mut result = NONE;
    let mark = ctx.facts.len();
    for (index, stmt) in body.iter().enumerate() {
        match stmt {
            Stmt::Bind { pattern, expr } => {
                let mut value = eval_expr(ctx, expr, env);
                // a name bound to a literal list has a known length for the
                // rest of the body: `xs = [1 2 3]` then `xs[2]` is in range
                if let (Pattern::Var(name, _), Expr::List(items, _)) = (pattern, expr) {
                    ctx.facts.push(Fact::AtLeast(name, items.len() as i64));
                }
                if let Pattern::Var(name, _) = pattern {
                    if nonzero_literal(expr) {
                        ctx.facts.push(Fact::NamedNonZero(name));
                    }
                    if matches!(
                        expr,
                        Expr::Str(..) | Expr::Int(..) | Expr::Float(..) | Expr::List(..)
                    ) {
                        ctx.facts.push(Fact::NamedLiteral(name, expr));
                    }
                }
                if ctx.demand.is_lazy_bind(ctx.current.0, ctx.current.1, index) {
                    // The binding holds a thunk; forcing yields the expr's set.
                    value |= THUNK;
                }
                match pattern {
                    Pattern::Var(name, _) => {
                        if value & DESC != 0 {
                            let y = desc_yield_of(ctx, expr);
                            ctx.yields.insert(name, y);
                        }
                        if !ctx.record_sites.is_empty() {
                            note_local_binding(ctx, expr, env);
                        }
                        env.insert(name, value);
                    }
                    _ => {
                        let sites = if !ctx.record_sites.is_empty() {
                            expr_records(ctx, expr, env)
                        } else {
                            Vec::new()
                        };
                        if sites.is_empty() {
                            bind_pattern(pattern, value, &ctx.types(), env, !0);
                        } else {
                            bind_pattern_with_records(ctx, pattern, value, &sites, env, !0);
                        }
                    }
                }
            }
            Stmt::Expr(expr) => result = eval_expr(ctx, expr, env),
        }
    }
    ctx.facts.truncate(mark);
    result
}

fn eval_expr<'a>(ctx: &mut Ctx<'a>, expr: &'a Expr, env: &mut Env<'a>) -> Set {
    work::visit();
    match expr {
        Expr::Int(n, _) => match i64::try_from(n) {
            Ok(n) => WORD | literal_widths(n),
            Err(_) => BIG,
        },
        // A partial over a group hands the group out as a value, as a bare
        // mention does, and whatever it holds or is later handed reaches the
        // group's parameters where nothing here can see it. So the parameters
        // go TOP, as they do for a mention. Until 2026-09-29 they kept only
        // what the direct calls passed, and a subtype held by `&f1 (id 11)`
        // came back out of an arm compiled for an int as its box's address.
        Expr::Partial(name, _) => {
            let function = match env.contains_key(name) {
                true => held_by(ctx, name, env),
                false => Some(Function::Callee(Callee::Named(name))),
            };
            if let Some(function) = function {
                called_by_anyone(ctx, function);
            }
            TOP
        }
        Expr::Upcast { expr: inner, .. } => eval_expr(ctx, inner, env),
        Expr::Block(stmts, bspan) => {
            // a child scope: block binds stay local to the branch
            let mut env = env.child(stmts.len());
            let rec_mark = ctx.local_records.len();
            let cal_mark = ctx.local_callees.len();
            let mut result = NONE;
            for stmt in stmts {
                match stmt {
                    Stmt::Bind { pattern, expr } => {
                        let value = eval_expr(ctx, expr, &mut env);
                        match pattern {
                            Pattern::Var(name, _) => {
                                if !ctx.record_sites.is_empty() {
                                    note_local_binding(ctx, expr, &env);
                                }
                                env.insert(name, value);
                            }
                            _ => {
                                let sites = if !ctx.record_sites.is_empty() {
                                    expr_records(ctx, expr, &env)
                                } else {
                                    Vec::new()
                                };
                                if sites.is_empty() {
                                    bind_pattern(pattern, value, &ctx.types(), &mut env, !0);
                                } else {
                                    bind_pattern_with_records(
                                        ctx, pattern, value, &sites, &mut env, !0,
                                    );
                                }
                            }
                        }
                    }
                    Stmt::Expr(expr) => result = eval_expr(ctx, expr, &mut env),
                }
            }
            if !ctx.record_sites.is_empty() {
                if let Some(Stmt::Expr(tail)) = stmts.last() {
                    let sites = expr_records(ctx, tail, &env);
                    if !sites.is_empty() {
                        ctx.block_records.insert((ctx.current_index, *bspan), sites);
                    }
                }
            }
            ctx.local_records.truncate(rec_mark);
            ctx.local_callees.truncate(cal_mark);
            result
        }
        Expr::Field { base, name, span } => {
            let held = eval_expr(ctx, base, env);
            note_arrivals(ctx, name, *span, &[held]);
            if held & NAMED != 0 {
                let left = ctx.without_field(held, name);
                note_named(ctx, name, *span, 0, left, held);
            }
            let set = TOP | field_miss(ctx, base, name, env);
            unless_present(ctx, expr, set)
        }
        Expr::Float(..) => FLOAT,
        Expr::Bytes(..) => BYTES,
        Expr::Str(parts, _) => {
            for part in parts {
                if let TemplatePart::Interp(inner) = part {
                    let _ = eval_expr(ctx, inner, env);
                }
            }
            STR
        }
        Expr::Ident(name, _, _) => {
            let set = ident_set(ctx, name, env);
            unless_present(ctx, expr, set)
        }
        Expr::List(items, _) => {
            for item in items {
                let _ = eval_expr(ctx, item, env);
                if !ctx.record_sites.is_empty() {
                    let sites = expr_records(ctx, item, env);
                    if !sites.is_empty() {
                        escape_record_sites(ctx, &sites);
                    }
                }
            }
            LIST
        }
        Expr::MapLit(pairs, _) => {
            for (k, v) in pairs {
                let _ = eval_expr(ctx, k, env);
                let _ = eval_expr(ctx, v, env);
                if !ctx.record_sites.is_empty() {
                    let ksites = expr_records(ctx, k, env);
                    if !ksites.is_empty() {
                        escape_record_sites(ctx, &ksites);
                    }
                    let vsites = expr_records(ctx, v, env);
                    if !vsites.is_empty() {
                        escape_record_sites(ctx, &vsites);
                    }
                }
            }
            MAP
        }
        Expr::Index { base, index, span } => {
            let b = eval_expr(ctx, base, env);
            let _ = eval_expr(ctx, index, env);
            // What is indexed has to be a container, so an outcome among it
            // has arrived where nothing takes one, as under a field read. The
            // index itself is any value a map can hold for a key.
            note_arrivals(ctx, INDEXED, *span, &[b]);
            if b & NAMED != 0 {
                note_named(ctx, INDEXED, *span, 0, b, b);
            }
            // The read answers the element or `none` for an arm to handle,
            // unless the `if`s around it prove the index in range, in which
            // case the miss cannot happen and the read is its element.
            let proven = match base.as_ref() {
                Expr::Ident(xs, _, _) => in_range(&ctx.facts, index, xs.as_str()),
                // a literal list has a known length, and a literal index
                // into it is in range or not by arithmetic
                Expr::List(items, _) => {
                    int_of(index).is_some_and(|i| i >= 1 && i <= items.len() as i64)
                }
                _ => false,
            };
            let mut out = if proven { 0 } else { MISSING };
            if b & BYTES != 0 {
                out |= INT;
            }
            if b & (LIST | MAP | STR) != 0 {
                out |= TOP & !THUNK;
            }
            if b & (LIST | MAP) != 0 && ctx.cells_in_containers {
                out |= THUNK;
            }
            out
        }
        Expr::Lambda { body, params, .. } => {
            let mut inner = env.child(params.len());
            for (p, _) in params {
                inner.insert(p, TOP);
            }
            // a parameter may shadow a name a fact is about
            let outer = std::mem::take(&mut ctx.facts);
            ctx.facts.extend(outer.iter().copied().filter(|f| outlives(f, params)));
            let answer = eval_expr(ctx, body, &mut inner);
            ctx.facts = outer;
            ctx.lambda_answer = answer;
            FN
        }
        Expr::BinOp { op, lhs, rhs, span } => {
            let a = eval_expr(ctx, lhs, env);
            let b = eval_expr(ctx, rhs, env);
            note_arrivals(ctx, op, *span, &[a, b]);
            note_unfit(ctx, op, *span, ctx.groups.contains_key(&(*op, 2)), a, b);
            if ctx.for_check && (a | b) & NAMED != 0 && !matches!(*op, "==" | "!=") {
                let row = ctx.groups.get(&(*op, 2)).map(|&(.., row)| row as usize);
                for (pos, set) in [a, b].into_iter().enumerate() {
                    let down = row.map_or(NAMED, |row| ctx.turned_down[row + pos]);
                    note_named(ctx, op, *span, pos, set & down, set);
                }
            }
            // A record on either side goes to the operator's own arms, as
            // native's `emit_binop` and the interpreter both send it, so the
            // arms see these operands and their answers are this one's too.
            // Without it, `a + b` over a float or a record read as a float
            // alone, and release assumed the tag of a record that came back.
            let armed = match ctx.groups.get(&(*op, 2)) {
                Some(&(start, end, row)) if a != 0 && b != 0 && (a | b) & RECS != 0 => {
                    if !matches!(*op, "==" | "!=") {
                        note_left_out(ctx, op, *span, row as usize, a, b);
                    }
                    let mut out = 0;
                    for k in start as usize..end as usize {
                        let i = ctx.group_members[k];
                        widen_param(ctx, i, 0, a);
                        widen_param(ctx, i, 1, b);
                        mark_reader(ctx, i);
                        out |= ctx.returns[i];
                    }
                    // An unknown `TOP` (such as a list element or untyped field
                    // read) carries `REC` without any `NAMED` bit; do not conjure
                    // a named outcome (like `decimal/decimal`) out of thin air on
                    // `xs[i] + 1` in modules that never touched that type. Keep
                    // `REC` so codegen still guards for a record.
                    let known_rec = |s: Set| s & NAMED != 0 || (s & RECS != 0 && s & !RECS == 0);
                    if out & NAMED != 0 && !known_rec(a) && !known_rec(b) {
                        out = (out & !NAMED) | REC;
                    }
                    out
                }
                _ => 0,
            };
            let builtin = match *op {
                // int op int stays int; any float operand widens the other,
                // so the result is float
                "+" | "-" => match sum_widths(op, a, b) {
                    Some(w) => WORD | w,
                    None => numeric_result(op, a, b),
                },
                "*" => numeric_result(op, a, b),
                // A zero divisor answers a value (ruled
                // 2026-08-10): `divide_by_zero` over a string where some arm
                // names the math failure types, the bare string where none
                // does. One the program shows is never zero leaves a number.
                "/" | "%" if never_zero(ctx, rhs, env) => numeric_result(op, a, b),
                "/" | "%" => {
                    let numbers = |s: Set| s & (ANY_INT | FLOAT) != 0;
                    let zero = numbers(a) && numbers(b);
                    let known = if zero { ZERO } else { 0 };
                    STR | REC | known | numeric_result(op, a, b)
                }
                // the bitwise three answer a whole number; every remaining
                // operator compares, and a comparison answers true or false
                "&" | "|" | "^" => WORD | bitwise_widths(op, a, b),
                _ => BOOL,
            };
            builtin | armed
        }
        Expr::Guard { cond, early, rest, span } => {
            let _ = eval_expr(ctx, cond, env);
            let mut benv = env.child(rest.len());
            let mark = ctx.facts.len();
            let rec_mark = ctx.local_records.len();
            let cal_mark = ctx.local_callees.len();
            facts_when(cond, true, &mut ctx.facts);
            let taken = eval_expr(ctx, early, env);
            let early_sites = if !ctx.record_sites.is_empty() {
                expr_records(ctx, early, env)
            } else {
                Vec::new()
            };
            ctx.facts.truncate(mark);
            facts_when(cond, false, &mut ctx.facts);
            let not_taken = eval_body(ctx, rest, &mut benv);
            if !ctx.record_sites.is_empty() {
                let mut combined = early_sites;
                if let Some(Stmt::Expr(tail)) = rest.last() {
                    for s in expr_records(ctx, tail, &benv) {
                        if !combined.contains(&s) {
                            combined.push(s);
                        }
                    }
                }
                if !combined.is_empty() {
                    ctx.block_records.insert((ctx.current_index, *span), combined);
                }
            }
            ctx.facts.truncate(mark);
            ctx.local_records.truncate(rec_mark);
            ctx.local_callees.truncate(cal_mark);
            taken | not_taken
        }
        Expr::Join { lhs, rhs, silenced, .. } => {
            let left = eval_expr(ctx, lhs, env);
            let rhs_body = match rhs.as_ref() {
                Expr::Lambda { params, body, .. } if params.is_empty() => body.as_ref(),
                other => other,
            };
            let right = eval_expr(ctx, rhs_body, env);
            if !silenced {
                let left_y = if left & DESC != 0 {
                    (left & !EFFECT) | desc_yield_of(ctx, lhs)
                } else {
                    left
                };
                note_unread(ctx, lhs.span(), left_y);
            }
            let right_y = if right & DESC != 0 {
                (right & !EFFECT) | desc_yield_of(ctx, rhs_body)
            } else {
                right
            };
            if (left | right) & DESC == 0 {
                right_y
            } else {
                right_y | EFFECT
            }
        }
        Expr::Seq { lhs, rhs, .. } => {
            let _ = eval_expr(ctx, lhs, env);
            eval_expr(ctx, rhs, env)
        }
        // an `if` is walked here rather than as a call so its condition's
        // facts can hold in the arm they hold in (see `Fact`); the answer is
        // what `eval_call` gave it
        Expr::App { head, args, piped: false, .. }
            if args.len() == 3 && matches!(head.as_ref(), Expr::Ident(n, _, _) if n == "if") =>
        {
            let _ = eval_expr(ctx, &args[0], env);
            let mark = ctx.facts.len();
            facts_when(&args[0], true, &mut ctx.facts);
            let taken = eval_expr(ctx, &args[1], env);
            ctx.facts.truncate(mark);
            facts_when(&args[0], false, &mut ctx.facts);
            let other = eval_expr(ctx, &args[2], env);
            ctx.facts.truncate(mark);
            taken | other
        }
        Expr::App { head, args, piped, .. } => {
            let answer = eval_call(ctx, head, args, env, *piped);
            unless_present(ctx, expr, answer)
        }
    }
}

/// The numeric result of `+`/`-`/`*`/`/`/`%`: int only when both are int;
/// float whenever a float meets any number (the int widens). Two words make
/// a word or, past one, a bignum: every `+`, `-` and `*` can overflow, and so
/// can `/` at the least int over minus one. A remainder by a word is a word
/// whatever the dividend, because it is smaller than the divisor. Otherwise,
/// once either side may be a bignum, so may the answer.
fn numeric_result(op: &str, a: Set, b: Set) -> Set {
    let mut out = 0;
    if a & ANY_INT != 0 && b & ANY_INT != 0 {
        out |= INT;
        if op != "%" || b & BIG != 0 {
            out |= BIG;
        }
    }
    let anum = a & (ANY_INT | FLOAT);
    let bnum = b & (ANY_INT | FLOAT);
    if (a & FLOAT != 0 && bnum != 0) || (b & FLOAT != 0 && anum != 0) {
        out |= FLOAT;
    }
    out
}

fn ident_set<'a>(ctx: &mut Ctx<'a>, name: &'a str, env: &mut Env<'a>) -> Set {
    if let Some(set) = env.get(name) {
        if let Some(function) = held_by(ctx, name, env) {
            called_by_anyone(ctx, function);
        }
        return set;
    }
    match name.strip_prefix("builtin_").unwrap_or(name) {
        "true" => TRUE,
        "false" => FALSE,
        "none" => MISSING,
        "done" => DONE,
        "args" | "stdin" | "read_line" | "now" => EFFECT,
        _ => {
            // a zero-field type's bare mention is its marker value
            if let Some(i) =
                may_be_type(&ctx.type_name_slots, name).then(|| ctx.type_names.get(name)).flatten()
            {
                if ctx.program.types[*i].fields.is_empty() {
                    return ctx.outcomes.built(*i);
                }
            }
            // constant mention evaluates; fn mention is a value
            if let Some(&(start, ..)) = ctx.groups.get(&(name, 0)) {
                let i = ctx.group_members[start as usize];
                mark_reader(ctx, i);
                // A constant naming itself inside its own body hands over its
                // cell rather than a value — there is nothing else to hand
                // over yet. Everything that mention flows into may therefore
                // hold a thunk, which is what tells a later read to force
                // rather than to report a value no arm knows.
                let deferred = match ctx.current_index == i {
                    true => THUNK,
                    false => 0,
                };
                return ctx.returns[i] | deferred;
            }
            called_by_anyone(ctx, Function::Callee(Callee::Named(name)));
            FN
        }
    }
}

/// The parameter a local name is, where that parameter may hold a function
/// some call handed it.
fn held_by<'a>(ctx: &Ctx<'a>, name: &str, env: &Env<'a>) -> Option<Function<'a>> {
    if ctx.holding.is_empty() {
        return None;
    }
    let at = env.0.iter().rposition(|(n, _)| *n == name)? as u32;
    let held = ctx.holding.iter().find(|(binding, _)| *binding == at);
    held.map(|&(_, param)| Function::Parameter(param))
}

#[inline]
fn mark_unknown_hold(ctx: &mut Ctx<'_>, param: u32) {
    let idx = param as usize;
    let bit = 1u64 << (idx & 63);
    if ctx.unknown_holds[idx >> 6] & bit == 0 {
        ctx.unknown_holds[idx >> 6] |= bit;
        ctx.changed = true;
    }
}

#[inline]
fn is_unknown_hold(ctx: &Ctx<'_>, param: u32) -> bool {
    let idx = param as usize;
    ctx.unknown_holds[idx >> 6] & (1u64 << (idx & 63)) != 0
}

/// Argument `pos` of a call. A function (named, lambda, partial, or forwarded
/// parameter) handed straight to a group or record constructor the program
/// declares can be followed there, and anything else is evaluated as an expression.
fn eval_argument<'a>(
    ctx: &mut Ctx<'a>,
    head: &'a Expr,
    args: &'a [Expr],
    pos: usize,
    prev_sets: &[Set],
    env: &mut Env<'a>,
) -> Set {
    let arg = &args[pos];
    let ctor = (!crate::library::is_library_file(&ctx.program.fns[ctx.current_index].file))
        .then(|| type_ctor_idx(ctx, head, env))
        .flatten();
    let (function, local_list, set) = match arg {
        Expr::Ident(name, _, _) => match env.get(name) {
            Some(set) => {
                work::visit();
                let func = held_by(ctx, name, env);
                if func.is_none() {
                    if let Some((callees, unk)) = local_callees_of(ctx, name, env) {
                        (None, Some((callees, unk)), set)
                    } else if set & FN != 0 {
                        (Some(Function::Callee(Callee::Unknown)), None, set)
                    } else {
                        (None, None, set)
                    }
                } else {
                    (func, None, set)
                }
            }
            None if declares_function(ctx, name) => {
                work::visit();
                (Some(Function::Callee(Callee::Named(name))), None, FN)
            }
            None => return eval_expr(ctx, arg, env),
        },
        Expr::Lambda { params, body, span } => {
            let set = eval_expr(ctx, arg, env);
            let target_is_user = ctor.is_some()
                || called_group(ctx, head, args.len(), env).is_some_and(|(s, e)| {
                    (s as usize..e as usize).any(|k| {
                        let decl = ctx.group_members[k];
                        arm_may_receive(ctx, decl, args, prev_sets)
                            && !crate::library::is_library_file(&ctx.program.fns[decl].file)
                    })
                });
            if target_is_user {
                let slot = ctx.lambda_answers.entry((ctx.current_index, *span)).or_insert(0);
                *slot = joined(*slot, ctx.lambda_answer);
                (
                    Some(Function::Callee(Callee::Lambda {
                        decl: ctx.current_index,
                        params,
                        body,
                        span: *span,
                    })),
                    None,
                    set,
                )
            } else {
                return set;
            }
        }
        Expr::Partial(name, _) => {
            let set = eval_expr(ctx, arg, env);
            (Some(Function::Callee(Callee::Partial { name: name.as_str(), bound: 0 })), None, set)
        }
        Expr::App { head: phead, args: pargs, piped: false, .. }
            if matches!(phead.as_ref(), Expr::Partial(..)) =>
        {
            let set = eval_expr(ctx, arg, env);
            let Expr::Partial(name, _) = phead.as_ref() else { unreachable!() };
            let callee = Callee::Partial { name: name.as_str(), bound: pargs.len().min(255) as u8 };
            (Some(Function::Callee(callee)), None, set)
        }
        _ => {
            let set = eval_expr(ctx, arg, env);
            if let Some((base, field, _)) = field_read_of(arg) {
                if !ctx.record_sites.is_empty() {
                    let (callees, unk) = field_callees_of(ctx, base, field, env);
                    if !callees.is_empty() || unk {
                        if let Some(ty_idx) = ctor {
                            if pos < ctx.program.types[ty_idx].fields.len() {
                                hand_over_site_callees(
                                    ctx,
                                    head.span(),
                                    ty_idx,
                                    pos,
                                    &callees,
                                    unk,
                                );
                            }
                            return set;
                        }
                        if let Some((start, end)) = called_group(ctx, head, args.len(), env) {
                            for k in start as usize..end as usize {
                                let decl = ctx.group_members[k];
                                if !arm_may_receive(ctx, decl, args, prev_sets) {
                                    continue;
                                }
                                for &c in &callees {
                                    hand_over(ctx, Function::Callee(c), decl, pos);
                                }
                                if unk {
                                    hand_over(ctx, Function::Callee(Callee::Unknown), decl, pos);
                                }
                            }
                            return set;
                        }
                    }
                }
            }
            if set & FN != 0 {
                if let Some(ty_idx) = ctor {
                    if pos < ctx.program.types[ty_idx].fields.len() {
                        hand_over_site_callees(ctx, head.span(), ty_idx, pos, &[], true);
                    }
                } else if let Some((start, end)) = called_group(ctx, head, args.len(), env) {
                    for k in start as usize..end as usize {
                        let decl = ctx.group_members[k];
                        if !arm_may_receive(ctx, decl, args, prev_sets) {
                            continue;
                        }
                        if matches!(ctx.program.fns[decl].params[pos], Pattern::Var(..)) {
                            let to = ctx.param_starts[decl] + pos as u32;
                            mark_unknown_hold(ctx, to);
                            if ctx.holds.contains_key(&to) {
                                ctx.dirty_next[decl] = true;
                            }
                        }
                    }
                }
            }
            return set;
        }
    };
    if let Some((callees, unk)) = local_list {
        if let Some(ty_idx) = ctor {
            if pos < ctx.program.types[ty_idx].fields.len() {
                hand_over_site_callees(ctx, head.span(), ty_idx, pos, &callees, unk);
            }
        } else if let Some((start, end)) = called_group(ctx, head, args.len(), env) {
            for k in start as usize..end as usize {
                let decl = ctx.group_members[k];
                if !arm_may_receive(ctx, decl, args, prev_sets) {
                    continue;
                }
                for &c in &callees {
                    hand_over(ctx, Function::Callee(c), decl, pos);
                }
                if unk {
                    hand_over(ctx, Function::Callee(Callee::Unknown), decl, pos);
                }
            }
        } else {
            for c in callees {
                called_by_anyone(ctx, Function::Callee(c));
            }
        }
    } else if let Some(function) = function {
        if let Some(ty_idx) = ctor {
            if pos < ctx.program.types[ty_idx].fields.len() {
                hand_over_site(ctx, head.span(), ty_idx, pos, function);
            } else {
                called_by_anyone(ctx, function);
            }
        } else {
            match called_group(ctx, head, args.len(), env) {
                Some((start, end)) => {
                    for k in start as usize..end as usize {
                        let decl = ctx.group_members[k];
                        if !arm_may_receive(ctx, decl, args, prev_sets) {
                            continue;
                        }
                        hand_over(ctx, function, decl, pos);
                    }
                }
                None => called_by_anyone(ctx, function),
            }
        }
    }
    unless_present(ctx, arg, set)
}

/// Whether `decl` can still match this call given the arguments already
/// evaluated (`prev_sets`, covering `0..prev_sets.len()`) and the literal
/// shapes of all arguments. Keeps callbacks passed to one arm of a multi-arm
/// function from leaking into arms whose earlier patterns cannot match.
fn arm_may_receive(ctx: &Ctx<'_>, decl: usize, args: &[Expr], prev_sets: &[Set]) -> bool {
    let params = &ctx.program.fns[decl].params;
    if !arm_can_run(params, args, &ctx.consts) {
        return false;
    }
    params.iter().zip(prev_sets).all(|(param, &set)| param_accepts_set(ctx, param, set))
}

fn param_accepts_set(ctx: &Ctx<'_>, param: &Pattern, set: Set) -> bool {
    if matches!(param, Pattern::Var(..) | Pattern::Wildcard(_)) {
        return true;
    }
    if set == 0 {
        return false;
    }
    if set & THUNK != 0 {
        return true;
    }
    match param {
        Pattern::Var(..) | Pattern::Wildcard(_) => true,
        Pattern::IntLit(..) => set & ANY_INT != 0,
        Pattern::StrLit(..) => set & STR != 0,
        Pattern::Keyed { .. } => set & MAP != 0,
        Pattern::Nullary(name, _) => match name.as_str() {
            "true" => set & TRUE != 0,
            "false" => set & FALSE != 0,
            "none" => set & MISSING != 0,
            "done" => set & DONE != 0,
            other => ctor_accepts_set(ctx, other, set),
        },
        Pattern::Ctor { ty, .. } => {
            if ty == crate::ast::REFUSED {
                set & REFUSED != 0
            } else {
                ctor_accepts_set(ctx, ty, set)
            }
        }
        Pattern::Annotated { ty, .. } => match ty.as_str() {
            "int" => set & ANY_INT != 0,
            "float64" => set & FLOAT != 0,
            "string" => set & STR != 0,
            "bool" => set & BOOL != 0,
            "list" => set & LIST != 0,
            "map" => set & MAP != 0,
            "bytes" => set & BYTES != 0,
            "fn" => set & FN != 0,
            t if t.ends_with("[]") => set & LIST != 0,
            t if t.contains('[') => set & MAP != 0,
            other => ctor_accepts_set(ctx, other, set),
        },
    }
}

fn ctor_accepts_set(ctx: &Ctx<'_>, ty: &str, set: Set) -> bool {
    if let Some(&idx) = ctx.type_names.get(ty) {
        if set & REC == 0 {
            return false;
        }
        let bit = ctx.outcomes.built(idx) & NAMED;
        if bit != 0 && set & NAMED != 0 && set & bit == 0 {
            return false;
        }
    }
    true
}

/// If `head` names a declared record type (and is not shadowed locally), return
/// its index in `ctx.program.types`.
fn type_ctor_idx(ctx: &Ctx<'_>, head: &Expr, env: &Env<'_>) -> Option<usize> {
    let Expr::Ident(name, _, _) = head else { return None };
    if env.contains_key(name.as_str()) {
        return None;
    }
    if !may_be_type(&ctx.type_name_slots, name.as_str()) {
        return None;
    }
    ctx.type_names.get(name.as_str()).copied()
}

/// Matches either an undesugared field read `base.field` or its desugared
/// getter application `Get_field base`, returning `(base, field_name, span)`.
fn field_read_of(expr: &Expr) -> Option<(&Expr, &str, crate::diag::Span)> {
    match expr {
        Expr::Field { base, name, span } => Some((base.as_ref(), name.as_str(), *span)),
        Expr::App { head, args, piped: false, .. } if args.len() == 1 => {
            if let Expr::Ident(g, span, _) = head.as_ref() {
                if let Some(field) = crate::ast::getter_field(g) {
                    return Some((&args[0], field, *span));
                }
            }
            None
        }
        _ => None,
    }
}

/// Returns the tracked callback-bearing record site IDs that `expr` may evaluate to.
fn expr_records(ctx: &Ctx<'_>, expr: &Expr, env: &Env<'_>) -> Vec<u32> {
    if ctx.record_sites.is_empty() {
        return Vec::new();
    }
    match expr {
        Expr::Ident(name, _, _) => {
            if let Some(at) = env.0.iter().rposition(|(n, _)| *n == name.as_str()) {
                let at = at as u32;
                return ctx
                    .local_records
                    .iter()
                    .rev()
                    .find(|(slot, _)| *slot == at)
                    .map(|(_, s)| s.clone())
                    .unwrap_or_default();
            }
            if let Some(&(start, end, _)) = ctx.groups.get(&(name.as_str(), 0)) {
                let mut out = Vec::new();
                for k in start as usize..end as usize {
                    if let Some(sites) = ctx.return_records.get(&ctx.group_members[k]) {
                        for &s in sites {
                            if !out.contains(&s) {
                                out.push(s);
                            }
                        }
                    }
                }
                return out;
            }
            Vec::new()
        }
        Expr::App { head, args, .. } => {
            if let Expr::Ident(name, _, _) = head.as_ref() {
                if name.as_str() == "if" && args.len() == 3 {
                    let mut out = expr_records(ctx, &args[1], env);
                    for s in expr_records(ctx, &args[2], env) {
                        if !out.contains(&s) {
                            out.push(s);
                        }
                    }
                    return out;
                }
                if let Some(ty_idx) = type_ctor_idx(ctx, head, env) {
                    if let Some(&site) =
                        ctx.record_sites.get(&(ctx.current_index, head.span(), ty_idx))
                    {
                        return vec![site];
                    }
                    return Vec::new();
                }
                if let Some(&(start, end, _)) = ctx.groups.get(&(name.as_str(), args.len())) {
                    let mut out = Vec::new();
                    for k in start as usize..end as usize {
                        if let Some(sites) = ctx.return_records.get(&ctx.group_members[k]) {
                            for &s in sites {
                                if !out.contains(&s) {
                                    out.push(s);
                                }
                            }
                        }
                    }
                    return out;
                }
            }
            if let Expr::Lambda { span, .. } = head.as_ref() {
                return ctx
                    .block_records
                    .get(&(ctx.current_index, *span))
                    .cloned()
                    .unwrap_or_default();
            }
            Vec::new()
        }
        Expr::Block(_, span) | Expr::Guard { span, .. } => {
            ctx.block_records.get(&(ctx.current_index, *span)).cloned().unwrap_or_default()
        }
        Expr::Upcast { expr: inner, .. } => expr_records(ctx, inner, env),
        _ => Vec::new(),
    }
}

/// Records `local_records` and `local_callees` for a `Pattern::Var` binding
/// about to be inserted at `env.0.len()`.
fn note_local_binding<'a>(ctx: &mut Ctx<'a>, expr: &'a Expr, env: &Env<'a>) {
    let slot = env.0.len() as u32;
    let sites = expr_records(ctx, expr, env);
    if !sites.is_empty() {
        ctx.local_records.push((slot, sites));
    }
    if let Some((base, field, _)) = field_read_of(expr) {
        let (callees, unk) = field_callees_of(ctx, base, field, env);
        if !callees.is_empty() || unk {
            ctx.local_callees.push((slot, callees, unk));
        }
    } else if let Expr::Ident(src, _, _) = expr {
        if let Some((callees, unk)) = local_callees_of(ctx, src, env) {
            ctx.local_callees.push((slot, callees, unk));
        }
    }
}

fn local_callees_of<'a>(
    ctx: &Ctx<'a>,
    name: &str,
    env: &Env<'a>,
) -> Option<(Vec<Callee<'a>>, bool)> {
    if ctx.local_callees.is_empty() {
        return None;
    }
    let at = env.0.iter().rposition(|(n, _)| *n == name)? as u32;
    ctx.local_callees
        .iter()
        .rev()
        .find(|(slot, _, _)| *slot == at)
        .map(|(_, c, unk)| (c.clone(), *unk))
}

fn record_site_for(ctx: &mut Ctx<'_>, span: crate::diag::Span, ty_idx: usize) -> u32 {
    let key = (ctx.current_index, span, ty_idx);
    if let Some(&id) = ctx.record_sites.get(&key) {
        return id;
    }
    let id = ctx.site_types.len() as u32;
    ctx.record_sites.insert(key, id);
    ctx.site_types.push(ty_idx);
    ctx.site_readers.push(Vec::new());
    ctx.site_escaped.push(false);
    ctx.changed = true;
    id
}

/// Marks callback-bearing record sites as escaped into an untracked container
/// (list, map, nested record, or builtin) so every callback stored in them is
/// checked against `TOP`.
fn escape_record_sites<'a>(ctx: &mut Ctx<'a>, sites: &[u32]) {
    for &site in sites {
        if ctx.site_escaped[site as usize] {
            continue;
        }
        ctx.site_escaped[site as usize] = true;
        let nfields = ctx.program.types[ctx.site_types[site as usize]].fields.len();
        for fi in 0..nfields {
            let Some(list) = ctx.site_callees.get(&(site, fi)).cloned() else {
                continue;
            };
            for c in list {
                called_by_anyone(ctx, Function::Callee(c));
            }
        }
    }
}

/// Binds `pattern` into `env` while propagating callback-bearing record `sites`
/// into `local_records` and, on `Pattern::Ctor` destructuring, extracting
/// stored field callees into `local_callees`.
fn bind_pattern_with_records<'a>(
    ctx: &mut Ctx<'a>,
    pattern: &'a Pattern,
    joined: Set,
    sites: &[u32],
    env: &mut Env<'a>,
    known: Set,
) {
    match pattern {
        Pattern::Var(..) | Pattern::Annotated { .. } => {
            ctx.local_records.push((env.0.len() as u32, sites.to_vec()));
            bind_pattern(pattern, joined, &ctx.types(), env, known);
        }
        Pattern::Ctor { ty, fields, whole } => {
            let ty_idx = ctx.type_names.get(ty.as_str()).copied();
            let matching: Vec<u32> = sites
                .iter()
                .copied()
                .filter(|&s| Some(ctx.site_types[s as usize]) == ty_idx)
                .collect();
            if let Some(whole) = whole {
                if !matching.is_empty() {
                    ctx.local_records.push((env.0.len() as u32, matching.clone()));
                }
                let matched =
                    if ty == crate::ast::REFUSED { REFUSED } else { ctx.types().matched(ty) };
                env.insert(&whole.0, matched);
            }
            for &s in &matching {
                let readers = &mut ctx.site_readers[s as usize];
                if !readers.contains(&ctx.current_index) {
                    readers.push(ctx.current_index);
                }
            }
            for (fi, field) in fields.iter().enumerate() {
                let mut callees = Vec::new();
                let mut unk = false;
                for &s in &matching {
                    if ctx.site_unknown.contains(&(s, fi)) {
                        unk = true;
                    }
                    if let Some(list) = ctx.site_callees.get(&(s, fi)) {
                        for &c in list {
                            if !callees.contains(&c) {
                                callees.push(c);
                            }
                        }
                    }
                }
                if !callees.is_empty() || unk {
                    match field {
                        Pattern::Var(..) => {
                            ctx.local_callees.push((env.0.len() as u32, callees, unk));
                        }
                        Pattern::Wildcard(_) => {}
                        _ => {
                            for c in callees {
                                called_by_anyone(ctx, Function::Callee(c));
                            }
                        }
                    }
                }
                let s = ty_idx.and_then(|idx| ctx.type_fields[idx].get(fi)).copied().unwrap_or(TOP);
                bind_pattern(field, s, &ctx.types(), env, known);
            }
        }
        _ => bind_pattern(pattern, joined, &ctx.types(), env, known),
    }
}

fn hand_over_site<'a>(
    ctx: &mut Ctx<'a>,
    span: crate::diag::Span,
    ty_idx: usize,
    pos: usize,
    function: Function<'a>,
) {
    match function {
        Function::Callee(Callee::Unknown) => {
            hand_over_site_callees(ctx, span, ty_idx, pos, &[], true);
        }
        Function::Callee(c) => {
            hand_over_site_callees(ctx, span, ty_idx, pos, &[c], false);
        }
        Function::Parameter(param) => {
            let unk = is_unknown_hold(ctx, param);
            let callees = ctx.holds.get(&param).cloned().unwrap_or_default();
            hand_over_site_callees(ctx, span, ty_idx, pos, &callees, unk);
        }
    }
}

fn hand_over_site_callees<'a>(
    ctx: &mut Ctx<'a>,
    span: crate::diag::Span,
    ty_idx: usize,
    pos: usize,
    callees: &[Callee<'a>],
    has_unknown: bool,
) {
    let site = record_site_for(ctx, span, ty_idx);
    let escaped = ctx.site_escaped[site as usize];
    let mut grew = false;
    if has_unknown && ctx.site_unknown.insert((site, pos)) {
        grew = true;
    }
    for &c in callees {
        if let Callee::Named(name) | Callee::Partial { name, .. } = c {
            ctx.handed_out.entry(name).or_insert(false);
        }
        if escaped {
            called_by_anyone(ctx, Function::Callee(c));
        }
        let slot = ctx.site_callees.entry((site, pos)).or_default();
        if !slot.contains(&c) {
            slot.push(c);
            grew = true;
        }
    }
    if grew {
        ctx.changed = true;
        let readers = ctx.site_readers[site as usize].clone();
        for r in readers {
            ctx.dirty[r] = true;
            ctx.dirty_next[r] = true;
        }
    }
}

/// Resolves the concrete callees stored in field `field` across all tracked
/// record sites that `base` may hold, registering `ctx.current_index` as a
/// reader of each site so future growth re-checks this declaration.
fn field_callees_of<'a>(
    ctx: &mut Ctx<'a>,
    base: &Expr,
    field: &str,
    env: &Env<'a>,
) -> (Vec<Callee<'a>>, bool) {
    let sites = expr_records(ctx, base, env);
    if sites.is_empty() {
        return (Vec::new(), false);
    }
    let mut out = Vec::new();
    let mut has_unknown = false;
    for site in sites {
        let readers = &mut ctx.site_readers[site as usize];
        if !readers.contains(&ctx.current_index) {
            readers.push(ctx.current_index);
        }
        let ty_idx = ctx.site_types[site as usize];
        let Some(fi) = ctx.program.types[ty_idx].fields.iter().position(|(f, ..)| f == field)
        else {
            continue;
        };
        if ctx.site_unknown.contains(&(site, fi)) {
            has_unknown = true;
        }
        if let Some(list) = ctx.site_callees.get(&(site, fi)) {
            for &c in list {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
    }
    (out, has_unknown)
}

/// Whether a name nothing local binds is a function of the program or a
/// builtin, read after what `ident_set` answers for first: a word, a constant
/// and a type.
fn declares_function(ctx: &Ctx<'_>, name: &str) -> bool {
    let word = name.strip_prefix("builtin_").unwrap_or(name);
    !WORDS.contains(&word)
        && !ctx.groups.contains_key(&(name, 0))
        && !names_a_type(ctx, name)
        && (ctx.handed_out.contains_key(name)
            || ctx.program.fns.iter().any(|d| d.name == name)
            || crate::check::BUILTINS.contains(&word))
}

fn names_a_type(ctx: &Ctx<'_>, name: &str) -> bool {
    may_be_type(&ctx.type_name_slots, name) && ctx.type_names.contains_key(name)
}

/// The names that are values the language has.
const WORDS: [&str; 8] = ["true", "false", "none", "done", "args", "stdin", "read_line", "now"];

/// The group a call reaches, where its head names one: what `eval_call` finds
/// after it has asked for a local, a type and the words it answers itself.
fn called_group(ctx: &Ctx<'_>, head: &Expr, args: usize, env: &Env<'_>) -> Option<(u32, u32)> {
    let Expr::Ident(name, _, _) = head else { return None };
    let name = name.as_str();
    let &(start, end, _) = ctx.groups.get(&(name, args))?;
    let taken = matches!(name, "if" | "print" | "entry")
        || env.contains_key(name)
        || names_a_type(ctx, name);
    (!taken).then_some((start, end))
}

/// A function read as a value where its calls cannot be followed: held in a
/// list or a record, answered, given to a builtin or to a call nobody can
/// name. It may then be called with anything, so its parameters are anything.
fn called_by_anyone<'a>(ctx: &mut Ctx<'a>, function: Function<'a>) {
    let name = match function {
        Function::Callee(Callee::Named(name)) | Function::Callee(Callee::Partial { name, .. }) => {
            name
        }
        Function::Callee(Callee::Lambda { .. } | Callee::Unknown) => return,
        Function::Parameter(param) => {
            for n in 0..ctx.holds[&param].len() {
                let callee = ctx.holds[&param][n];
                called_by_anyone(ctx, Function::Callee(callee));
            }
            return;
        }
    };
    if ctx.handed_out.insert(name, true) == Some(true) {
        return;
    }
    for (i, decl) in ctx.program.fns.iter().enumerate() {
        if decl.name == name {
            for p in 0..decl.params.len() {
                widen_param(ctx, i, p, TOP);
                mark_unknown_hold(ctx, ctx.param_starts[i] + p as u32);
            }
        }
    }
}

/// A call hands `function` to parameter `pos` of declaration `decl`. An arm
/// that gives the parameter a name calls it by that name or hands it on, and
/// either is followed when the arm is walked.
fn hand_over<'a>(ctx: &mut Ctx<'a>, function: Function<'a>, decl: usize, pos: usize) {
    match ctx.program.fns[decl].params[pos] {
        Pattern::Var(..) => {}
        Pattern::Wildcard(_) | Pattern::IntLit(..) | Pattern::StrLit(..) | Pattern::Nullary(..) => {
            return
        }
        _ => return called_by_anyone(ctx, function),
    }
    let to = ctx.param_starts[decl] + pos as u32;
    let is_lib = crate::library::is_library_file(&ctx.program.fns[decl].file);
    let count = match function {
        Function::Callee(Callee::Unknown) => {
            mark_unknown_hold(ctx, to);
            if ctx.holds.contains_key(&to) {
                ctx.dirty_next[decl] = true;
            }
            return;
        }
        Function::Callee(_) => 1,
        Function::Parameter(from) if from == to => return,
        Function::Parameter(from) => {
            if is_unknown_hold(ctx, from) {
                mark_unknown_hold(ctx, to);
                if ctx.holds.contains_key(&to) {
                    ctx.dirty_next[decl] = true;
                }
            }
            ctx.holds[&from].len()
        }
    };
    for n in 0..count {
        let callee = match function {
            Function::Callee(c) => c,
            Function::Parameter(from) => ctx.holds[&from][n],
        };
        if is_lib && matches!(callee, Callee::Lambda { .. } | Callee::Partial { .. }) {
            mark_unknown_hold(ctx, to);
            continue;
        }
        if let Callee::Named(name) | Callee::Partial { name, .. } = callee {
            ctx.handed_out.entry(name).or_insert(false);
        }
        let held = ctx.holds.entry(to).or_default();
        if !held.contains(&callee) {
            held.push(callee);
            ctx.changed = true;
            ctx.dirty_next[decl] = true;
        }
    }
}

/// Checks whether `callee` rejects argument `pos` of `arg_sets` by what it owes
/// (or rejects the call's arity at `pos == 0`).
fn callee_unfit<'a>(
    ctx: &mut Ctx<'a>,
    callee: Callee<'a>,
    arg_sets: &[Set],
    pos: usize,
) -> Option<UnfitCallee> {
    if !ctx.for_check {
        return None;
    }
    if pos == 0 && arg_sets.iter().all(|&s| s != 0) {
        match callee {
            Callee::Lambda { params, .. } if params.len() != arg_sets.len() => {
                return Some(UnfitCallee::Arity {
                    name: None,
                    expected: params.len(),
                    got: arg_sets.len(),
                });
            }
            Callee::Named(name) if !ctx.groups.contains_key(&(name, arg_sets.len())) => {
                let word = name.strip_prefix("builtin_").unwrap_or(name);
                if !crate::check::BUILTINS.contains(&word) {
                    if let Some(expected) =
                        ctx.groups.keys().filter(|&&(n, _)| n == name).map(|&(_, a)| a).min()
                    {
                        return Some(UnfitCallee::Arity {
                            name: Some(name.to_string()),
                            expected,
                            got: arg_sets.len(),
                        });
                    }
                }
            }
            Callee::Partial { name, bound } => {
                let full_arity = bound as usize + arg_sets.len();
                let can_grow_or_match =
                    ctx.groups.keys().any(|&(n, a)| n == name && a >= full_arity);
                if !can_grow_or_match {
                    let word = name.strip_prefix("builtin_").unwrap_or(name);
                    if !crate::check::BUILTINS.contains(&word) {
                        if let Some(declared) = ctx
                            .groups
                            .keys()
                            .filter(|&&(n, a)| n == name && a >= bound as usize)
                            .map(|&(_, a)| a)
                            .min()
                        {
                            return Some(UnfitCallee::Arity {
                                name: Some(name.to_string()),
                                expected: declared - bound as usize,
                                got: arg_sets.len(),
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let set = arg_sets[pos];
    if !known(set) {
        return None;
    }
    let record = if ctx.stands_for_a_value { RECS } else { 0 };
    match callee {
        Callee::Named(name) => {
            if let Some(&(.., row)) = ctx.groups.get(&(name, arg_sets.len())) {
                let owed = ctx.owed[row as usize + pos];
                if owed.takes & TOP == TOP && owed.beside == 0 {
                    return None;
                }
                let never = kinds(set) & (owed.takes | record | NONE) == 0;
                let apart = (arg_sets.iter().enumerate().take(64))
                    .any(|(i, &other)| owed.beside >> i & 1 == 1 && no_order(set, other, record));
                return (never || apart).then(|| UnfitCallee::Named {
                    name: name.to_string(),
                    arity: arg_sets.len(),
                    pos,
                });
            }
            let takes = builtin_takes(name, pos)?;
            let taken = takes | record | NONE | if takes & INT != 0 { ANY_INT } else { 0 };
            (kinds(set) & taken == 0).then(|| UnfitCallee::Builtin { name: name.to_string(), pos })
        }
        Callee::Partial { name, bound } => {
            let shifted = bound as usize + pos;
            let full_arity = bound as usize + arg_sets.len();
            if let Some(&(.., row)) = ctx.groups.get(&(name, full_arity)) {
                let owed = ctx.owed[row as usize + shifted];
                if owed.takes & TOP == TOP && owed.beside == 0 {
                    return None;
                }
                let never = kinds(set) & (owed.takes | record | NONE) == 0;
                let apart = (arg_sets.iter().enumerate().take(64)).any(|(i, &other)| {
                    let s = bound as usize + i;
                    s < 64 && owed.beside >> s & 1 == 1 && no_order(set, other, record)
                });
                return (never || apart).then(|| UnfitCallee::Named {
                    name: name.to_string(),
                    arity: full_arity,
                    pos: shifted,
                });
            }
            let takes = builtin_takes(name, shifted)?;
            let taken = takes | record | NONE | if takes & INT != 0 { ANY_INT } else { 0 };
            (kinds(set) & taken == 0)
                .then(|| UnfitCallee::Builtin { name: name.to_string(), pos: shifted })
        }
        Callee::Lambda { decl, params, body, span } => {
            if params.len() != arg_sets.len() || pos >= params.len() {
                return None;
            }
            let key = (decl, span);
            if !ctx.lambda_owed.contains_key(&key) {
                let computed = crate::owed::lambda_owed(&ctx.groups, &ctx.owed, params, body);
                ctx.lambda_owed.insert(key, computed);
            }
            let owed = ctx.lambda_owed[&key][pos];
            if owed.takes & TOP == TOP && owed.beside == 0 {
                return None;
            }
            let never = kinds(set) & (owed.takes | record | NONE) == 0;
            let apart = (arg_sets.iter().enumerate().take(64))
                .any(|(i, &other)| owed.beside >> i & 1 == 1 && no_order(set, other, record));
            (never || apart).then_some(UnfitCallee::Lambda { decl, span, pos })
        }
        Callee::Unknown => None,
    }
}

/// Checks whether a single argument `set` violates what `callee` owes at
/// parameter `callee_pos` (used when forwarding another parameter to a callback).
fn callee_unfit_single<'a>(
    ctx: &mut Ctx<'a>,
    callee: Callee<'a>,
    callee_pos: usize,
    set: Set,
) -> Option<UnfitCallee> {
    if !ctx.for_check || !known(set) {
        return None;
    }
    let record = if ctx.stands_for_a_value { RECS } else { 0 };
    match callee {
        Callee::Named(name) => {
            // Find any group of `name` that has a parameter at `callee_pos`;
            // if every matching group rejects `set`, flag the first one.
            let mut matched = false;
            let mut offending = None;
            for (&(gname, arity), &(.., row)) in &ctx.groups {
                if gname != name || callee_pos >= arity {
                    continue;
                }
                matched = true;
                let owed = ctx.owed[row as usize + callee_pos];
                if owed.takes & TOP == TOP || kinds(set) & (owed.takes | record | NONE) != 0 {
                    return None;
                }
                if offending.is_none() {
                    offending =
                        Some(UnfitCallee::Named { name: name.to_string(), arity, pos: callee_pos });
                }
            }
            if matched {
                return offending;
            }
            let takes = builtin_takes(name, callee_pos)?;
            let taken = takes | record | NONE | if takes & INT != 0 { ANY_INT } else { 0 };
            (kinds(set) & taken == 0)
                .then(|| UnfitCallee::Builtin { name: name.to_string(), pos: callee_pos })
        }
        Callee::Partial { name, bound } => {
            let shifted = bound as usize + callee_pos;
            let mut matched = false;
            let mut offending = None;
            for (&(gname, arity), &(.., row)) in &ctx.groups {
                if gname != name || shifted >= arity {
                    continue;
                }
                matched = true;
                let owed = ctx.owed[row as usize + shifted];
                if owed.takes & TOP == TOP || kinds(set) & (owed.takes | record | NONE) != 0 {
                    return None;
                }
                if offending.is_none() {
                    offending =
                        Some(UnfitCallee::Named { name: name.to_string(), arity, pos: shifted });
                }
            }
            if matched {
                return offending;
            }
            let takes = builtin_takes(name, shifted)?;
            let taken = takes | record | NONE | if takes & INT != 0 { ANY_INT } else { 0 };
            (kinds(set) & taken == 0)
                .then(|| UnfitCallee::Builtin { name: name.to_string(), pos: shifted })
        }
        Callee::Lambda { decl, params, body, span } => {
            if callee_pos >= params.len() {
                return None;
            }
            let key = (decl, span);
            if !ctx.lambda_owed.contains_key(&key) {
                let computed = crate::owed::lambda_owed(&ctx.groups, &ctx.owed, params, body);
                ctx.lambda_owed.insert(key, computed);
            }
            let owed = ctx.lambda_owed[&key][callee_pos];
            if owed.takes & TOP == TOP {
                return None;
            }
            (kinds(set) & (owed.takes | record | NONE) == 0).then_some(UnfitCallee::Lambda {
                decl,
                span,
                pos: callee_pos,
            })
        }
        Callee::Unknown => None,
    }
}

/// Records or clears an `Outcome::Unfit` arrival together with its offending
/// callback callee.
#[inline]
fn note_fit_callee(
    ctx: &mut Ctx<'_>,
    called: &str,
    at: crate::diag::Span,
    pos: usize,
    set: Set,
    offending: Option<UnfitCallee>,
) {
    if !ctx.for_check {
        return;
    }
    let unfit = offending.is_some();
    note_fit(ctx, called, at, pos, set, unfit);
    if unfit || !ctx.unfit_callees.is_empty() {
        let arrival = Arrival::new(ctx.current_index as u32, called, at, pos, Outcome::Unfit);
        match offending {
            Some(c) => {
                ctx.unfit_callees.insert(arrival, c);
            }
            None => {
                ctx.unfit_callees.remove(&arrival);
            }
        }
    }
}

/// Checks calls to a higher-order group whose body unconditionally forwards
/// parameter `arg_pos` to callback parameter `fn_pos` (e.g. `run_on double "hi"`).
fn note_param_calls<'a>(
    ctx: &mut Ctx<'a>,
    name: &str,
    at: crate::diag::Span,
    row: u32,
    args: &'a [Expr],
    arg_sets: &[Set],
    env: &Env<'a>,
) {
    if !ctx.for_check {
        return;
    }
    let Some(calls) = ctx.param_calls.get(&row).cloned() else { return };
    for (fn_pos, callee_pos, arg_pos) in calls {
        let (fn_pos, callee_pos, arg_pos) =
            (fn_pos as usize, callee_pos as usize, arg_pos as usize);
        if fn_pos >= args.len() || arg_pos >= arg_sets.len() {
            continue;
        }
        let mut offending = None;
        match &args[fn_pos] {
            Expr::Ident(n, _, _) => match env.get(n) {
                Some(_) => {
                    if let Some(Function::Parameter(param)) = held_by(ctx, n, env) {
                        for idx in 0..ctx.holds[&param].len() {
                            let callee = ctx.holds[&param][idx];
                            if let Some(c) =
                                callee_unfit_single(ctx, callee, callee_pos, arg_sets[arg_pos])
                            {
                                offending = Some(c);
                                break;
                            }
                        }
                    }
                }
                None if declares_function(ctx, n) => {
                    offending = callee_unfit_single(
                        ctx,
                        Callee::Named(n.as_str()),
                        callee_pos,
                        arg_sets[arg_pos],
                    );
                }
                None => {}
            },
            Expr::Lambda { params, body, span } => {
                let callee = Callee::Lambda { decl: ctx.current_index, params, body, span: *span };
                offending = callee_unfit_single(ctx, callee, callee_pos, arg_sets[arg_pos]);
            }
            Expr::Partial(n, _) => {
                let callee = Callee::Partial { name: n.as_str(), bound: 0 };
                offending = callee_unfit_single(ctx, callee, callee_pos, arg_sets[arg_pos]);
            }
            Expr::App { head: phead, args: pargs, piped: false, .. }
                if matches!(phead.as_ref(), Expr::Partial(..)) =>
            {
                let Expr::Partial(n, _) = phead.as_ref() else { unreachable!() };
                let callee =
                    Callee::Partial { name: n.as_str(), bound: pargs.len().min(255) as u8 };
                offending = callee_unfit_single(ctx, callee, callee_pos, arg_sets[arg_pos]);
            }
            _ => {}
        }
        if offending.is_some() {
            note_fit_callee(ctx, name, at, arg_pos, arg_sets[arg_pos], offending);
        }
    }
}

/// The parameter an arm hands back whole: read from `ctx.returned.whole` when
/// outcomes ran, or computed through `crate::outcomes::whole` when the program
/// has no named outcomes so there is one source of truth.
fn whole_param(ctx: &Ctx<'_>, decl: usize) -> Option<usize> {
    match ctx.returned.whole.is_empty() {
        true => crate::outcomes::whole(&ctx.program.fns[decl]),
        false => ctx.returned.whole[decl],
    }
    .map(|p| p as usize)
}

/// A call through a parameter that holds functions calls each of them, holds
/// arguments to what each callee owes, and returns the joined answer when every
/// possible callee is known.
fn call_through(
    ctx: &mut Ctx<'_>,
    param: u32,
    called_name: &str,
    call_span: crate::diag::Span,
    arg_sets: &[Set],
) -> Set {
    let callees = ctx.holds[&param].clone();
    let has_unknown = is_unknown_hold(ctx, param);
    call_callees(ctx, &callees, has_unknown, called_name, call_span, arg_sets)
}

/// Evaluates and checks a call through a known slice of concrete callees
/// (whether from a callback parameter or a record field).
fn call_callees<'a>(
    ctx: &mut Ctx<'a>,
    callees: &[Callee<'a>],
    mut has_unknown: bool,
    called_name: &str,
    call_span: crate::diag::Span,
    arg_sets: &[Set],
) -> Set {
    if callees.is_empty() {
        return TOP;
    }
    // Library combinators (such as `std/list/fold` and `std/list/each`) call
    // user callbacks on `TOP` container elements and are never blamed inside
    // their own bodies; keep their fast path and `TOP` result unchanged.
    if crate::library::is_library_file(&ctx.program.fns[ctx.current_index].file) {
        for &callee in callees {
            if let Callee::Named(name) = callee {
                let Some(&(start, end, _)) = ctx.groups.get(&(name, arg_sets.len())) else {
                    continue;
                };
                for k in start as usize..end as usize {
                    let arm = ctx.group_members[k];
                    for (p, set) in arg_sets.iter().enumerate() {
                        widen_param(ctx, arm, p, *set);
                    }
                }
            }
        }
        return TOP;
    }
    let mut out: Set = 0;
    for pos in 0..arg_sets.len() {
        let mut offending = None;
        for &callee in callees {
            if let Some(c) = callee_unfit(ctx, callee, arg_sets, pos) {
                offending = Some(c);
                break;
            }
        }
        note_fit_callee(ctx, called_name, call_span, pos, arg_sets[pos], offending);
    }
    for &callee in callees {
        match callee {
            Callee::Named(name) => {
                if let Some(&(start, end, _)) = ctx.groups.get(&(name, arg_sets.len())) {
                    for k in start as usize..end as usize {
                        if ctx.passed_over[k] {
                            continue;
                        }
                        let arm = ctx.group_members[k];
                        for (p, set) in arg_sets.iter().enumerate() {
                            widen_param(ctx, arm, p, *set);
                        }
                        mark_reader(ctx, arm);
                        let whole = whole_param(ctx, arm).and_then(|p| {
                            let at = ctx.param_starts[arm] as usize + p;
                            let held = match ctx.program.fns[arm].params[p] {
                                Pattern::Annotated { .. } => {
                                    as_named(ctx.returns[arm], arg_sets[p])
                                }
                                _ => arg_sets[p] & !ctx.shadow[at] & !KNOWN,
                            };
                            (held & DESC == 0).then_some(held)
                        });
                        if let Some(held) = whole {
                            out |= (ctx.returns[arm] & THUNK) | held;
                        } else {
                            out |= ctx.returns[arm];
                        }
                    }
                } else if crate::check::BUILTINS
                    .contains(&name.strip_prefix("builtin_").unwrap_or(name))
                {
                    out |= builtin_answer(name, arg_sets);
                } else {
                    has_unknown = true;
                }
            }
            Callee::Partial { name, bound } => {
                let full_arity = bound as usize + arg_sets.len();
                if let Some(&(start, end, _)) = ctx.groups.get(&(name, full_arity)) {
                    for k in start as usize..end as usize {
                        if ctx.passed_over[k] {
                            continue;
                        }
                        let arm = ctx.group_members[k];
                        mark_reader(ctx, arm);
                        let whole = whole_param(ctx, arm).and_then(|p| {
                            if p < bound as usize {
                                return None;
                            }
                            let at = ctx.param_starts[arm] as usize + p;
                            let arg = arg_sets[p - bound as usize];
                            let held = match ctx.program.fns[arm].params[p] {
                                Pattern::Annotated { .. } => as_named(ctx.returns[arm], arg),
                                _ => arg & !ctx.shadow[at] & !KNOWN,
                            };
                            (held & DESC == 0).then_some(held)
                        });
                        if let Some(held) = whole {
                            out |= (ctx.returns[arm] & THUNK) | held;
                        } else {
                            out |= ctx.returns[arm];
                        }
                    }
                } else {
                    has_unknown = true;
                }
            }
            Callee::Lambda { decl, params, body, span } => {
                if params.len() == arg_sets.len() {
                    if let Expr::Ident(p, ..) = body {
                        if let Some(k) = params.iter().position(|(n, _)| n == p) {
                            out |= arg_sets[k];
                            continue;
                        }
                    }
                    out |= ctx.lambda_answers.get(&(decl, span)).copied().unwrap_or(TOP);
                } else {
                    has_unknown = true;
                }
            }
            Callee::Unknown => {
                has_unknown = true;
            }
        }
    }
    if has_unknown {
        TOP
    } else {
        let mut res = out & !KNOWN;
        if res & NAMED != 0 {
            res = (res & !NAMED) | REC;
        }
        res
    }
}

/// A declaration's answer has widened, so everyone who read it is walked
/// again — this round as well as the next. A reader the sweep has not reached
/// yet takes the new answer now instead of costing a whole round to hear about
/// it, and one already behind the cursor is simply not walked again.
#[inline]
fn wake_readers(ctx: &mut Ctx<'_>, decl: usize) {
    let w = ctx.reader_words;
    let mut scratch = std::mem::take(&mut ctx.reader_scratch);
    scratch.clear();
    scratch.extend_from_slice(&ctx.readers[decl * w..(decl + 1) * w]);
    for (word, &row) in scratch.iter().enumerate() {
        let mut bits = row;
        while bits != 0 {
            let r = word * 64 + bits.trailing_zeros() as usize;
            bits &= bits - 1;
            ctx.dirty[r] = true;
            ctx.dirty_next[r] = true;
        }
    }
    ctx.reader_scratch = scratch;
}

/// `decl`'s answer feeds the declaration being walked, so a change to it must
/// wake that one.
fn mark_reader(ctx: &mut Ctx<'_>, decl: usize) {
    let at = decl * ctx.reader_words + ctx.current_index / 64;
    ctx.readers[at] |= 1u64 << (ctx.current_index % 64);
}

// PINNED INLINE, measured rather than assumed. This is three lines and every
// caller is a hot fixpoint site, and LLVM inlined it at all of them until the
// shadow load below was added — after which it outlined, and the profile read
// 584,011 instructions against a main that spent none here under this name.
// That figure is the call, not the mask: forcing the inline back leaves the
// load in place and the row falls by most of it.
#[inline(always)]
/// Whether an arm's patterns could match a call's arguments, read from the
/// literals alone: a literal pattern against a different literal argument
/// cannot, a record or nullary pattern against a literal cannot, and
/// anything else is taken to match. A module constant bound to a string
/// literal counts as that literal (a declaration's name cannot be rebound,
/// so the constant is the only thing the name can mean), and an
/// interpolated string with fixed text in it cannot match a shorter one.
pub fn arm_can_run(params: &[Pattern], args: &[Expr], consts: &Consts<'_>) -> bool {
    params.iter().zip(args).all(|(param, arg)| {
        // THE PATTERN IS ASKED FIRST, and it is asked first because most
        // patterns are binders. A binder matches whatever it is handed, so
        // the `_` arm below needs nothing at all from the argument -- and
        // reading the argument's shape up front meant every binder paid for
        // a `consts` lookup on an `Ident` and a walk of every template part
        // on a `Str`, then threw the answer away. Each arm now asks for
        // exactly what it reads. The answers are identical: `str_shape` and
        // `is_literal` are pure, so computing them later, or not at all,
        // cannot change what this returns.
        match param {
            Pattern::StrLit(s, _) => match str_shape(arg, consts) {
                Some((Some(exact), _)) => exact == s,
                Some((None, fixed)) => s.len() >= fixed,
                None => true,
            },
            Pattern::IntLit(n, _) => match arg {
                Expr::Int(l, _) => l == n,
                _ => true,
            },
            Pattern::Nullary(..) | Pattern::Ctor { .. } | Pattern::Keyed { .. } => {
                !is_literal(arg, consts)
            }
            _ => true,
        }
    })
}

/// The exact text an argument is, if it is one literal, and the least length
/// it can have. `None` when the argument is not a string the reader can see
/// through. Split out of `arm_can_run` so the arms that do not read it do
/// not pay for it.
#[inline(always)]
fn str_shape<'a>(arg: &'a Expr, consts: &Consts<'a>) -> Option<(Option<&'a str>, usize)> {
    match arg {
        Expr::Str(parts, _) => {
            let fixed: usize = parts
                .iter()
                .map(|p| match p {
                    TemplatePart::Lit(s) => s.len(),
                    TemplatePart::Interp(_) => 0,
                })
                .sum();
            let exact = match parts.as_slice() {
                [] => Some(""),
                [TemplatePart::Lit(s)] => Some(s.as_str()),
                _ => None,
            };
            Some((exact, fixed))
        }
        Expr::Ident(name, _, _) => consts.get(name.as_str()).map(|s| (Some(*s), s.len())),
        _ => None,
    }
}

/// Whether an argument is a literal a shape pattern cannot match. The string
/// half asks `consts` only for an `Ident`, which is the one form whose answer
/// is not already in the expression.
#[inline(always)]
fn is_literal(arg: &Expr, consts: &Consts<'_>) -> bool {
    match arg {
        Expr::Str(..) | Expr::Int(..) | Expr::Float(..) => true,
        Expr::Ident(name, _, _) => consts.contains_key(name.as_str()),
        _ => false,
    }
}

/// A program's constants that are one string literal, by name: the only
/// value such a name can mean, since a declaration's name cannot be rebound.
/// The module constants a reader may take as their literal text.
///
/// The type is named here because inference owns the map: a reader outside
/// this module that spells the hasher itself goes out of step the moment
/// this module changes it, and the ratchet's `compile_ir` mutation changes
/// exactly that. It did, and the mutation stopped building rather than
/// turning its gate red.
pub type Consts<'a> = HashMap<&'a str, &'a str>;

pub fn literal_consts(program: &Program) -> Consts<'_> {
    let mut consts: HashMap<&str, &str> = HashMap::default();
    for d in program.fns.iter().filter(|d| d.params.is_empty()) {
        if let [Stmt::Expr(Expr::Str(parts, _))] = d.body.as_slice() {
            if let [TemplatePart::Lit(text)] = parts.as_slice() {
                consts.insert(d.name.as_str(), text.as_str());
            }
        }
    }
    consts
}

fn widen_param(ctx: &mut Ctx<'_>, decl: usize, param: usize, set: Set) {
    let at = ctx.param_starts[decl] as usize + param;
    // The call is asked where it is written, so a parameter carries neither
    // `MISS` nor `ZERO`: the arm it reaches is not where either came from.
    let mut set = set & !ctx.shadow[at] & !(KNOWN | RUN);
    // An outcome is held against what the body does with the name, at the call
    // (`outcomes::Refusals`); inside, it is some record.
    if set & NAMED != 0 {
        set = (set & !NAMED) | REC;
    }
    if ctx.params[at] | set != ctx.params[at] {
        ctx.params[at] = joined(ctx.params[at], set);
        ctx.changed = true;
        ctx.dirty_next[decl] = true;
    }
}

fn eval_call<'a>(
    ctx: &mut Ctx<'a>,
    head: &'a Expr,
    args: &'a [Expr],
    env: &mut Env<'a>,
    piped: bool,
) -> Set {
    // A `Set` is a u16 and a call's arity is almost always small, so the
    // eight that fit here never reach the allocator. dhat put this line at
    // 8,309 blocks — 13.4% of every allocation the front end makes — for
    // vectors holding one to three sixteen-bit values.
    if let Expr::Ident(name, _, _) = head {
        let bare = name.as_str().strip_prefix("builtin_").unwrap_or(name.as_str());
        if bare == "concur" && args.len() == 2 && env.get(name.as_str()).is_none() {
            if let Expr::List(items, _) = &args[0] {
                let mut yields = Vec::with_capacity(items.len());
                let mut any_desc = false;
                for item in items {
                    let raw = eval_expr(ctx, item, env);
                    if raw & DESC != 0 {
                        any_desc = true;
                        yields.push((raw & !EFFECT) | desc_yield_of(ctx, item));
                    } else {
                        yields.push(raw);
                    }
                }
                if let Expr::Ident(n, ..) = &args[1] {
                    if matches!(n.as_str(), "none" | "done") {
                        if n.as_str() == "none" {
                            for (item, &set) in
                                items.iter().zip(yields.iter()).take(items.len().saturating_sub(1))
                            {
                                note_unread(ctx, item.span(), set);
                            }
                        }
                        let answer = yields.last().copied().unwrap_or(MISSING);
                        if !any_desc {
                            return answer;
                        }
                        *ctx.boxed.entry((ctx.current_index, args[1].span())).or_insert(0) |=
                            answer;
                        return answer | EFFECT;
                    }
                }
                let mut inner = env.child(items.len());
                let rec_mark = ctx.local_records.len();
                let cal_mark = ctx.local_callees.len();
                let mut cursor = &args[1];
                let mut at = 0usize;
                let mut matched = true;
                while at < yields.len() {
                    let Expr::Lambda { params, body, .. } = cursor else {
                        matched = false;
                        break;
                    };
                    for (p, p_span) in params {
                        let set = yields.get(at).copied().unwrap_or(TOP);
                        if p.as_str() == "_" {
                            note_unread(ctx, *p_span, set);
                        }
                        if !ctx.record_sites.is_empty() {
                            if let Some(item) = items.get(at) {
                                let sites = expr_records(ctx, item, env);
                                if !sites.is_empty() {
                                    ctx.local_records.push((inner.0.len() as u32, sites));
                                }
                            }
                        }
                        inner.insert(p, set);
                        at += 1;
                    }
                    cursor = body;
                }
                if matched && at == yields.len() {
                    let answer = eval_expr(ctx, cursor, &mut inner);
                    ctx.local_records.truncate(rec_mark);
                    ctx.local_callees.truncate(cal_mark);
                    if !any_desc {
                        return answer;
                    }
                    *ctx.boxed.entry((ctx.current_index, args[1].span())).or_insert(0) |= answer;
                    return answer | EFFECT;
                }
                ctx.local_records.truncate(rec_mark);
                ctx.local_callees.truncate(cal_mark);
            }
        }
    }
    let mut inline = [0 as Set; 8];
    let mut spill: Vec<Set> = Vec::new();
    let folds = calls_shipped_fold(ctx, head, args, env);
    let arg_sets: &mut [Set] = match args.len() <= inline.len() {
        true => {
            for (i, a) in args.iter().enumerate() {
                inline[i] = match folds && i == 2 {
                    true => eval_fold_step(ctx, a, inline[1], env),
                    false => eval_argument(ctx, head, args, i, &inline[..i], env),
                };
            }
            &mut inline[..args.len()]
        }
        false => {
            for i in 0..args.len() {
                let s = eval_argument(ctx, head, args, i, &spill[..i], env);
                spill.push(s);
            }
            &mut spill
        }
    };
    // an applied lambda is a binding in disguise — the fusion pass emits
    // these — and skipping its body hid every call inside it from the param
    // fixpoint, which is how a list-taking callee once "proved" int-only and
    // crossed the ABI as a smuggled pointer. Step the beta: bind the
    // argument sets and walk the body.
    if let Expr::Lambda { params, body, span } = head {
        // A line that does IO with the lines below it: the executor runs the
        // line and hands them what it yields, never the description itself.
        // The whole is then a description too, the one the executor runs
        // next, so DESC rides along with what the lines below answer.
        let ran = piped && arg_sets[0] & DESC != 0;
        if ran {
            arg_sets[0] = (arg_sets[0] & !EFFECT) | desc_yield_of(ctx, &args[0]);
            if let [(only, at)] = params.as_slice() {
                if only.as_str() == "_" {
                    note_unread(ctx, *at, arg_sets[0]);
                }
            }
        }
        let mut inner = env.child(params.len());
        let rec_mark = ctx.local_records.len();
        let cal_mark = ctx.local_callees.len();
        for ((p, _), (set, arg)) in params.iter().zip(arg_sets.iter().zip(args.iter())) {
            if !ctx.record_sites.is_empty() {
                let sites = expr_records(ctx, arg, env);
                if !sites.is_empty() {
                    ctx.local_records.push((inner.0.len() as u32, sites));
                }
            }
            inner.insert(p, *set);
        }
        let answer = eval_expr(ctx, body, &mut inner);
        if !ctx.record_sites.is_empty() {
            let sites = expr_records(ctx, body, &inner);
            if !sites.is_empty() {
                ctx.block_records.insert((ctx.current_index, *span), sites);
            }
        }
        ctx.local_records.truncate(rec_mark);
        ctx.local_callees.truncate(cal_mark);
        if !ran {
            return answer;
        }
        *ctx.boxed.entry((ctx.current_index, *span)).or_insert(0) |= answer;
        return answer | EFFECT;
    }
    let Expr::Ident(name, name_span, _) = head else {
        let _ = eval_expr(ctx, head, env);
        if !ctx.record_sites.is_empty() {
            if let Some((base, field, field_span)) = field_read_of(head) {
                let (callees, has_unknown) = field_callees_of(ctx, base, field, env);
                if !callees.is_empty() {
                    return call_callees(ctx, &callees, has_unknown, field, field_span, arg_sets);
                }
            }
        }
        return TOP;
    };
    if let Some(held_set) = env.get(name.as_str()) {
        ctx.boxed.insert((ctx.current_index, *name_span), TOP);
        if held_set == 0
            && !crate::library::is_library_file(&ctx.program.fns[ctx.current_index].file)
        {
            return 0;
        }
        if let Some(Function::Parameter(param)) = held_by(ctx, name, env) {
            return match piped {
                true => {
                    called_by_anyone(ctx, Function::Parameter(param));
                    TOP
                }
                false => call_through(ctx, param, name.as_str(), *name_span, arg_sets),
            };
        }
        if let Some((callees, has_unknown)) = local_callees_of(ctx, name, env) {
            if !piped && !callees.is_empty() {
                return call_callees(
                    ctx,
                    &callees,
                    has_unknown,
                    name.as_str(),
                    *name_span,
                    arg_sets,
                );
            }
        }
        return TOP;
    }
    note_arrivals(ctx, name, *name_span, arg_sets);
    if name == "if" {
        return arg_sets[1] | arg_sets[2];
    }
    if name == "print" {
        return EFFECT;
    }
    if let Some(&idx) = may_be_type(&ctx.type_name_slots, name.as_str())
        .then(|| ctx.type_names.get(name.as_str()))
        .flatten()
    {
        if !ctx.record_sites.is_empty() {
            for arg in args {
                let sites = expr_records(ctx, arg, env);
                if !sites.is_empty() {
                    escape_record_sites(ctx, &sites);
                }
            }
        }
        // constructing a declared type: grow each field's set by this arg's
        for (fi, argset) in arg_sets.iter().enumerate() {
            if let Some(slot) = ctx.type_fields[idx].get_mut(fi) {
                let refined = joined(*slot, *argset);
                if refined != *slot {
                    *slot = refined;
                    ctx.changed = true;
                    for &reader in &ctx.field_readers[idx] {
                        ctx.dirty[reader] = true;
                        ctx.dirty_next[reader] = true;
                    }
                }
            }
        }
        return ctx.outcomes.built(idx);
    }
    if name == "entry" {
        return REC;
    }
    if let Some(&(start, end, caught_at)) = ctx.groups.get(&(name.as_str(), args.len())) {
        let (start, end, caught_at) = (start as usize, end as usize, caught_at as usize);
        if !ctx.record_sites.is_empty() {
            for (pos, arg) in args.iter().enumerate() {
                let sites = expr_records(ctx, arg, env);
                if sites.is_empty() {
                    continue;
                }
                for k in start..end {
                    let arm = ctx.group_members[k];
                    if matches!(
                        ctx.program.fns[arm].params[pos],
                        Pattern::Var(..) | Pattern::Annotated { .. } | Pattern::Ctor { .. }
                    ) {
                        let to = ctx.param_starts[arm] + pos as u32;
                        let entry = ctx.param_records.entry(to).or_default();
                        let before = entry.len();
                        for &s in &sites {
                            if !entry.contains(&s) {
                                entry.push(s);
                            }
                        }
                        if entry.len() != before {
                            ctx.changed = true;
                            ctx.dirty_next[arm] = true;
                        }
                    }
                }
            }
        }
        let mut out: Set = 0;
        let mut handed: Set = 0;
        let mut alone = 0u64;
        let named = arg_sets.iter().any(|s| s & NAMED != 0);
        if ctx.for_check && named {
            let field = crate::ast::getter_field(name);
            for (pos, &set) in arg_sets.iter().enumerate() {
                let left = match field {
                    Some(field) => ctx.without_field(set, field),
                    None => set & ctx.turned_down[caught_at + pos],
                };
                note_named(ctx, name, *name_span, pos, left, set);
            }
        }
        note_unlisted(ctx, name, *name_span, caught_at, arg_sets);
        note_owed(ctx, name, *name_span, caught_at, arg_sets);
        if !ctx.param_calls.is_empty() {
            note_param_calls(ctx, name, *name_span, caught_at as u32, args, arg_sets, env);
        }
        let folded = folded(args, arg_sets, ctx.lambda_answer);
        let receiver = pinned_receiver(name, args, env);
        let mut every = KNOWN | NAMED;
        for k in start..end {
            let i = ctx.group_members[k];
            let params = &ctx.program.fns[i].params;
            if ctx.passed_over[k] {
                continue;
            }
            // An arm a literal argument cannot reach neither sees the call
            // nor answers it: `text/split s "\n"` never runs `split _ ""`,
            // so what that arm raises is not something this call can answer.
            // Nor does running the answer hand over what that arm's would,
            // which `group_yield` reads off `alone`.
            if !arm_can_run(params, args, &ctx.consts) {
                if k - start < 64 {
                    alone |= 1 << (k - start);
                }
                continue;
            }
            // A field read through a name annotated with its type runs that
            // type's getter arm and no other, so another record's field of
            // the same name, and the none it may hold, is not its answer.
            if receiver.is_some_and(|ty| !reads_type(&ctx.program.fns[i].params, ty)) {
                continue;
            }
            for (p, set) in arg_sets.iter().enumerate() {
                widen_param(ctx, i, p, *set);
            }
            // Where nothing says a none arrives, nothing says that what the
            // arm for one answers does. Where one cannot arrive, the arm
            // answers nothing.
            if k - start < 64 && params.iter().zip(&*arg_sets).any(|(p, s)| unasked_none(p, *s)) {
                if params.iter().zip(&*arg_sets).any(|(p, s)| never_none(p, *s)) {
                    alone |= 1 << (k - start);
                    continue;
                }
                mark_reader(ctx, i);
                alone |= 1 << (k - start);
                handed |= call_yield(ctx, i) & !KNOWN;
                out |= ctx.returns[i] & !KNOWN;
                every &= ctx.returns[i] & !KNOWN;
                continue;
            }
            // An arm that is one of its own parameters answers what this call
            // was handed there. Its own set joins every caller's. An effect
            // is left to that set, since what it hands over is not known here.
            let whole = whole_param(ctx, i).and_then(|p| {
                let at = ctx.param_starts[i] as usize + p;
                let held = match ctx.program.fns[i].params[p] {
                    Pattern::Annotated { .. } => as_named(ctx.returns[i], arg_sets[p]),
                    _ => arg_sets[p] & !ctx.shadow[at] & !KNOWN,
                };
                (held & DESC == 0 && k - start < 64).then_some(held)
            });
            if let Some(held) = whole {
                mark_reader(ctx, i);
                handed |= held;
                alone |= 1 << (k - start);
                out |= (ctx.returns[i] & THUNK) | held;
                every &= ctx.returns[i] | held;
                continue;
            }
            if named {
                let at = ctx.param_starts[i] as usize;
                for (p, set) in arg_sets.iter().enumerate() {
                    let answered = set & ctx.returned.answered[at + p];
                    if answered != 0 {
                        out |= answered | (set & RUN);
                    }
                    handed |= answered | (set & ctx.returned.yielded[at + p]);
                }
            }
            mark_reader(ctx, i);
            out |= match per_call_builtin(&ctx.program.fns[i]) {
                Some(builtin) => ctx.returns[i] & builtin_answer(builtin, arg_sets),
                None if folds && is_shipped_fold(&ctx.program.fns[i]) => ctx.returns[i] & folded,
                None => ctx.returns[i],
            };
            every &= ctx.returns[i];
        }
        let site = (ctx.current_index, *name_span);
        if handed != 0 || alone != 0 || ctx.handed.contains_key(&site) {
            let known = ctx.handed.entry(site).or_insert((0, alone));
            *known = (known.0 | handed, known.1 & alone);
        }
        if crate::ast::getter_field(name).is_some() {
            out = read_off_one(out, every);
        }
        if out & (KNOWN | NAMED) != 0 {
            let shipped = |k: &usize| ctx.program.fns[*k].file.starts_with("std/");
            if ctx.group_members[start..end].iter().all(shipped) {
                out = settled(ctx, head, *name_span, args, env).unwrap_or(out);
            }
        }
        return out;
    }
    if !ctx.record_sites.is_empty() {
        for arg in args {
            let sites = expr_records(ctx, arg, env);
            if !sites.is_empty() {
                escape_record_sites(ctx, &sites);
            }
        }
    }
    for (pos, &set) in arg_sets.iter().enumerate().filter(|(_, s)| *s & NAMED != 0) {
        if builtin_checked(name, pos).is_some_and(|takes| takes & REC == 0) {
            note_named(ctx, name, *name_span, pos, set, set);
        }
    }
    note_unfit_arguments(ctx, name, *name_span, arg_sets);
    let mut answer = builtin_answer(name, arg_sets);
    if answer & KNOWN != 0 {
        answer = settled(ctx, head, *name_span, args, env).unwrap_or(answer);
    }
    answer
}

/// What a call to the shipped library answers when every argument is written
/// out: the kind of the one value it has. `text/to_int "42"` is an int, and
/// the none its other callers may get is not something this call can answer.
/// The interpreter is the oracle, so it is asked. A program's own functions
/// are not run here, since nothing says one of them ends.
fn settled(
    ctx: &mut Ctx<'_>,
    head: &Expr,
    at: crate::diag::Span,
    args: &[Expr],
    env: &Env<'_>,
) -> Option<Set> {
    let site = (ctx.current_index, at);
    if let Some(&known) = ctx.settled.get(&site) {
        return known;
    }
    let args: Option<Vec<Expr>> = args.iter().map(|a| written_out(ctx, a, env, 8)).collect();
    let Some(args) = args else {
        ctx.settled.insert(site, None);
        return None;
    };
    let program = ctx.program;
    let oracle = ctx.oracle.get_or_insert_with(|| crate::eval::Interp::copying(program));
    let call = Expr::App { piped: false, head: Box::new(head.clone()), args, span: at };
    let answer = oracle.answer(&call);
    if ctx.for_check {
        if let Some(value @ crate::eval::Value::Record { .. }) = &answer {
            ctx.told.insert(site, crate::eval::render(oracle, value, true));
        }
    }
    let known = answer.and_then(|value| kind_of(ctx, &value));
    ctx.settled.insert(site, known);
    known
}

/// `e` with each name in it replaced by the literal it stands for, or nothing
/// where part of it is only known when the program runs. `depth` bounds the
/// walk, since a constant may name itself.
fn written_out(ctx: &Ctx<'_>, e: &Expr, env: &Env<'_>, depth: u8) -> Option<Expr> {
    let deeper = depth.checked_sub(1)?;
    let inner = |e: &Expr| written_out(ctx, e, env, deeper);
    Some(match e {
        Expr::Int(..) | Expr::Float(..) => e.clone(),
        Expr::List(items, at) => Expr::List(items.iter().map(inner).collect::<Option<_>>()?, *at),
        Expr::Str(parts, at) => {
            let part = |p: &TemplatePart| match p {
                TemplatePart::Lit(_) => Some(p.clone()),
                TemplatePart::Interp(held) => inner(held).map(TemplatePart::Interp),
            };
            Expr::Str(parts.iter().map(part).collect::<Option<_>>()?, *at)
        }
        Expr::Ident(name, _, _) => {
            let bound = ctx.facts.iter().rev().find_map(|f| match f {
                Fact::NamedLiteral(n, held) if n == name => Some(*held),
                _ => None,
            });
            match bound {
                Some(held) => inner(held)?,
                None => inner(constant(ctx, name, env)?)?,
            }
        }
        _ => return None,
    })
}

/// The set of one value, or nothing for a kind no call written out is asked
/// about.
fn kind_of(ctx: &Ctx<'_>, value: &crate::eval::Value) -> Option<Set> {
    use crate::eval::Value;
    Some(match value {
        Value::Int(_) => ANY_INT,
        Value::Float(_) => FLOAT,
        Value::True => TRUE,
        Value::False => FALSE,
        Value::NoneV => MISSING,
        Value::Str(_) => STR,
        Value::Bytes(_) => BYTES,
        Value::List(_) => LIST,
        Value::Map(_) => MAP,
        Value::Record { ty, .. } => {
            ctx.type_names.get(&**ty).map_or(REC, |&i| ctx.outcomes.built(i))
        }
        _ => return None,
    })
}

/// The record type a getter call reads, when its one argument is a name an
/// annotated parameter bound: `r.body` inside `fn size r:letter` reads a
/// `letter`.
fn pinned_receiver<'a>(name: &str, args: &[Expr], env: &Env<'a>) -> Option<&'a str> {
    crate::ast::getter_field(name)?;
    match args {
        [Expr::Ident(arg, _, _)] => env.pinned(arg.as_str()),
        _ => None,
    }
}

/// `MISS` or `ZERO` when a field read not yet rewritten to a getter call is
/// known to answer a none or what a zero divisor does. A module checked alone is read this way, and it answers as
/// the getter's arms do in `eval_call`: every record the read could be of
/// has to hold one.
fn field_miss(ctx: &Ctx<'_>, base: &Expr, field: &str, env: &Env<'_>) -> Set {
    let pinned = match base {
        Expr::Ident(name, _, _) => env.pinned(name),
        _ => None,
    };
    let mut held = KNOWN;
    let mut read = false;
    for (ty, sets) in ctx.program.types.iter().zip(&ctx.type_fields) {
        if pinned.is_some_and(|p| !same_type(&ty.name, p)) {
            continue;
        }
        if let Some(at) = ty.fields.iter().position(|(name, ..)| name == field) {
            held &= sets[at];
            read = true;
        }
    }
    match read {
        true => held,
        false => 0,
    }
}

/// Whether two spellings name one type, by the last segment of each.
fn same_type(a: &str, b: &str) -> bool {
    crate::ast::bare_name(a) == crate::ast::bare_name(b)
}

/// Whether a getter arm reads `ty`. Names are compared by their last segment,
/// so a type spelled with its module and without is the same type, and two
/// types of one name in different modules are never told apart here: the arm
/// is kept, which is what reading every arm did before.
fn reads_type(params: &[Pattern], ty: &str) -> bool {
    match params.first() {
        Some(Pattern::Ctor { ty: arm, .. }) => same_type(arm, ty),
        _ => true,
    }
}

/// What a description's execution hands a bound continuation, syntactically:
/// the yield of the lexical description expression. Anything unrecognized is
/// conservatively any value.
/// desc_yield with one level of binding lookthrough: an ident that names a
/// tracked desc-valued local answers with that local's recorded yield.
fn desc_yield_of<'a>(ctx: &mut Ctx<'a>, e: &'a Expr) -> Set {
    if let Expr::Ident(name, _, _) = e {
        if let Some(y) = ctx.yields.get(name.as_str()) {
            return *y;
        }
    }
    desc_yield(ctx, e)
}

/// What calling declaration `i` hands a bound continuation. A plain answer is
/// the yield itself; an answer that is another description is run by the
/// executor in turn, so what arrives is that description's own yield.
fn call_yield(ctx: &Ctx<'_>, i: usize) -> Set {
    let r = ctx.returns[i];
    match r & DESC != 0 {
        true => (r & !EFFECT) | ctx.decl_yields[i],
        false => r,
    }
}

/// What a field read answers, of `out`, every record's field joined. Two
/// records may share a field's name, and a read off a value whose type nobody
/// wrote runs the getter of one of them. Its none is known to arrive when each
/// of them can hold one, which is what `every` says.
fn read_off_one(out: Set, every: Set) -> Set {
    let known = out & (!(KNOWN | NAMED) | every);
    match out & NAMED & !every {
        0 => known,
        _ => known | REC,
    }
}

/// Whether `pat` is `none` and nothing says one arrives in `set`.
fn unasked_none(pat: &Pattern, set: Set) -> bool {
    set & MISS == 0 && matches!(pat, Pattern::Nullary(name, _) if name == "none")
}

/// Whether `pat` is `none` and `set` says that what arrives is not one.
fn never_none(pat: &Pattern, set: Set) -> bool {
    set & NONE == 0 && unasked_none(pat, set)
}

/// What `f:web/refused` with `f` under it answers a call that hands it `set`:
/// of the outcomes the typeset lists, the ones the call can be.
fn as_named(answer: Set, set: Set) -> Set {
    answer & (set | !NAMED)
}

/// The declarations `name` dispatches over at this arity, joined. `None` when
/// the name is a builtin or anything else the program did not declare.
fn group_yield<'a>(
    ctx: &mut Ctx<'a>,
    name: &'a str,
    arity: usize,
    at: crate::diag::Span,
) -> Option<Set> {
    let (start, end, _) = *ctx.groups.get(&(name, arity))?;
    let site = (ctx.current_index, at);
    let (mut out, alone) = ctx.handed.get(&site).copied().unwrap_or((0, 0));
    let mut every = KNOWN | NAMED;
    for k in start as usize..end as usize {
        let nth = k - start as usize;
        if ctx.passed_over[k] || (nth < 64 && alone >> nth & 1 == 1) {
            continue;
        }
        let i = ctx.group_members[k];
        mark_reader(ctx, i);
        let handed_on = call_yield(ctx, i);
        out |= handed_on;
        every &= handed_on;
    }
    if crate::ast::getter_field(name).is_some() {
        out = read_off_one(out, every);
    }
    Some(out)
}

fn desc_yield<'a>(ctx: &mut Ctx<'a>, e: &'a Expr) -> Set {
    fn base(n: &str) -> &str {
        let n = n.strip_prefix("builtin_").unwrap_or(n);
        crate::ast::bare_name(n)
    }
    match e {
        // the io constants referenced bare: stdin yields the input string,
        // args the argument list
        Expr::Ident(n, _, _) if base(n) == "stdin" => STR,
        // the next line, or `done` once the input has ended
        Expr::Ident(n, _, _) if base(n) == "read_line" => STR | DONE,
        Expr::Ident(n, _, _) if base(n) == "args" => LIST,
        Expr::Ident(n, _, _) if base(n) == "now" => INT,
        // an `if` yields whichever branch runs
        Expr::App { head, args, piped: false, .. }
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == "if") && args.len() == 3 =>
        {
            desc_yield_of(ctx, &args[1]) | desc_yield_of(ctx, &args[2])
        }
        // A chain step through a lambda: the executor hands the yield to the
        // lambda, so what the whole chain yields is what the lambda's body
        // does. This is the shape `os/read_file` is written in.
        Expr::App { head: h, piped: true, .. } => {
            let Expr::Lambda { body, span, .. } = h.as_ref() else { unreachable!() };
            match ctx.boxed.get(&(ctx.current_index, *span)) {
                Some(&held) if held & (DESC | REFUSED) == 0 => held,
                Some(&held) => (held & !EFFECT) | desc_yield_of(ctx, body),
                None => desc_yield_of(ctx, body),
            }
        }
        // A concurrent wave yields what its continuation body yields (or its
        // last item when k is `none`).
        Expr::App { head, args, .. }
            if args.len() == 2
                && matches!(head.as_ref(), Expr::Ident(n, _, _) if base(n) == "concur") =>
        {
            if matches!(&args[1], Expr::Ident(n, ..) if matches!(n.as_str(), "none" | "done")) {
                let fallback = match &args[0] {
                    Expr::List(items, _) => items.last().map_or(MISSING, |e| desc_yield_of(ctx, e)),
                    _ => TOP,
                };
                return match ctx.boxed.get(&(ctx.current_index, args[1].span())) {
                    Some(&held) if held & (DESC | REFUSED) == 0 => held,
                    Some(&held) => (held & !EFFECT) | fallback,
                    None => fallback,
                };
            }
            let mut cursor = &args[1];
            while let Expr::Lambda { body, .. } = cursor {
                cursor = body;
            }
            match ctx.boxed.get(&(ctx.current_index, args[1].span())) {
                Some(&held) if held & (DESC | REFUSED) == 0 => held,
                Some(&held) => (held & !EFFECT) | desc_yield_of(ctx, cursor),
                None => desc_yield_of(ctx, cursor),
            }
        }
        // A name the program declared: the fixpoint has walked its body and
        // knows what running its answer hands over. Asked before the builtin
        // table below, so a wrapper a program writes answers from its own body
        // rather than from whatever a table happened to list.
        //
        // It reaches as far as the declarations a wrapper is written over. A
        // body that is a bare builtin call — `net/read c` is
        // `builtin_net_read c.handle`, and nothing follows it — has no
        // declaration to ask, and the table below is what answers. Which is
        // why the table is checked against the set of builtins that answer a
        // description, in tests/every_effect_builtin_says_what_it_yields.rs.
        //
        // `REFUSED` beside an answer is the reason the system gave for not
        // doing the work, which `std/os` and `std/net` name.
        Expr::App { head, args, .. } => {
            if let Expr::Ident(n, span, _) = head.as_ref() {
                // Called by a name the declaration binds, so no function of the
                // program's and no builtin says what it hands on. In a module
                // the importer's functions sit in the table under bare names,
                // and an imported module's parameter may share one's.
                if ctx.boxed.contains_key(&(ctx.current_index, *span)) {
                    return TOP;
                }
                if let Some(y) = group_yield(ctx, n.as_str(), args.len(), *span) {
                    return y;
                }
            }
            match head.as_ref() {
                // a file that is not there yields none, which os/read_file names
                // `file_not_found`; the text arm keeps its type, which the loop
                // analyses read
                Expr::Ident(n, _, _) if base(n) == "read_file" => STR | MISSING | REFUSED,
                // the same absence, and the bytes as they are
                Expr::Ident(n, _, _) if base(n) == "read_bytes" => BYTES | MISSING | REFUSED,
                // the operating system's secure bytes, which cannot be absent
                Expr::Ident(n, _, _) if base(n) == "random_bytes" => BYTES,
                Expr::Ident(n, _, _) if base(n) == "stdin" => STR,
                Expr::Ident(n, _, _) if base(n) == "read_line" => STR | DONE,
                // status, stdout, stderr — the std wrapper reads them into a record
                Expr::Ident(n, _, _) if base(n) == "run" => LIST | REFUSED,
                // the handle a later kill names, a listener's port, and the
                // socket handles the net wrappers read into their records
                Expr::Ident(n, _, _)
                    if matches!(
                        base(n),
                        "start" | "listen" | "accept" | "net_port" | "dial" | "net_secure"
                    ) =>
                {
                    INT | REFUSED
                }
                Expr::Ident(n, _, _) if base(n) == "pool_make" => INT,
                Expr::Ident(n, _, _) if base(n) == "args" => LIST,
                Expr::Ident(n, _, _) if base(n) == "random" => INT,
                // the address at the other end of a connection
                Expr::Ident(n, _, _) if base(n) == "net_peer" => STR | REFUSED,
                // the bytes a connection had waiting, as text
                Expr::Ident(n, _, _) if base(n) == "net_read" => STR | REFUSED,
                // the same read, as the bytes they are
                Expr::Ident(n, _, _) if base(n) == "net_read_bytes" => BYTES | REFUSED,
                // an unset variable yields none, which is a value the consumer
                // dispatches on
                Expr::Ident(n, _, _) if base(n) == "env" => STR | MISSING,
                Expr::Ident(n, _, _) if matches!(base(n), "exists" | "is_dir") => TRUE | FALSE,
                // milliseconds since the epoch, or none for a file that is not
                // there, which os/modified names `file_not_found`
                Expr::Ident(n, _, _) if base(n) == "modified" => INT | MISSING | REFUSED,
                Expr::Ident(n, _, _) if base(n) == "list_dir" => LIST | MISSING | REFUSED,
                Expr::Ident(n, _, _) if base(n) == "now" => INT,
                // the program ends there, so nothing is ever handed over
                Expr::Ident(n, _, _) if base(n) == "exit" => 0,
                // whatever some fiber gave the pool, which may be anything
                Expr::Ident(n, _, _) if base(n) == "pool_take" => TOP,
                // whatever the work answers, or why it could not go on
                Expr::Ident(n, _, _) if base(n) == "contain" => TOP,
                // fallback if concur is ever reached with non-standard shape
                Expr::Ident(n, _, _) if base(n) == "concur" => TOP,
                // an unset variable yields none, which is a value the consumer
                // dispatches on; an effect with nothing to answer yields `done` when it finished
                Expr::Ident(n, _, _)
                    if matches!(
                        base(n),
                        "print"
                            | "write"
                            | "write_err"
                            | "sleep"
                            | "kill"
                            | "net_close"
                            | "pool_give"
                    ) =>
                {
                    DONE
                }
                Expr::Ident(n, _, _)
                    if matches!(base(n), "write_file" | "make_dir" | "net_write") =>
                {
                    DONE | REFUSED
                }
                _ => TOP,
            }
        }
        // `a >> b` yields what its right side yields
        Expr::Seq { rhs, .. } => desc_yield_of(ctx, rhs),
        // a join yields nothing a continuation would see
        Expr::Join { rhs, .. } => match rhs.as_ref() {
            Expr::Lambda { params, body, .. } if params.is_empty() => desc_yield_of(ctx, body),
            other => desc_yield_of(ctx, other),
        },
        Expr::Guard { early, rest, .. } => {
            let rest_yield = match rest.last() {
                Some(Stmt::Expr(e)) => desc_yield_of(ctx, e),
                _ => TOP,
            };
            desc_yield_of(ctx, early) | rest_yield
        }
        // a plain value beside an effect is handed on as it is
        Expr::Str(..) => STR,
        Expr::List(..) => LIST,
        Expr::Block(stmts, _) => match stmts.last() {
            Some(Stmt::Expr(e)) => desc_yield_of(ctx, e),
            _ => TOP,
        },
        _ => TOP,
    }
}

/// The builtin an arm hands its parameters to unchanged, when the builtin's
/// answer depends on what it is handed. Such an arm answers, at each call,
/// what the builtin answers for that call's arguments, where any other arm
/// answers the union over every caller. `math/round` is the one: a float
/// may round to `none` and an int rounds to itself (ruled 2026-09-29), and
/// the union would hand one float caller's `none` to every int caller.
fn per_call_builtin(decl: &FnDecl) -> Option<&str> {
    renamed_builtin(decl).filter(|&builtin| builtin == "round")
}

/// The builtin an arm hands its parameters to unchanged, in their own order.
fn renamed_builtin(decl: &FnDecl) -> Option<&str> {
    let [Stmt::Expr(Expr::App { head, args, piped: false, .. })] = decl.body.as_slice() else {
        return None;
    };
    let Expr::Ident(name, _, _) = head.as_ref() else { return None };
    let builtin = name.strip_prefix("builtin_")?;
    if args.len() != decl.params.len() {
        return None;
    }
    let passed = args
        .iter()
        .zip(&decl.params)
        .all(|(a, p)| matches!((a, p), (Expr::Ident(n, _, _), Pattern::Var(v, _)) if n == v));
    passed.then_some(builtin)
}

/// Whether this call reaches the shipped `list/fold` with a lambda of two
/// parameters as its `f`, the one shape `eval_fold_step` walks.
fn calls_shipped_fold(ctx: &Ctx<'_>, head: &Expr, args: &[Expr], env: &Env<'_>) -> bool {
    let Expr::Ident(name, _, _) = head else { return false };
    if env.contains_key(name.as_str()) {
        return false;
    }
    if !matches!(args, [_, _, Expr::Lambda { params, .. }] if params.len() == 2) {
        return false;
    }
    let Some(&(start, end, _)) = ctx.groups.get(&(name.as_str(), 3)) else { return false };
    (start as usize..end as usize).any(|k| is_shipped_fold(&ctx.program.fns[ctx.group_members[k]]))
}

/// The lambda a call hands the shipped fold, walked with its accumulator
/// holding what the fold can hand it: the init, or an earlier answer of the
/// lambda itself, walked again until that stops growing. The Lambda arm of
/// `eval_expr` seeds every parameter as any value, which here read
/// `put acc k v` as a put into a list that can answer `none`, though the
/// accumulator was only ever the map the call started with. The element
/// stays any value. `ctx.lambda_answer` is left holding the answer, as the
/// Lambda arm leaves it.
fn eval_fold_step<'a>(ctx: &mut Ctx<'a>, f: &'a Expr, init: Set, env: &mut Env<'a>) -> Set {
    let Expr::Lambda { params, body, .. } = f else { return eval_expr(ctx, f, env) };
    let outer = std::mem::take(&mut ctx.facts);
    ctx.facts.extend(outer.iter().copied().filter(|f| outlives(f, params)));
    let mut acc = init | THUNK;
    loop {
        let mut inner = env.child(params.len());
        inner.insert(&params[0].0, acc);
        inner.insert(&params[1].0, TOP);
        let answer = eval_expr(ctx, body, &mut inner);
        ctx.lambda_answer = answer;
        let next = acc | answer;
        if next == acc {
            break;
        }
        acc = next;
    }
    ctx.facts = outer;
    FN
}

/// An arm of the shipped `list/fold`. Every one answers its `init` or an
/// answer of its `f` (lib/list/list.kso says so above them), which is what lets a call read its own answer from what it passes.
fn is_shipped_fold(decl: &FnDecl) -> bool {
    decl.params.len() == 3
        && (decl.name == "fold" || decl.name.ends_with("/fold"))
        && &*decl.file == "std/list/list.kso"
}

/// What a call to the shipped `list/fold` can answer, given the sets it
/// passes and the answer of the lambda it hands as `f`: the init or
/// the lambda's answer. The arms answer by calling `f`, a value
/// they were handed, and such a call reads as any value at all, so without
/// this every fold answered anything, and a loop that carried a fold's
/// answer kept every iteration (#2302). A `THUNK` stays, because the
/// accumulator rides into the helpers as an argument that may be deferred.
/// A callback that is not a lambda literal keeps the group's own answer.
fn folded(args: &[Expr], arg_sets: &[Set], lambda_answer: Set) -> Set {
    match args {
        [_, _, Expr::Lambda { params, .. }] if params.len() == 2 => {
            arg_sets[1] | lambda_answer | THUNK
        }
        _ => TOP,
    }
}
