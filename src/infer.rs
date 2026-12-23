use crate::ast::*;
use crate::hash::Map as HashMap;

/// Propagable type sets as tag bitsets — the single monotone inference
/// fixpoint (the story is told in about.html part 03), coarse to start:
/// one bit per runtime tag, and one for each outcome (`outcomes`).
pub type Set = u128;

/// A machine-word int, with nothing said about its size. `INT` is this with
/// every width bit, which is what an int with no bound is.
pub const WORD: Set = 1 << 0;
/// The width bits (kanso#2304). Each says that a word int in the set may lie
/// outside `[0, 2^k)`; a set without one proves every word int in it is
/// below `2^k` and not negative. The bits say what MAY be, like every other
/// bit here, so the join stays a union: an int bounded on one path and not
/// on another is not bounded. A mask makes a bound, `x & 4294967295` is
/// below 2^32, and a sum of two bounded ints is bounded by the next bucket
/// up, so it cannot overflow and never becomes a bignum.
pub const PAST32: Set = 1 << 18;
pub const PAST40: Set = 1 << 19;
pub const PAST48: Set = 1 << 20;
pub const PAST56: Set = 1 << 21;
pub const PAST62: Set = 1 << 22;
pub const WIDTHS: Set = PAST32 | PAST40 | PAST48 | PAST56 | PAST62;
pub const INT: Set = WORD | WIDTHS;
pub const FLOAT: Set = 1 << 1;
pub const TRUE: Set = 1 << 2;
pub const FALSE: Set = 1 << 3;
pub const NONE: Set = 1 << 4;
pub const ERR: Set = 1 << 5;
pub const STR: Set = 1 << 6;
pub const REC: Set = 1 << 7;
pub const DESC: Set = 1 << 8;
pub const LIST: Set = 1 << 9;
pub const MAP: Set = 1 << 10;
pub const FN: Set = 1 << 11;
pub const BYTES: Set = 1 << 12;
/// Lazy v1: the value may be an unforced thunk; force sites are emitted
/// only where this bit is present, so strict code pays nothing.
pub const THUNK: Set = 1 << 13;
/// A succeeded effect's yield: the one value that means "finished" and
/// nothing else, so an absence never stands in for a success.
pub const DONE: Set = 1 << 14;
/// An int past a machine word: a bignum, which lives in the arena. `INT` is
/// the word, so a set that is exactly `INT` still proves an inline payload,
/// and the type `int` is the two together. Ruled 2026-10-07.
pub const BIG: Set = 1 << 16;
/// Every int, of either kind: what an `int` annotation admits.
pub const ANY_INT: Set = INT | BIG;
/// An err out of its box (#2087): what a rescue or an annotate hands its
/// callback, an ordinary value that `(err r)` arms take. ERR is the box.
pub const UNBOXED: Set = 1 << 17;
/// Beside `NONE`, where the none is known to have come from somewhere: a read
/// nothing bounds, a conversion that can miss, an unset variable. `NONE`
/// alone may only mean that inference does not know, since `TOP` holds it, so
/// the checker refuses a none on this bit. It is never set without `NONE`,
/// so no test for a pure set changes, and it is taken out of everything
/// `infer` hands back.
const MISS: Set = 1 << 23;
/// A none that is known to arrive.
const MISSING: Set = NONE | MISS;
/// Beside `STR | REC`, where the value may be what a zero divisor answers.
/// It is set at a division whose divisor nothing proves to be other than
/// zero, travels as `MISS` does, and is taken out in the same places.
const ZERO: Set = 1 << 24;
/// The two bits that say an outcome is known to arrive.
const KNOWN: Set = MISS | ZERO;
/// One bit for each type some declaration answers beside another kind of
/// value (`outcomes`), carried in place of `REC` by what its constructor
/// builds. `REC` alone is a record of some other type, or of one inference
/// does not know, so an arm that names an outcome takes that outcome's bit
/// and leaves `REC`. They are folded back into `REC` in everything `infer`
/// hands back.
pub const NAMED_FROM: u32 = 25;
pub const NAMED: Set = !0 << NAMED_FROM;
/// Any record.
const RECS: Set = REC | NAMED;
pub const TOP: Set = ((1 << 15) - 1) | BIG | UNBOXED | WIDTHS;
/// What propagates on its own. A none is a value and stays where it is put;
/// only a failure, the box `err` makes (#2087), abandons the computation
/// that produced it.
pub const FAIL: Set = ERR;
pub const BOOL: Set = TRUE | FALSE;

/// A parameter's, a return's or a field's set with another arrival joined
/// in, widened in the usual sense: a bound that would climb is given up at
/// once. A word arriving with a bound above 2^32 is a sum, since a mask and a
/// literal arrive below it, and a sum reaching a parameter is a counter fed
/// by `n + 1`; before the width bits it read as an int or a bignum in its
/// first round, and it does again. A word that grows wider than what is held
/// is unbounded at once. Without the jumps a counter climbed one bucket a
/// round, and the module sample's fixpoint took ten rounds where it took
/// four. A bound survives where every arrival agrees, which is what a mask
/// gives.
pub fn joined(old: Set, new: Set) -> Set {
    let climbing = new & WORD != 0 && new & PAST32 != 0 && new & PAST62 == 0;
    let wider = old & WORD != 0 && new & WIDTHS & !old != 0;
    match (climbing, wider) {
        (true, _) => old | new | WIDTHS | BIG,
        (false, true) => old | new | WIDTHS,
        (false, false) => old | new,
    }
}

/// Whether `s` is exactly a word int, of whatever width: an inline payload
/// with nothing else beside it.
pub fn word(s: Set) -> bool {
    s & !WIDTHS == WORD
}

/// The width bits of the ints in `s`. Only a word int carries a bound: a
/// bignum has none, and neither has anything else an operator may be handed,
/// such as a subtype of int, so a set holding more than words and failures
/// is unbounded.
pub fn widths(s: Set) -> Set {
    match s & !(WORD | WIDTHS | FAIL) {
        0 => s & WIDTHS,
        _ => WIDTHS,
    }
}

/// The width bits of an int literal.
pub fn literal_widths(n: i64) -> Set {
    [(32, PAST32), (40, PAST40), (48, PAST48), (56, PAST56), (62, PAST62)]
        .iter()
        .filter(|&&(k, _)| n < 0 || n >= 1i64 << k)
        .fold(0, |out, &(_, bit)| out | bit)
}

/// What a bitwise operator answers on two operands, as width bits. An `&`
/// is no wider than its narrower side, since a non-negative operand bounds
/// it whatever the other holds; `|` and `^` are no wider than the wider.
pub fn bitwise_widths(op: &str, a: Set, b: Set) -> Set {
    match op {
        "&" => widths(a) & widths(b),
        _ => widths(a) | widths(b),
    }
}

/// The width bits of `a + b` when both are word ints below 2^62, so the sum
/// cannot leave the word. The bits are closed downward, since an int past
/// 2^48 is past 2^40 too, so a sum crosses only the tightest bound its
/// operands had: two ints below 2^32 sum to one below 2^33, which the next
/// bucket holds. A difference can be negative, which no bucket names, and a
/// word it could not leave would only delay its bignum by a round of the
/// fixpoint, so it keeps the overflow test.
pub fn sum_widths(op: &str, a: Set, b: Set) -> Option<Set> {
    let ints = |s: Set| s & WORD != 0 && s & !(WORD | WIDTHS | FAIL) == 0 && s & PAST62 == 0;
    if !(ints(a) && ints(b)) {
        return None;
    }
    let w = widths(a) | widths(b);
    match op {
        "+" => {
            [PAST32, PAST40, PAST48, PAST56, PAST62].iter().find(|&&p| w & p == 0).map(|p| w | p)
        }
        _ => None,
    }
}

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
    /// per type index, per field: joined set seen at construction sites
    pub type_fields: Vec<Vec<Set>>,
    /// ERR when some list or map literal holds a failure as an element, which
    /// every read of an item then has to admit. See `Ctx::stored_fails`.
    pub stored_fails: Set,
    /// Where a none or a zero divisor's answer is known to arrive; see
    /// `MISS` and `ZERO`.
    pub arrivals: crate::hash::Set<Arrival>,
    /// Beside each `Outcome::Named` arrival, the bits nothing there takes, and
    /// `DESC` where what arrives is an effect nobody opened. That is refused as
    /// one, and what it would hand over has not arrived.
    pub untaken: HashMap<Arrival, Set>,
    /// The type each of those bits names, by its index in the program.
    pub named: Vec<u32>,
    /// What a call written out in full answers, where that is a record, by the
    /// declaration it stands in and the place its name is written.
    pub told: HashMap<(usize, crate::diag::Span), String>,
}

/// An outcome the checker asks somebody to take.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// a none
    Missing,
    /// what `/` and `%` answer for a zero divisor
    ZeroDivisor,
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
    /// The set inferred for one parameter of one declaration.
    pub fn param(&self, decl: usize, at: usize) -> Set {
        self.params[self.param_starts[decl] as usize + at]
    }
}

struct Ctx<'a> {
    /// The string-literal constants, for the literal test a call makes on
    /// each arm of the group it reaches (`arm_can_run`).
    consts: HashMap<&'a str, &'a str>,
    /// Whether any constant in this program mentions itself. Such a mention
    /// is emitted as a thunk in a storing position, so every container read
    /// has to admit one; no other program does, and none pays for it.
    defers_into_containers: bool,
    /// ERR when some list or map literal holds a failure as an element. A
    /// literal keeps a failing item in place, where `push`, `put` and a
    /// constructor hand the failure on instead, so a literal is the one way
    /// an err gets inside a container and every element read has to admit
    /// what one holds. A program whose literals never fail keeps this empty.
    stored_fails: Set,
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
    /// For each dispatch group and each parameter position, the union of what
    /// that position's patterns CATCH -- `pattern_catches` folded over the
    /// group's arms. It depends on the declarations and on nothing the
    /// fixpoint changes, so it was the same answer every visit: `eval_call`
    /// re-folded it once per argument of every call, on every round. The
    /// third word of a `groups` value is where this group's row starts.
    caught: Vec<Set>,
    /// By position in `group_members`: whether a call never reaches that arm.
    /// Dispatch takes the first arm that matches, so once an arm whose every
    /// parameter is a binder has been passed, a later arm runs only for a
    /// failure it names. A module's own arms stand ahead of an import's of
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
    outcomes: crate::outcomes::Outcomes,
    /// What a call to the shipped library with every argument written out
    /// answers, by the declaration it stands in and the place its name is
    /// written; see `written_out`. The interpreter is made for the first one.
    settled: HashMap<(usize, crate::diag::Span), Option<Set>>,
    oracle: Option<crate::eval::Interp<'a>>,
    told: HashMap<(usize, crate::diag::Span), String>,
    /// Beside `caught`, the outcomes nothing in the group handles there.
    turned_down: Vec<Set>,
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
/// types under their short names too, so `step` is `list/step`, and a function
/// the program declares under such a name is what the name means.
fn type_names<'a>(
    program: &'a Program,
    groups: &HashMap<(&'a str, usize), (u32, u32, u32)>,
) -> HashMap<&'a str, usize> {
    let mut names: HashMap<&str, usize> =
        program.types.iter().enumerate().map(|(i, t)| (t.name.as_str(), i)).collect();
    for t in program.types.iter().filter(|t| t.synthetic && !crate::ast::has_slash(&t.name)) {
        let Some(origin) = &t.origin else { continue };
        if (0..12).any(|arity| groups.contains_key(&(t.name.as_str(), arity))) {
            names.remove(t.name.as_str());
        } else if let Some(&at) = names.get(origin.as_str()) {
            names.insert(t.name.as_str(), at);
        }
    }
    names
}

/// Notes the outcomes of the program's own in `left`, which reach something
/// that turns them down among the `whole` of a value.
fn note_named(
    ctx: &mut Ctx<'_>,
    called: &str,
    at: crate::diag::Span,
    pos: usize,
    left: Set,
    whole: Set,
) {
    let left = left & NAMED;
    if left != 0 {
        let decl = ctx.current_index as u32;
        let arrival = Arrival::new(decl, called, at, pos, Outcome::Named);
        ctx.arrivals.insert(arrival);
        *ctx.untaken.entry(arrival).or_insert(0) |= left | (whole & DESC);
    }
}

/// Notes the outcomes a line of a body answers, which nothing reads.
fn note_dropped<'a>(ctx: &mut Ctx<'a>, line: &'a Expr) {
    if !ctx.outcomes.named.is_empty() {
        let answer = desc_yield_of(ctx, line);
        note_unread(ctx, line.span(), answer);
    }
}

/// Notes the outcomes in an answer nothing reads. An answer of one type alone
/// says the same thing every time, so leaving it unread hides nothing.
fn note_unread(ctx: &mut Ctx<'_>, at: crate::diag::Span, answer: Set) {
    if (answer & !(DESC | THUNK)).count_ones() > 1 {
        note_named(ctx, DROPPED, at, 0, answer, answer);
    }
}

/// The outcomes among `named` that have no field `field`.
fn without_field(
    program: &Program,
    types: &HashMap<&str, usize>,
    named: &[u32],
    set: Set,
    field: &str,
) -> Set {
    let mut left = set & NAMED;
    for (at, &ty) in named.iter().enumerate() {
        let bit = 1 << (NAMED_FROM + at as u32);
        if left & bit == 0 {
            continue;
        }
        let mut up = Some(ty as usize);
        let mut steps = 0;
        while let Some(i) = up.filter(|_| steps < 32) {
            let t = &program.types[i];
            if t.fields.iter().any(|(name, ..)| name == field) {
                left &= !bit;
                break;
            }
            up = t.parent.as_deref().and_then(|p| types.get(p)).copied();
            steps += 1;
        }
    }
    left
}

/// Notes each value of `sets` an outcome is known to be among, for the checker.
fn note_arrivals(ctx: &mut Ctx<'_>, called: &str, at: crate::diag::Span, sets: &[Set]) {
    for (pos, set) in sets.iter().enumerate() {
        for (bit, outcome) in [(MISS, Outcome::Missing), (ZERO, Outcome::ZeroDivisor)] {
            if set & bit != 0 {
                let decl = ctx.current_index as u32;
                ctx.arrivals.insert(Arrival::new(decl, called, at, pos, outcome));
            }
        }
    }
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
    // Fold `pattern_catches` over each group's arms, once. The fixpoint reads
    // this where it used to walk the arms per argument of every call.
    let mut caught: Vec<Set> = vec![0; caught_at as usize];
    for (key, &(start, end, base)) in groups.iter() {
        for pos in 0..key.1 {
            let mut acc = 0;
            for &i in &group_members[start as usize..end as usize] {
                acc |= program.fns[i].params.get(pos).map_or(0, pattern_catches);
            }
            caught[base as usize + pos] = acc;
        }
    }
    let type_names = type_names(program, &groups);
    let type_name_slots = type_name_slots(type_names.keys().copied());
    let outcomes = crate::outcomes::Outcomes::of(program, &type_names, &groups, &group_members);
    let field_readers = field_readers(program, &type_names);
    let defers_into_containers = program.fns.iter().any(|d| {
        fn mentions(expr: &Expr, name: &str) -> bool {
            if let Expr::Ident(n, _, _) | Expr::Partial(n, _) = expr {
                if n == name {
                    return true;
                }
            }
            crate::any_child(expr, |c| mentions(c, name))
        }
        d.params.is_empty()
            && d.body.iter().any(|stmt| match stmt {
                Stmt::Bind { expr, .. } | Stmt::Expr(expr) => mentions(expr, &d.name),
            })
    });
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
        turned_down = refusals.solve();
    }
    let mut ctx = Ctx {
        consts: literal_consts(program),
        defers_into_containers,
        stored_fails: 0,
        lambda_answer: TOP,
        program,
        demand: crate::phase::watched("infer/demand", || crate::demand::analyze(program)),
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
        caught,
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
        outcomes,
        settled: HashMap::default(),
        oracle: None,
        told: HashMap::default(),
        turned_down,
    };
    // seed: entry points (main, constants, tests) run with no arguments;
    // anything used as a function value gets TOP params.
    let mut rounds = 0;
    // The program outlives the context, so an arm's name is borrowed rather
    // than cloned: this loop runs once per function per round, and a round
    // count in the twenties turns a clone here into thousands of allocations
    // that only ever serve as a lookup key.
    let fns = &program.fns;
    let mut env = Env::default();
    let mut param_sets: Vec<Set> = Vec::new();
    let cells = cell_params(program, &ctx.demand, &ctx.groups, &ctx.group_members);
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
    // its tag. A failure is left out: an interpolation hands its err on
    // rather than rendering it, so no frame of the group's joins its trace.
    // So is a lazy cell, which the interpolation site forces before the call:
    // forcing in the dispatcher instead cost every render a call.
    for (i, decl) in fns.iter().enumerate() {
        if decl.name == "render/to_string" {
            for p in 0..decl.params.len() {
                let at = ctx.param_starts[i] as usize + p;
                ctx.params[at] |= TOP & !FAIL & !THUNK & !ctx.shadow[at];
            }
        }
    }
    while ctx.changed && rounds < 200 {
        ctx.changed = false;
        rounds += 1;
        work::round();
        let mut moved = 0usize;
        ctx.dirty_next = vec![false; fns.len()];
        let mut visited = 0usize;
        let walk: Box<dyn Iterator<Item = &usize>> = match rounds % 2 == 1 {
            true => Box::new(order.iter()),
            false => Box::new(order.iter().rev()),
        };
        for &i in walk {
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
            for (at, (pattern, joined)) in decl.params.iter().zip(&param_sets).enumerate() {
                bind_pattern(pattern, *joined, &ctx.types(), &mut env, known);
                // A parameter can hold a cell nobody has forced, and the
                // guard ahead of the arm sees the cell rather than what is
                // in it, so a failure the cell holds survives the guard.
                if let Pattern::Var(name, _) = pattern {
                    if joined & FAIL != 0 && cells.contains(&(i, at)) {
                        env.insert(name, (joined & !FAIL) | ERR);
                    }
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
                note_dropped(&mut ctx, line);
            }
            ctx.facts.truncate(mark);
            let mut widened = false;
            if ret | ctx.returns[i] != ctx.returns[i] {
                ctx.returns[i] = joined(ctx.returns[i], ret);
                ctx.changed = true;
                widened = true;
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
            if ret & DESC != 0 && ctx.decl_yields[i] != (TOP & !FAIL) {
                if let Some(Stmt::Expr(tail)) = decl.body.last() {
                    let y = desc_yield_of(&mut ctx, tail) & !FAIL;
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
        ctx.dirty = std::mem::take(&mut ctx.dirty_next);
    }
    let folded = |set: &mut Set| {
        *set &= !KNOWN;
        if *set & NAMED != 0 {
            *set = (*set & !NAMED) | REC;
        }
    };
    ctx.returns.iter_mut().for_each(folded);
    if !ctx.outcomes.named.is_empty() {
        ctx.type_fields.iter_mut().flatten().for_each(|set| {
            if *set & NAMED != 0 {
                *set = (*set & !NAMED) | REC;
            }
        });
    }
    Inference {
        params: ctx.params,
        param_starts: ctx.param_starts,
        returns: ctx.returns,
        type_fields: ctx.type_fields,
        arrivals: ctx.arrivals,
        untaken: ctx.untaken,
        named: ctx.outcomes.named,
        told: ctx.told,
        stored_fails: ctx.stored_fails,
    }
}

/// What an enclosing `if` has established about the reads under one of its
/// arms (ruled 2026-09-16, the bound the checker discharges): the condition
/// holds in the first arm and fails in the second, and `and`, `or` and
/// `not` are `if`s the parser wrote, so one walk reads them all. A fact
/// names the expressions it saw, and a read matches one by shape
/// (`same_expr`), so `chars[at + 1]` under `at + 1 <= length chars` is the
/// read the fact is about and `chars[at]` is not.
#[derive(Clone, Copy)]
enum Fact<'a> {
    /// `index <= length list`
    Upper(&'a Expr, &'a str),
    /// `index >= n`
    Lower(&'a Expr, i64),
    /// `length list >= n`
    AtLeast(&'a str, i64),
    /// `name >= n` for a parameter, from `counter_floors`
    NamedLower(&'a str, i64),
    /// `index <= name`, where `name` is a bare name and not a length
    UpperName(&'a Expr, &'a str),
    /// parameter `name` is `length list` for the whole arm, from
    /// `handed_lengths`
    NamedLength(&'a str, &'a str),
    /// `x != none` or `r.f != none`, for a name and the fields read off it
    Present(&'a Expr),
    /// `e != 0`
    NonZero(&'a Expr),
    /// a name that is not zero, a parameter whose zero an arm above took or
    /// one bound to a literal
    NamedNonZero(&'a str),
    /// a name bound to a string, a number or a list written out
    NamedLiteral(&'a str, &'a Expr),
}

/// The list whose length `e` reads, when `e` is `length xs`.
fn length_of(e: &Expr) -> Option<&str> {
    let Expr::App { head, args, piped: false, .. } = e else { return None };
    let Expr::Ident(name, _, _) = head.as_ref() else { return None };
    if name != "length" || args.len() != 1 {
        return None;
    }
    match &args[0] {
        Expr::Ident(xs, _, _) => Some(xs.as_str()),
        _ => None,
    }
}

fn int_of(e: &Expr) -> Option<i64> {
    match e {
        Expr::Int(n, _) => num_traits::ToPrimitive::to_i64(n),
        _ => None,
    }
}

/// Two expressions written the same way: a name, a literal, an operator over
/// two of them, a field read, or a `length` of a name.
fn same_expr(a: &Expr, b: &Expr) -> bool {
    match (a, b) {
        (Expr::Ident(x, _, _), Expr::Ident(y, _, _)) => x == y,
        (Expr::Int(x, _), Expr::Int(y, _)) => x == y,
        (
            Expr::BinOp { op: p, lhs: l1, rhs: r1, .. },
            Expr::BinOp { op: q, lhs: l2, rhs: r2, .. },
        ) => p == q && same_expr(l1, l2) && same_expr(r1, r2),
        (Expr::Field { base: b1, name: n1, .. }, Expr::Field { base: b2, name: n2, .. }) => {
            n1 == n2 && same_expr(b1, b2)
        }
        _ => match (length_of(a), length_of(b), getter_of(a), getter_of(b)) {
            (Some(x), Some(y), _, _) => x == y,
            (_, _, Some((f, x)), Some((g, y))) => f == g && same_expr(x, y),
            _ => false,
        },
    }
}

/// The name a read starts from: `r` for `r`, `r.f` and `r.f.g`. Values never
/// change, so what a test says of one holds wherever the name does.
fn read_from(e: &Expr) -> Option<&str> {
    match e {
        Expr::Ident(name, _, _) => Some(name),
        Expr::Field { base, .. } => read_from(base),
        _ => read_from(getter_of(e)?.1),
    }
}

/// The getter a call is of and what it reads.
fn getter_of(e: &Expr) -> Option<(&str, &Expr)> {
    let Expr::App { head, args, piped: false, .. } = e else { return None };
    match (head.as_ref(), args.as_slice()) {
        (Expr::Ident(name, _, _), [base]) if crate::ast::getter_field(name).is_some() => {
            Some((name, base))
        }
        _ => None,
    }
}

/// Whether a fact still holds inside a lambda taking `params`: one about a
/// read off a name the lambda does not bind anew.
fn outlives(fact: &Fact<'_>, params: &[(String, crate::diag::Span)]) -> bool {
    let read = match fact {
        Fact::Present(read) | Fact::NonZero(read) => read_from(read),
        Fact::NamedNonZero(name) | Fact::NamedLiteral(name, _) => Some(*name),
        _ => None,
    };
    read.is_some_and(|name| !params.iter().any(|(p, _)| p == name))
}

/// `set` without the none an enclosing test ruled out of `read`.
fn unless_present(ctx: &Ctx<'_>, read: &Expr, set: Set) -> Set {
    let present = set & MISS != 0
        && ctx.facts.iter().any(|f| matches!(f, Fact::Present(p) if same_expr(p, read)));
    match present {
        true => set & !MISSING,
        false => set,
    }
}

/// The facts a condition establishes when it `holds`, or when it does not.
fn facts_when<'a>(cond: &'a Expr, holds: bool, out: &mut Vec<Fact<'a>>) {
    match cond {
        // `a and b` is `if a b false`, `a or b` is `if a true b`, `not a` is
        // `if a false true`: the parser writes all three as an `if`
        Expr::App { head, args, piped: false, .. }
            if args.len() == 3 && matches!(head.as_ref(), Expr::Ident(n, _, _) if n == "if") =>
        {
            let lit = |e: &Expr| match e {
                Expr::Ident(n, _, _) if n == "true" => Some(true),
                Expr::Ident(n, _, _) if n == "false" => Some(false),
                _ => None,
            };
            match (holds, lit(&args[1]), lit(&args[2])) {
                (true, _, Some(false)) => {
                    facts_when(&args[0], true, out);
                    facts_when(&args[1], true, out);
                }
                (true, Some(false), Some(true)) => facts_when(&args[0], false, out),
                (false, Some(true), _) => {
                    facts_when(&args[0], false, out);
                    facts_when(&args[2], false, out);
                }
                (false, Some(false), Some(true)) => facts_when(&args[0], true, out),
                _ => {}
            }
        }
        Expr::BinOp { op, lhs, rhs, .. } => {
            // read every comparison as `left OP right` with the operator
            // turned so that a failing condition is the same table entry as
            // its holding opposite
            let op = match (holds, *op) {
                (true, o) => o,
                (false, "<") => ">=",
                (false, "<=") => ">",
                (false, ">") => "<=",
                (false, ">=") => "<",
                (false, "==") => "!=",
                (false, "!=") => "==",
                _ => return,
            };
            let (l, r) = (lhs.as_ref(), rhs.as_ref());
            if op == "!=" {
                let none = |e: &Expr| matches!(e, Expr::Ident(n, _, _) if n == "none");
                for (read, other) in [(l, r), (r, l)] {
                    if none(other) && read_from(read).is_some_and(|n| n != "none") {
                        out.push(Fact::Present(read));
                    }
                }
            }
            let zero =
                |e: &Expr| int_of(e) == Some(0) || matches!(e, Expr::Float(x, _) if *x == 0.0);
            if matches!(op, "!=" | "<" | ">") {
                for (tested, other) in [(l, r), (r, l)] {
                    if zero(other) {
                        out.push(Fact::NonZero(tested));
                    }
                }
            }
            // `index <= length xs`, in its four spellings
            match (op, length_of(l), length_of(r)) {
                ("<" | "<=", None, Some(xs)) => out.push(Fact::Upper(l, xs)),
                (">" | ">=", Some(xs), None) => out.push(Fact::Upper(r, xs)),
                _ => {}
            }
            // `index <= n`, where the arm already knows `n` is a list's
            // length; most comparisons against a name are not, and a fact
            // nobody can use is one more for every read to scan
            let known =
                |n: &str| out.iter().any(|f| matches!(f, Fact::NamedLength(m, _) if *m == n));
            match (op, l, r) {
                ("<" | "<=", _, Expr::Ident(n, _, _)) if known(n) => {
                    out.push(Fact::UpperName(l, n))
                }
                (">" | ">=", Expr::Ident(n, _, _), _) if known(n) => {
                    out.push(Fact::UpperName(r, n))
                }
                _ => {}
            }
            // `length xs >= n`, in its spellings, and `length xs != 0`; the
            // length expression itself is then a lower-bounded index, which is
            // what `xs[length xs]` reads
            let known = match (op, length_of(l), int_of(r), length_of(r), int_of(l)) {
                ("==" | ">=", Some(xs), Some(n), _, _) => Some((l, xs, n)),
                (">", Some(xs), Some(n), _, _) => Some((l, xs, n + 1)),
                ("!=", Some(xs), Some(0), _, _) => Some((l, xs, 1)),
                ("==" | "<=", _, _, Some(xs), Some(n)) => Some((r, xs, n)),
                ("<", _, _, Some(xs), Some(n)) => Some((r, xs, n + 1)),
                ("!=", _, _, Some(xs), Some(0)) => Some((r, xs, 1)),
                _ => None,
            };
            if let Some((len, xs, n)) = known {
                out.push(Fact::AtLeast(xs, n));
                out.push(Fact::Lower(len, n));
            }
            // `index >= n`, in its spellings
            let lower = match (op, int_of(l), int_of(r)) {
                (">=", None, Some(k)) => Some((l, k)),
                (">", None, Some(k)) => Some((l, k + 1)),
                ("<=", Some(k), None) => Some((r, k)),
                ("<", Some(k), None) => Some((r, k + 1)),
                _ => None,
            };
            if let Some((bounded, k)) = lower {
                out.push(Fact::Lower(bounded, k));
                if k > 1 || (k == 1 && matches!(op, ">=" | "<=")) {
                    out.push(Fact::NonZero(bounded));
                }
            }
        }
        _ => {}
    }
}

/// An expression as a base and a literal offset: `n + k` and `n - k` are
/// `(n, k)` and `(n, -k)`, a literal alone is `(None, k)`, and anything else
/// is itself at zero. A fact about `at - 16` then speaks for a read at
/// `at - 15`, which is where sha256's schedule reads.
fn offset_of(e: &Expr) -> (Option<&Expr>, i64) {
    if let Some(k) = int_of(e) {
        return (None, k);
    }
    if let Expr::BinOp { op, lhs, rhs, .. } = e {
        match (*op, int_of(lhs), int_of(rhs)) {
            ("+", None, Some(k)) => return (Some(lhs), k),
            ("+", Some(k), None) => return (Some(rhs), k),
            ("-", None, Some(k)) => return (Some(lhs), -k),
            _ => {}
        }
    }
    (Some(e), 0)
}

/// Whether `body` binds `name` again anywhere, a guard's rest and a branch's
/// block included. A parameter rebound is a new value, and a floor proved of
/// the one the arm was handed says nothing about it.
fn rebinds(body: &[Stmt], name: &str) -> bool {
    fn in_expr(e: &Expr, name: &str) -> bool {
        match e {
            Expr::Guard { rest, .. } if rebinds(rest, name) => return true,
            Expr::Block(stmts, _) => return rebinds(stmts, name),
            _ => {}
        }
        let mut found = false;
        crate::for_each_child(e, |c| found = found || in_expr(c, name));
        found
    }
    body.iter().any(|stmt| match stmt {
        Stmt::Bind { pattern: Pattern::Var(n, _), .. } if n == name => true,
        Stmt::Bind { expr, .. } | Stmt::Expr(expr) => in_expr(expr, name),
    })
}

/// Whether `name` is one of a handful of names: a length test first, which
/// turns most names away before a byte is compared.
fn is_one_of(few: &[&str], name: &str) -> bool {
    few.iter().any(|c| c.len() == name.len() && *c == name)
}

/// Which parameter of a loop holds another parameter's length, where the
/// program shows every value it is handed: per arm, `(n, list)` pairs. A loop
/// that walks a list by index is written `walk xs 1 (length xs) acc` with
/// `walk xs (at + 1) n ...` inside it, and its guard `at > n` then bounds
/// `xs[at]` the way `at > length xs` would, without reading the length on
/// every step.
///
/// The conditions are `counter_floors`': the group is not pub and never
/// travels as a value; every call from outside it passes `length X` at the
/// bound's position and the same name `X` at the list's; every call from
/// inside it passes both of its own parameters on unchanged; and no arm
/// rebinds either. Anything else leaves the pair unproven.
fn handed_lengths<'p>(
    program: &'p Program,
    mentions: &[usize],
    starts: &[u32],
) -> Vec<Vec<(&'p str, &'p str)>> {
    type Pairs = Vec<(usize, usize)>;
    // A group that hands two of its own parameters to itself unchanged;
    // nothing else can carry a length down a loop.
    fn passes_own(e: &Expr, d: &crate::ast::FnDecl) -> bool {
        if let Expr::App { head, args, piped: false, .. } = e {
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if *n == d.name)
                && args.len() == d.params.len()
                && args
                    .iter()
                    .zip(&d.params)
                    .filter(|(a, p)| {
                        matches!((a, p), (Expr::Ident(x, _, _), Pattern::Var(own, _)) if x == own)
                    })
                    .count()
                    >= 2
            {
                return true;
            }
        }
        let mut found = false;
        crate::for_each_child(e, |c| found = found || passes_own(c, d));
        found
    }
    // ... and reads one of them by index, which is the only read the fact
    // can bound. Most loops pass two parameters on unchanged; few of them
    // index one, and only those are worth a walk of their callers.
    fn indexes_own(e: &Expr, d: &crate::ast::FnDecl) -> bool {
        if let Expr::Index { base, .. } = e {
            if let Expr::Ident(n, _, _) = base.as_ref() {
                if d.params.iter().any(|p| matches!(p, Pattern::Var(own, _) if own == n)) {
                    return true;
                }
            }
        }
        let mut found = false;
        crate::for_each_child(e, |c| found = found || indexes_own(c, d));
        found
    }
    let mentioned = |i: usize| &mentions[starts[i] as usize..starts[i + 1] as usize];
    let in_body = |d: &crate::ast::FnDecl, test: fn(&Expr, &crate::ast::FnDecl) -> bool| {
        d.body.iter().any(|stmt| {
            let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = stmt;
            test(expr, d)
        })
    };
    let candidates: crate::hash::Set<&str> = program
        .fns
        .iter()
        .enumerate()
        .filter(|(_, d)| !(d.is_pub || d.written_pub) && d.params.len() >= 3)
        .filter(|&(i, d)| {
            mentioned(i).contains(&i) && in_body(d, indexes_own) && in_body(d, passes_own)
        })
        .map(|(_, d)| d.name.as_str())
        .collect();
    if candidates.is_empty() {
        return vec![Vec::new(); program.fns.len()];
    }
    let few: Vec<&str> = candidates.iter().copied().collect();
    let candidate_arms: Vec<bool> = program.fns.iter().map(|d| is_one_of(&few, &d.name)).collect();
    let readers: Vec<usize> = (0..program.fns.len())
        .filter(|&i| mentioned(i).iter().any(|&j| candidate_arms[j]))
        .collect();
    let mut escapes: crate::hash::Set<&str> = Default::default();
    let mut arities: crate::hash::Set<(&str, usize)> = Default::default();
    for (d, _) in program.fns.iter().zip(&candidate_arms).filter(|(_, &c)| c) {
        arities.insert((d.name.as_str(), d.params.len()));
        if d.is_pub || d.written_pub {
            escapes.insert(d.name.as_str());
        }
    }
    // (group, arity) -> the pairs every call so far allows; absent until the
    // first call is seen
    let mut allowed: HashMap<(&str, usize), Pairs> = HashMap::default();
    struct Walk<'a, 'p> {
        allowed: &'p mut HashMap<(&'a str, usize), Pairs>,
        escapes: &'p mut crate::hash::Set<&'a str>,
        arities: &'p crate::hash::Set<(&'a str, usize)>,
        candidates: &'p [&'a str],
    }
    // The pairs one call passes: a bound position holding `length X` and a
    // list position holding `X`, or, on a self-call, both positions holding
    // the caller's own parameters unchanged.
    fn pairs_of(args: &[Expr], caller: &crate::ast::FnDecl, recursive: bool) -> Pairs {
        let mut out = Vec::new();
        for (pn, an) in args.iter().enumerate() {
            for (ps, as_) in args.iter().enumerate() {
                if pn == ps {
                    continue;
                }
                let ok = match recursive {
                    false => match (length_of(an), as_) {
                        (Some(x), Expr::Ident(y, _, _)) => x == y,
                        _ => false,
                    },
                    true => {
                        let own = |a: &Expr, at: usize| matches!((a, &caller.params[at]), (Expr::Ident(x, _, _), Pattern::Var(p, _)) if x == p);
                        own(an, pn) && own(as_, ps)
                    }
                };
                if ok {
                    out.push((pn, ps));
                }
            }
        }
        out
    }
    fn visit<'a>(e: &'a Expr, caller: &'a crate::ast::FnDecl, w: &mut Walk<'a, '_>) {
        match e {
            Expr::App { head, args, piped, .. } => {
                if let Expr::Ident(name, _, _) = head.as_ref() {
                    if is_one_of(w.candidates, name) {
                        if *piped || !w.arities.contains(&(name.as_str(), args.len())) {
                            w.escapes.insert(name.as_str());
                        }
                        let recursive = caller.name == *name && caller.params.len() == args.len();
                        let here = pairs_of(args, caller, recursive);
                        let slot =
                            w.allowed.entry((name.as_str(), args.len())).or_insert(here.clone());
                        slot.retain(|p| here.contains(p));
                    }
                    for arg in args {
                        visit(arg, caller, w);
                    }
                    return;
                }
            }
            Expr::Ident(name, _, _) | Expr::Partial(name, _) if is_one_of(w.candidates, name) => {
                w.escapes.insert(name.as_str());
            }
            _ => {}
        }
        crate::for_each_child(e, |c| visit(c, caller, w));
    }
    let mut w =
        Walk { allowed: &mut allowed, escapes: &mut escapes, arities: &arities, candidates: &few };
    for &i in &readers {
        let d = &program.fns[i];
        for stmt in &d.body {
            let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = stmt;
            visit(expr, d, &mut w);
        }
    }
    program
        .fns
        .iter()
        .enumerate()
        .map(|(i, d)| {
            if !candidate_arms[i] || escapes.contains(d.name.as_str()) {
                return Vec::new();
            }
            let Some(pairs) = allowed.get(&(d.name.as_str(), d.params.len())) else {
                return Vec::new();
            };
            pairs
                .iter()
                .filter_map(|&(pn, ps)| match (&d.params[pn], &d.params[ps]) {
                    (Pattern::Var(n, _), Pattern::Var(xs, _))
                        if !rebinds(&d.body, n) && !rebinds(&d.body, xs) =>
                    {
                        Some((n.as_str(), xs.as_str()))
                    }
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// The least value each parameter of a loop can hold, where the program shows
/// every value it is handed: `(group, arity, position) -> floor`. A loop that
/// walks a list from its first element is written `go xs 1 acc` with
/// `go xs (at + 1) ...` inside it, and its reads `xs[at]` need `at >= 1`,
/// which no guard says because the author knows where the loop starts. A
/// guard on the upper end alone then proves the read.
///
/// A floor is only kept where every value is in sight: the group is not pub,
/// so nothing outside the program calls it; it is never named except as the
/// head of a call, so it never travels as a value; every call from outside
/// the group passes an integer literal there; and every call from inside it
/// passes its own parameter at that position, plus a literal that is not
/// negative. Anything else leaves the position without a floor.
fn counter_floors<'p>(
    program: &'p Program,
    mentions: &[usize],
    starts: &[u32],
) -> Vec<Vec<(&'p str, i64)>> {
    #[derive(Clone, Copy)]
    enum Seen {
        Floor(i64),
        Unknown,
    }
    // A floor needs a group that calls itself with a parameter passed on
    // raised, and most programs have none outside std's pub loops. Finding
    // the candidates compares names and builds nothing; the walk below then
    // hashes only what a candidate's floor depends on.
    fn raises_own(e: &Expr, d: &crate::ast::FnDecl) -> bool {
        if let Expr::App { head, args, piped: false, .. } = e {
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if *n == d.name)
                && args.len() == d.params.len()
                && args.iter().zip(&d.params).any(|(a, p)| match (p, offset_of(a)) {
                    (Pattern::Var(own, _), (Some(Expr::Ident(n, _, _)), k)) => n == own && k >= 0,
                    _ => false,
                })
            {
                return true;
            }
        }
        let mut found = false;
        crate::for_each_child(e, |c| found = found || raises_own(c, d));
        found
    }
    // `callee_first` has already listed what each declaration mentions, so
    // an arm that never mentions itself is passed over without a walk.
    let mentioned = |i: usize| &mentions[starts[i] as usize..starts[i + 1] as usize];
    let candidates: crate::hash::Set<&str> = program
        .fns
        .iter()
        .enumerate()
        .filter(|(_, d)| !(d.is_pub || d.written_pub) && !d.params.is_empty())
        .filter(|&(i, d)| {
            mentioned(i).contains(&i)
                && d.body.iter().any(|stmt| {
                    let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = stmt;
                    raises_own(expr, d)
                })
        })
        .map(|(_, d)| d.name.as_str())
        .collect();
    if candidates.is_empty() {
        return vec![Vec::new(); program.fns.len()];
    }
    // Only a declaration that mentions a candidate can hand it a value or
    // hand it on, so only those are walked.
    // A handful of names, so a length test against each turns most
    // declarations away before a byte is compared, where hashing every
    // declaration's name cost more than the rest of this function.
    let few: Vec<&str> = candidates.iter().copied().collect();
    let candidate_arms: Vec<bool> = program.fns.iter().map(|d| is_one_of(&few, &d.name)).collect();
    let readers: Vec<usize> = (0..program.fns.len())
        .filter(|&i| mentioned(i).iter().any(|&j| candidate_arms[j]))
        .collect();
    let mut floors: HashMap<(&str, usize, usize), Seen> = HashMap::default();
    let mut escapes: crate::hash::Set<&str> = Default::default();
    let mut arities: crate::hash::Set<(&str, usize)> = Default::default();
    for (d, _) in program.fns.iter().zip(&candidate_arms).filter(|(_, &c)| c) {
        arities.insert((d.name.as_str(), d.params.len()));
        if d.is_pub || d.written_pub {
            escapes.insert(d.name.as_str());
        }
    }
    struct Walk<'a, 'p> {
        floors: &'p mut HashMap<(&'a str, usize, usize), Seen>,
        escapes: &'p mut crate::hash::Set<&'a str>,
        arities: &'p crate::hash::Set<(&'a str, usize)>,
        // (arm, position) of every self-call that passes the parameter on
        // raised; the arm must not rebind it, asked once per pair below
        raised: &'p mut crate::hash::Set<(usize, usize)>,
        at: usize,
        candidates: &'p [&'a str],
    }
    fn visit<'a>(e: &'a Expr, caller: &'a crate::ast::FnDecl, w: &mut Walk<'a, '_>) {
        match e {
            Expr::App { head, args, piped, .. } => {
                if let Expr::Ident(name, _, _) = head.as_ref() {
                    if !is_one_of(w.candidates, name) {
                        for arg in args {
                            visit(arg, caller, w);
                        }
                        return;
                    }
                    // a piped call or one short of every arm hands the group
                    // on, and its later arguments come from out of sight
                    if *piped || !w.arities.contains(&(name.as_str(), args.len())) {
                        w.escapes.insert(name.as_str());
                    }
                    let recursive = caller.name == *name && caller.params.len() == args.len();
                    for (pos, arg) in args.iter().enumerate() {
                        let seen = match (recursive, int_of(arg)) {
                            (false, Some(k)) => Seen::Floor(k),
                            (false, None) => Seen::Unknown,
                            (true, _) => match (&caller.params[pos], offset_of(arg)) {
                                (Pattern::Var(own, _), (Some(Expr::Ident(n, _, _)), k))
                                    if n == own && k >= 0 =>
                                {
                                    w.raised.insert((w.at, pos));
                                    continue;
                                }
                                _ => Seen::Unknown,
                            },
                        };
                        let slot = w.floors.entry((name.as_str(), args.len(), pos)).or_insert(seen);
                        *slot = match (*slot, seen) {
                            (Seen::Floor(a), Seen::Floor(b)) => Seen::Floor(a.min(b)),
                            _ => Seen::Unknown,
                        };
                    }
                    for arg in args {
                        visit(arg, caller, w);
                    }
                    return;
                }
            }
            Expr::Ident(name, _, _) | Expr::Partial(name, _) if is_one_of(w.candidates, name) => {
                w.escapes.insert(name.as_str());
            }
            _ => {}
        }
        crate::for_each_child(e, |c| visit(c, caller, w));
    }
    let mut raised: crate::hash::Set<(usize, usize)> = Default::default();
    let mut w = Walk {
        floors: &mut floors,
        escapes: &mut escapes,
        arities: &arities,
        raised: &mut raised,
        at: 0,
        candidates: &few,
    };
    for &i in &readers {
        let d = &program.fns[i];
        w.at = i;
        for stmt in &d.body {
            let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = stmt;
            visit(expr, d, &mut w);
        }
    }
    // An arm that passes its parameter on raised but also rebinds it passes
    // on a value nobody bounded.
    for &(i, pos) in &raised {
        let d = &program.fns[i];
        if let Pattern::Var(own, _) = &d.params[pos] {
            if rebinds(&d.body, own) {
                floors.insert((d.name.as_str(), d.params.len(), pos), Seen::Unknown);
            }
        }
    }
    // What each arm is handed, as the facts its body starts with: a floor
    // for each parameter it names and never rebinds.
    program
        .fns
        .iter()
        .enumerate()
        .map(|(i, d)| {
            if !candidate_arms[i] || escapes.contains(d.name.as_str()) {
                return Vec::new();
            }
            d.params
                .iter()
                .enumerate()
                .filter_map(|(pos, p)| {
                    let Pattern::Var(name, _) = p else { return None };
                    match floors.get(&(d.name.as_str(), d.params.len(), pos)) {
                        Some(Seen::Floor(k)) if !rebinds(&d.body, name) => {
                            Some((name.as_str(), *k))
                        }
                        _ => None,
                    }
                })
                .collect()
        })
        .collect()
}

/// Whether the facts in force put `list[index]` inside the list: the index
/// is at least one, and at most the length. A literal carries its own lower
/// bound and needs the list's length known to be at least it; anything else
/// needs a fact about the same base, at an offset the arithmetic covers.
fn in_range(facts: &[Fact<'_>], index: &Expr, list: &str) -> bool {
    let (base, off) = offset_of(index);
    let same_base = |e: &Expr| -> Option<i64> {
        let (eb, eo) = offset_of(e);
        match (eb, base) {
            (Some(eb), Some(b)) if same_expr(eb, b) => Some(eo),
            _ => None,
        }
    };
    let lower = match base {
        None => off >= 1,
        // the fact says base + eo >= k, so base + off >= k - eo + off
        Some(b) => facts.iter().any(|f| match f {
            Fact::Lower(e, k) => same_base(e).is_some_and(|eo| k - eo + off >= 1),
            Fact::NamedLower(n, k) => {
                matches!(b, Expr::Ident(name, _, _) if name == n) && k + off >= 1
            }
            _ => false,
        }),
    };
    if !lower {
        return false;
    }
    // `xs[length xs]` is the last element and never past it
    if length_of(index) == Some(list) {
        return true;
    }
    match base {
        None => facts.iter().any(|f| matches!(f, Fact::AtLeast(xs, n) if *xs == list && *n >= off)),
        // the fact says base + eo <= length, so base + off is too when off <= eo
        Some(_) => facts.iter().any(|f| match f {
            Fact::Upper(e, xs) if *xs == list => same_base(e).is_some_and(|eo| eo >= off),
            Fact::UpperName(e, n) => {
                facts.iter().any(|g| matches!(g, Fact::NamedLength(m, xs) if m == n && *xs == list))
                    && same_base(e).is_some_and(|eo| eo >= off)
            }
            _ => false,
        }),
    }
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
            match stmt {
                Stmt::Bind { expr, .. } | Stmt::Expr(expr) => gather(expr, &mut names),
            }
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
        // generics never bind failures
        Pattern::Var(name, _) => {
            env.insert(name, joined & !FAIL & known);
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
            // the as-pattern's name is the value that matched, so it carries
            // the set the pattern caught: `e@(err _)` binds an err out of
            // its box, the only kind an arm sees (#2087)
            if let Some(whole) = whole {
                let matched = if ty == "err" { UNBOXED } else { types.matched(ty) };
                env.insert(&whole.0, matched);
            }
            let field_sets = types.names.get(ty.as_str()).map(|i| &types.fields[*i]);
            for (fi, field) in fields.iter().enumerate() {
                let s = field_sets.and_then(|fs| fs.get(fi)).copied().unwrap_or(TOP & !FAIL);
                bind_pattern(field, s, types, env, known);
            }
        }
        Pattern::Keyed { entries, .. } => {
            for entry in entries {
                env.insert(&entry.bind_name, TOP & !FAIL);
            }
        }
    }
}

fn pattern_catches(pat: &Pattern) -> Set {
    match pat {
        Pattern::Nullary(name, _) if name == "none" => MISSING,
        Pattern::Nullary(name, _) if name == "done" => DONE,
        Pattern::Ctor { ty, .. } if ty == "err" => UNBOXED,
        // a box is what the annotation takes, and `err` makes one (#2087)
        Pattern::Annotated { ty, .. } if is_effect_type(ty) => ERR,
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
                        env.insert(name, value);
                    }
                    _ => bind_pattern(pattern, value, &ctx.types(), env, !0),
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
            if env.get(name).is_none() {
                for (i, decl) in ctx.program.fns.iter().enumerate() {
                    if decl.name == *name {
                        for p in 0..decl.params.len() {
                            widen_param(ctx, i, p, TOP);
                        }
                    }
                }
            }
            TOP
        }
        Expr::Upcast { expr: inner, .. } => eval_expr(ctx, inner, env),
        Expr::Block(stmts, _) => {
            // a child scope: block binds stay local to the branch
            let mut env = env.child(stmts.len());
            let mut result = NONE;
            for stmt in stmts {
                match stmt {
                    Stmt::Bind { pattern, expr } => {
                        let value = eval_expr(ctx, expr, &mut env);
                        match pattern {
                            Pattern::Var(name, _) => {
                                env.insert(name, value);
                            }
                            _ => bind_pattern(pattern, value, &ctx.types(), &mut env, !0),
                        }
                    }
                    Stmt::Expr(expr) => result = eval_expr(ctx, expr, &mut env),
                }
            }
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
        Expr::Str(parts, _) => {
            let mut fails: Set = 0;
            for part in parts {
                if let TemplatePart::Interp(inner) = part {
                    fails |= eval_expr(ctx, inner, env) & FAIL;
                }
            }
            STR | fails
        }
        Expr::Ident(name, _, _) => {
            let set = ident_set(ctx, name, env);
            unless_present(ctx, expr, set)
        }
        Expr::List(items, _) => {
            for item in items {
                let s = eval_expr(ctx, item, env);
                store_fails(ctx, s);
            }
            LIST
        }
        Expr::MapLit(pairs, _) => {
            for (k, v) in pairs {
                let _ = eval_expr(ctx, k, env);
                let s = eval_expr(ctx, v, env);
                store_fails(ctx, s);
            }
            MAP
        }
        Expr::Index { base, index, span } => {
            let b = eval_expr(ctx, base, env);
            let k = eval_expr(ctx, index, env);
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
            let mut out = (b & FAIL) | (k & FAIL);
            if !proven {
                out |= MISSING;
            }
            if b & BYTES != 0 {
                out |= INT;
            }
            if b & (LIST | MAP | STR) != 0 {
                // A container holds a thunk only where a constant defers a
                // mention of itself into one, so a program with no such
                // constant keeps the mask and pays no force at any read.
                let deferred = match ctx.defers_into_containers {
                    true => THUNK,
                    false => 0,
                };
                out |= (TOP & !FAIL & !THUNK) | deferred | ctx.stored_fails;
            }
            out
        }
        Expr::Lambda { body, params, .. } => {
            let mut inner = env.child(params.len());
            for (p, _) in params {
                inner.insert(p, TOP & !FAIL);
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
            if (a | b) & NAMED != 0 && !matches!(*op, "==" | "!=") {
                let row = ctx.groups.get(&(*op, 2)).map(|&(.., row)| row as usize);
                for (pos, set) in [a, b].into_iter().enumerate() {
                    let down = row.map_or(NAMED, |row| ctx.turned_down[row + pos]);
                    note_named(ctx, op, *span, pos, set & down, set);
                }
            }
            let fails = (a & FAIL) | (b & FAIL);
            // A record on either side goes to the operator's own arms, as
            // native's `emit_binop` and the interpreter both send it, so the
            // arms see these operands and their answers are this one's too.
            // Without it, `a + b` over a float or a record read as a float
            // alone, and release assumed the tag of a record that came back.
            let armed = match ctx.groups.get(&(*op, 2)) {
                Some(&(start, end, _)) if (a | b) & RECS != 0 => {
                    let mut out = 0;
                    for k in start as usize..end as usize {
                        let i = ctx.group_members[k];
                        widen_param(ctx, i, 0, a);
                        widen_param(ctx, i, 1, b);
                        mark_reader(ctx, i);
                        out |= ctx.returns[i];
                    }
                    out
                }
                _ => 0,
            };
            let builtin = match *op {
                // int op int stays int; any float operand widens the other,
                // so the result is float
                "+" | "-" => match sum_widths(op, a, b) {
                    Some(w) => fails | WORD | w,
                    None => fails | numeric_result(op, a, b),
                },
                "*" => fails | numeric_result(op, a, b),
                // A zero divisor answers a value, not a failure (ruled
                // 2026-08-10): `divide_by_zero` over a string where some arm
                // names the math failure types, the bare string where none
                // does. One written as a nonzero literal cannot be zero.
                "/" | "%" if nonzero_literal(rhs) => fails | numeric_result(op, a, b),
                "/" | "%" => {
                    let numbers = |s: Set| s & (ANY_INT | FLOAT) != 0;
                    let zero = numbers(a) && numbers(b) && !never_zero(ctx, rhs, env);
                    let known = if zero { ZERO } else { 0 };
                    fails | STR | REC | known | numeric_result(op, a, b)
                }
                // the bitwise three answer a whole number; every remaining
                // operator compares, and a comparison answers true or false
                "&" | "|" | "^" => fails | WORD | bitwise_widths(op, a, b),
                _ => BOOL | fails,
            };
            builtin | armed
        }
        Expr::Guard { cond, early, rest, .. } => {
            let c = eval_expr(ctx, cond, env);
            let mut benv = env.child(rest.len());
            let mark = ctx.facts.len();
            facts_when(cond, true, &mut ctx.facts);
            let taken = eval_expr(ctx, early, env);
            ctx.facts.truncate(mark);
            facts_when(cond, false, &mut ctx.facts);
            let not_taken = eval_body(ctx, rest, &mut benv);
            ctx.facts.truncate(mark);
            (c & FAIL) | taken | not_taken
        }
        // the join yields a description, a lone propagated failure, or an
        // accumulated err merged from both sides
        Expr::Join { lhs, rhs, .. } => {
            let a = eval_expr(ctx, lhs, env);
            let b = eval_expr(ctx, rhs, env);
            for side in [lhs, rhs] {
                note_dropped(ctx, side);
            }
            DESC | ((a | b) & FAIL) | ERR
        }
        // an `if` is walked here rather than as a call so its condition's
        // facts can hold in the arm they hold in (see `Fact`); the answer is
        // what `eval_call` gave it
        Expr::App { head, args, piped: false, .. }
            if args.len() == 3 && matches!(head.as_ref(), Expr::Ident(n, _, _) if n == "if") =>
        {
            let c = eval_expr(ctx, &args[0], env);
            let mark = ctx.facts.len();
            facts_when(&args[0], true, &mut ctx.facts);
            let taken = eval_expr(ctx, &args[1], env);
            ctx.facts.truncate(mark);
            facts_when(&args[0], false, &mut ctx.facts);
            let other = eval_expr(ctx, &args[2], env);
            ctx.facts.truncate(mark);
            taken | other | (c & FAIL)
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
        return set;
    }
    match name.strip_prefix("builtin_").unwrap_or(name) {
        "true" => TRUE,
        "false" => FALSE,
        "none" => MISSING,
        "done" => DONE,
        "args" | "stdin" | "read_line" | "now" => DESC,
        _ => {
            // a zero-field type's bare mention is its marker value
            if let Some(i) =
                may_be_type(&ctx.type_name_slots, name).then(|| ctx.type_names.get(name)).flatten()
            {
                if ctx.program.types[*i].fields.is_empty() {
                    return ctx.outcomes.built(*i);
                }
            }
            // constant mention evaluates; fn mention is a value (params go TOP)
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
            for (i, decl) in ctx.program.fns.iter().enumerate() {
                if decl.name == name {
                    for p in 0..decl.params.len() {
                        widen_param(ctx, i, p, TOP);
                    }
                }
            }
            FN
        }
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

/// A literal item that can fail widens what every element read answers. Which
/// declarations read an element is not tracked, so the widening wakes them
/// all; it can happen at most twice in a program, once per failure bit.
fn store_fails(ctx: &mut Ctx<'_>, item: Set) {
    // Read back out, the item is the failure the literal kept.
    let fails = match item & FAIL {
        0 => 0,
        _ => ERR,
    };
    if ctx.stored_fails | fails != ctx.stored_fails {
        ctx.stored_fails |= fails;
        ctx.changed = true;
        ctx.dirty.fill(true);
        ctx.dirty_next.fill(true);
    }
}

/// The (declaration, position) pairs a cell nobody has forced can arrive at.
/// A lazy binding handed to a call by name puts its cell at that position of
/// every arm of the callee, and a parameter holding a cell hands it on the
/// same way, so the set is closed over calls that pass a name through. The
/// set bit alone cannot say this: every parameter widened to any value
/// carries it, and keeping an err on all of those cost runbench 10,912 bytes
/// of code for cells it never holds. Only the declarations that hold a cell
/// are walked, and nothing is allocated for the rest.
fn cell_params(
    program: &Program,
    demand: &crate::demand::DemandInfo<'_>,
    groups: &HashMap<(&str, usize), (u32, u32, u32)>,
    members: &[usize],
) -> crate::hash::Set<(usize, usize)> {
    let mut marked: crate::hash::Set<(usize, usize)> = crate::hash::Set::default();
    if demand.lazy_bind_count() == 0 {
        return marked;
    }
    struct Walk<'g, 'a> {
        groups: &'g HashMap<(&'a str, usize), (u32, u32, u32)>,
        members: &'g [usize],
        marked: &'g mut crate::hash::Set<(usize, usize)>,
        changed: bool,
    }
    fn walk(e: &Expr, holders: &[&str], w: &mut Walk<'_, '_>) {
        if let Expr::App { head, args, .. } = e {
            if let Expr::Ident(callee, _, _) = head.as_ref() {
                for (pos, arg) in args.iter().enumerate() {
                    let Expr::Ident(name, _, _) = arg else { continue };
                    if !holders.contains(&name.as_str()) {
                        continue;
                    }
                    let Some(&(start, end, _)) = w.groups.get(&(callee.as_str(), args.len()))
                    else {
                        continue;
                    };
                    for &j in &w.members[start as usize..end as usize] {
                        w.changed |= w.marked.insert((j, pos));
                    }
                }
            }
        }
        crate::any_child(e, |c| {
            walk(c, holders, w);
            false
        });
    }
    let mut w = Walk { groups, members, marked: &mut marked, changed: true };
    let mut holders: Vec<&str> = Vec::new();
    while w.changed {
        w.changed = false;
        for (i, d) in program.fns.iter().enumerate() {
            let arity = d.params.len();
            holders.clear();
            for (k, stmt) in d.body.iter().enumerate() {
                if let Stmt::Bind { pattern: Pattern::Var(name, _), .. } = stmt {
                    if demand.is_lazy_bind(&d.name, arity, k) {
                        holders.push(name);
                    }
                }
            }
            for (p, pat) in d.params.iter().enumerate() {
                if let Pattern::Var(name, _) = pat {
                    if w.marked.contains(&(i, p)) {
                        holders.push(name);
                    }
                }
            }
            if holders.is_empty() {
                continue;
            }
            for stmt in &d.body {
                match stmt {
                    Stmt::Bind { expr, .. } | Stmt::Expr(expr) => walk(expr, &holders, &mut w),
                }
            }
        }
    }
    marked
}

fn widen_param(ctx: &mut Ctx<'_>, decl: usize, param: usize, set: Set) {
    let at = ctx.param_starts[decl] as usize + param;
    // The call is asked where it is written, so a parameter carries neither
    // `MISS` nor `ZERO`: the arm it reaches is not where either came from.
    let mut set = set & !ctx.shadow[at] & !KNOWN;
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

/// A chain word's callback, walked with its parameter holding the failure
/// the word hands it. The Lambda arm of `eval_expr` seeds every parameter
/// as never failing, because an ordinary call refuses to hand a closure a
/// failure; `rescue` and `annotate` are the two callers that hand it the
/// failure on purpose, out of its box (#2087), so their callback's parameter
/// can be anything, an unboxed err included.
/// A callback that is not a lambda literal is a value, walked as one.
fn eval_callback<'a>(ctx: &mut Ctx<'a>, callee: &'a Expr, env: &mut Env<'a>) -> Set {
    let Expr::Lambda { body, params, .. } = callee else {
        return eval_expr(ctx, callee, env);
    };
    let mut inner = env.child(params.len());
    for (p, _) in params {
        inner.insert(p, TOP);
    }
    let _ = eval_expr(ctx, body, &mut inner);
    FN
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
    let mut inline = [0 as Set; 8];
    let mut spill: Vec<Set> = Vec::new();
    // `rescue` and `annotate` are the two callers that hand a closure the
    // failure itself, so a lambda written as their callback is entered with
    // an err in its parameter where every other lambda never is. The Lambda
    // arm of `eval_expr` seeds a parameter as never failing, which is right
    // for every other call and wrong here: native trusted that seed, left
    // the entry guard out of a group the callback handed the err on to, and
    // let the err into its body while the interpreter refused it.
    let hands_err = matches!(head, Expr::Ident(n, _, _)
        if (n == "rescue" || n == "annotate") && !env.contains_key(n.as_str()));
    let folds = calls_shipped_fold(ctx, head, args, env);
    let arg_sets: &mut [Set] = match args.len() <= inline.len() {
        true => {
            for (i, a) in args.iter().enumerate() {
                inline[i] = match (hands_err && i == 1, folds && i == 2) {
                    (true, _) => eval_callback(ctx, a, env),
                    (_, true) => eval_fold_step(ctx, a, inline[1], env),
                    _ => eval_expr(ctx, a, env),
                };
            }
            &mut inline[..args.len()]
        }
        false => {
            spill.extend(args.iter().map(|a| eval_expr(ctx, a, env)));
            &mut spill
        }
    };
    let mut piped_bits: Set = 0;
    if piped && !arg_sets.is_empty() && arg_sets[0] & DESC != 0 {
        // a description piped into a continuation: the executor runs it and
        // hands the continuation its YIELD, never the description itself —
        // and never a failure, which the bind skips before the call. the
        // piped value's own failure bits short-circuit at the call site, so
        // they reach the result directly. and the pipe expression's own value
        // is then a description (the bind chain the executor later runs), so
        // DESC rides along too — dropping it once let a downstream pipe
        // direct-apply a real description as if it were the yield.
        piped_bits = (arg_sets[0] & FAIL) | DESC;
        arg_sets[0] = (arg_sets[0] & !DESC & !FAIL) | desc_yield_of(ctx, &args[0]);
    }
    let piped_bits = piped_bits;
    // an applied lambda is a binding in disguise — the fusion pass emits
    // these — and skipping its body hid every call inside it from the param
    // fixpoint, which is how a list-taking callee once "proved" int-only and
    // crossed the ABI as a smuggled pointer. Step the beta: bind the
    // argument sets and walk the body.
    if let Expr::Lambda { params, body, span } = head {
        let mut inner = env.child(params.len());
        if let ([(only, at)], [set, ..]) = (params.as_slice(), &arg_sets[..]) {
            if only.as_str() == "_" && piped_bits & DESC != 0 {
                note_unread(ctx, *at, *set);
            }
        }
        for ((p, _), set) in params.iter().zip(arg_sets.iter()) {
            inner.insert(p, *set & !FAIL);
        }
        let fails: Set = arg_sets.iter().fold(0, |acc, s| acc | (s & FAIL));
        let answer = eval_expr(ctx, body, &mut inner);
        if piped_bits & DESC != 0 {
            *ctx.boxed.entry((ctx.current_index, *span)).or_insert(0) |= answer;
        }
        return answer | fails | piped_bits;
    }
    let Expr::Ident(name, name_span, _) = head else {
        let _ = eval_expr(ctx, head, env);
        return TOP | piped_bits;
    };
    if env.contains_key(name.as_str()) {
        // a local function value: what it does when it is run is as unknown as
        // what it answers, whatever the program calls by the same name
        ctx.boxed.insert((ctx.current_index, *name_span), TOP & !FAIL);
        return TOP | piped_bits;
    }
    note_arrivals(ctx, name, *name_span, arg_sets);
    if name == "if" {
        let cond_fail = arg_sets[0] & FAIL;
        return arg_sets[1] | arg_sets[2] | cond_fail | piped_bits;
    }
    if name == "err" {
        return ERR | piped_bits;
    }
    if name == "print" {
        return DESC | (arg_sets[0] & FAIL) | piped_bits;
    }
    if let Some(&idx) = may_be_type(&ctx.type_name_slots, name.as_str())
        .then(|| ctx.type_names.get(name.as_str()))
        .flatten()
    {
        // constructing a declared type: grow each field's set by this arg's,
        // dropping failures (a failing arg makes construction propagate, so the
        // field itself only ever holds the successful value's type)
        for (fi, argset) in arg_sets.iter().enumerate() {
            if let Some(slot) = ctx.type_fields[idx].get_mut(fi) {
                let refined = joined(*slot, *argset & !FAIL);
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
        let fails: Set = arg_sets.iter().fold(0, |acc, s| acc | (s & FAIL));
        return ctx.outcomes.built(idx) | fails | piped_bits;
    }
    if name == "entry" {
        let fails: Set = arg_sets.iter().fold(0, |acc, s| acc | (s & FAIL));
        return REC | fails | piped_bits;
    }
    if let Some(&(start, end, caught_at)) = ctx.groups.get(&(name.as_str(), args.len())) {
        let (start, end, caught_at) = (start as usize, end as usize, caught_at as usize);
        let mut out: Set = 0;
        if arg_sets.iter().any(|s| s & NAMED != 0) {
            let field = crate::ast::getter_field(name);
            for (pos, &set) in arg_sets.iter().enumerate() {
                let left = match field {
                    Some(field) => ctx.without_field(set, field),
                    None => set & ctx.turned_down[caught_at + pos],
                };
                note_named(ctx, name, *name_span, pos, left, set);
            }
        }
        // pass-through: a failure in arg `pos` reaches the result only when no arm
        // catches it there. an arm whose pattern is `none`/`(err _)` handles that
        // failure (e.g. `_is_ws none -> false`), so it must not contaminate the
        // result — that spurious `none` is what kept scanner positions off `int`.
        for (pos, arg) in arg_sets.iter().enumerate() {
            out |= (arg & FAIL) & !ctx.caught[caught_at + pos];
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
            if !arm_can_run(params, args, &ctx.consts) {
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
            mark_reader(ctx, i);
            out |= match per_call_builtin(&ctx.program.fns[i]) {
                Some(builtin) => ctx.returns[i] & builtin_answer(builtin, arg_sets),
                None if folds && is_shipped_fold(&ctx.program.fns[i]) => ctx.returns[i] & folded,
                None => ctx.returns[i],
            };
            every &= ctx.returns[i];
        }
        // Two records may share a field's name, and a read off a value whose
        // type nobody wrote runs the getter of one of them. Its none is known
        // to arrive when each of them can hold one.
        if crate::ast::getter_field(name).is_some() {
            let loose = out & NAMED & !every;
            out &= !(KNOWN | NAMED) | every;
            if loose != 0 {
                out |= REC;
            }
        }
        if out & (KNOWN | NAMED) != 0 && !piped {
            let shipped = |k: &usize| ctx.program.fns[*k].file.starts_with("std/");
            if ctx.group_members[start..end].iter().all(shipped) {
                out = settled(ctx, head, *name_span, args, env).unwrap_or(out);
            }
        }
        return out | piped_bits;
    }
    // `join` reads every item and answers the first that fails, so like an
    // element read it answers what a literal can have kept.
    let read = match name.strip_prefix("builtin_").unwrap_or(name) {
        "at" if arg_sets.first().is_some_and(|s| s & (LIST | MAP) != 0) => ctx.stored_fails,
        "join" if arg_sets.first().is_some_and(|s| s & LIST != 0) => ctx.stored_fails,
        // what the box was made around is what running it hands over
        "effect" => {
            let held = ctx.boxed.entry((ctx.current_index, *name_span)).or_insert(0);
            *held |= arg_sets[0];
            0
        }
        _ => 0,
    };
    for (pos, &set) in arg_sets.iter().enumerate().filter(|(_, s)| *s & NAMED != 0) {
        if builtin_checked(name, pos).is_some_and(|takes| takes & REC == 0) {
            note_named(ctx, name, *name_span, pos, set, set);
        }
    }
    let mut answer = builtin_answer(name, arg_sets);
    if answer & KNOWN != 0 && !piped {
        answer = settled(ctx, head, *name_span, args, env).unwrap_or(answer);
    }
    answer | read | piped_bits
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
    let call =
        Expr::App { piped: false, head: Box::new(head.clone()), args, span: at };
    let answer = oracle.answer(&call);
    if let Some(value @ crate::eval::Value::Record { .. }) = &answer {
        ctx.told.insert(site, crate::eval::render(oracle, value, true));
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
/// the yield of the lexical description expression, failures stripped (the
/// bind skips them before the continuation runs). Anything unrecognized is
/// conservatively any-non-failure.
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
        true => (r & !DESC & !FAIL) | ctx.decl_yields[i],
        false => r & !FAIL,
    }
}

/// The declarations `name` dispatches over at this arity, joined. `None` when
/// the name is a builtin or anything else the program did not declare.
fn group_yield<'a>(ctx: &mut Ctx<'a>, name: &'a str, arity: usize) -> Option<Set> {
    let (start, end, _) = *ctx.groups.get(&(name, arity))?;
    let mut out: Set = 0;
    for k in start as usize..end as usize {
        if ctx.passed_over[k] {
            continue;
        }
        let i = ctx.group_members[k];
        mark_reader(ctx, i);
        out |= call_yield(ctx, i);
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
        Expr::App { head: h, piped: true, .. } if matches!(h.as_ref(), Expr::Lambda { .. }) => {
            let Expr::Lambda { body, span, .. } = h.as_ref() else { unreachable!() };
            match ctx.boxed.get(&(ctx.current_index, *span)) {
                Some(&held) if held & (DESC | UNBOXED | FAIL) == 0 => held,
                Some(&held) => (held & !DESC & !FAIL) | desc_yield_of(ctx, body),
                None => desc_yield_of(ctx, body),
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
        // `UNBOXED` beside an answer is the reason the system gave for not
        // doing the work, which `std/os` and `std/net` name.
        Expr::App { head, args, piped, .. } => {
            if let Expr::Ident(n, span, _) = head.as_ref() {
                // Called by a name the declaration binds, so no function of the
                // program's and no builtin says what it hands on. In a module
                // the importer's functions sit in the table under bare names,
                // and an imported module's parameter may share one's.
                if base(n) != "effect" && ctx.boxed.contains_key(&(ctx.current_index, *span)) {
                    return TOP & !FAIL;
                }
                if let Some(y) = group_yield(ctx, n.as_str(), args.len()) {
                    return y;
                }
            }
            if *piped {
                return TOP & !FAIL;
            }
            match head.as_ref() {
                // `effect x` hands over what `x` is. An `x` that is itself an
                // effect is run in its turn, and what that hands over is not
                // known here.
                Expr::Ident(n, span, _) if base(n) == "effect" => {
                    match ctx.boxed.get(&(ctx.current_index, *span)) {
                        Some(&held) if held & (DESC | UNBOXED | FAIL) == 0 => held,
                        _ => TOP & !FAIL,
                    }
                }
                // a file that is not there yields none, which os/read_file names
                // `file_not_found`; the text arm keeps its type, which the loop
                // analyses read
                Expr::Ident(n, _, _) if base(n) == "read_file" => STR | MISSING | UNBOXED,
                // the same absence, and the bytes as they are
                Expr::Ident(n, _, _) if base(n) == "read_bytes" => BYTES | MISSING | UNBOXED,
                // the operating system's secure bytes, which cannot be absent
                Expr::Ident(n, _, _) if base(n) == "random_bytes" => BYTES,
                Expr::Ident(n, _, _) if base(n) == "stdin" => STR,
                Expr::Ident(n, _, _) if base(n) == "read_line" => STR | DONE,
                // status, stdout, stderr — the std wrapper reads them into a record
                Expr::Ident(n, _, _) if base(n) == "run" => LIST | UNBOXED,
                // the handle a later kill names, a listener's port, and the
                // socket handles the net wrappers read into their records
                Expr::Ident(n, _, _)
                    if matches!(
                        base(n),
                        "start" | "listen" | "accept" | "net_port" | "dial" | "net_secure"
                    ) =>
                {
                    INT | UNBOXED
                }
                Expr::Ident(n, _, _) if base(n) == "pool_make" => INT,
                Expr::Ident(n, _, _) if base(n) == "args" => LIST,
                Expr::Ident(n, _, _) if base(n) == "random" => INT,
                // the address at the other end of a connection
                Expr::Ident(n, _, _) if base(n) == "net_peer" => STR | UNBOXED,
                // the bytes a connection had waiting, as text
                Expr::Ident(n, _, _) if base(n) == "net_read" => STR | UNBOXED,
                // the same read, as the bytes they are
                Expr::Ident(n, _, _) if base(n) == "net_read_bytes" => BYTES | UNBOXED,
                // an unset variable yields none, which is a value the consumer
                // dispatches on rather than a failure it has to trap
                Expr::Ident(n, _, _) if base(n) == "env" => STR | MISSING,
                Expr::Ident(n, _, _) if matches!(base(n), "exists" | "is_dir") => TRUE | FALSE,
                // milliseconds since the epoch, or none for a file that is not
                // there, which os/modified names `file_not_found`
                Expr::Ident(n, _, _) if base(n) == "modified" => INT | MISSING | UNBOXED,
                Expr::Ident(n, _, _) if base(n) == "list_dir" => LIST | MISSING | UNBOXED,
                Expr::Ident(n, _, _) if base(n) == "now" => INT,
                // the program ends there, so nothing is ever handed over
                Expr::Ident(n, _, _) if base(n) == "exit" => 0,
                // whatever some fiber gave the pool, which may be anything
                Expr::Ident(n, _, _) if base(n) == "pool_take" => TOP & !FAIL,
                // an unset variable yields none, which is a value the consumer
                // dispatches on rather than a failure it has to trap; an
                // effect with nothing to answer yields `done` when it finished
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
                    DONE | UNBOXED
                }
                _ => TOP & !FAIL,
            }
        }
        // `a >> b` yields what its right side yields
        // a join yields nothing a continuation would see
        Expr::Join { .. } => 0,
        Expr::Guard { early, rest, .. } => {
            let rest_yield = match rest.last() {
                Some(Stmt::Expr(e)) => desc_yield_of(ctx, e),
                _ => TOP & !FAIL,
            };
            desc_yield_of(ctx, early) | rest_yield
        }
        _ => TOP & !FAIL,
    }
}

/// The builtin an arm hands its parameters to unchanged, when the builtin's
/// answer depends on what it is handed. Such an arm answers, at each call,
/// what the builtin answers for that call's arguments, where any other arm
/// answers the union over every caller. `math/round` is the one: a float
/// may round to `none` and an int rounds to itself (ruled 2026-09-29), and
/// the union would hand one float caller's `none` to every int caller.
fn per_call_builtin(decl: &FnDecl) -> Option<&str> {
    let [Stmt::Expr(Expr::App { head, args, piped: false, .. })] = decl.body.as_slice() else {
        return None;
    };
    let Expr::Ident(name, _, _) = head.as_ref() else { return None };
    let builtin = name.strip_prefix("builtin_")?;
    if builtin != "round" || args.len() != decl.params.len() {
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
    let mut acc = (init & !FAIL) | THUNK;
    loop {
        let mut inner = env.child(params.len());
        inner.insert(&params[0].0, acc);
        inner.insert(&params[1].0, TOP & !FAIL);
        let answer = eval_expr(ctx, body, &mut inner);
        ctx.lambda_answer = answer;
        let next = acc | (answer & !FAIL);
        if next == acc {
            break;
        }
        acc = next;
    }
    ctx.facts = outer;
    FN
}

/// An arm of the shipped `list/fold`. Every one answers its `init`, an
/// answer of its `f`, or a failure (lib/list/list.kso says so above them),
/// which is what lets a call read its own answer from what it passes.
fn is_shipped_fold(decl: &FnDecl) -> bool {
    decl.params.len() == 3
        && (decl.name == "fold" || decl.name.ends_with("/fold"))
        && &*decl.file == "std/list/list.kso"
}

/// What a call to the shipped `list/fold` can answer, given the sets it
/// passes and the answer of the lambda it hands as `f`: the init, the
/// lambda's answer, or a failure. The arms answer by calling `f`, a value
/// they were handed, and such a call reads as any value at all, so without
/// this every fold answered anything, and a loop that carried a fold's
/// answer kept every iteration (#2302). A `THUNK` stays, because the
/// accumulator rides into the helpers as an argument that may be deferred.
/// A callback that is not a lambda literal keeps the group's own answer.
fn folded(args: &[Expr], arg_sets: &[Set], lambda_answer: Set) -> Set {
    match args {
        [_, _, Expr::Lambda { params, .. }] if params.len() == 2 => {
            arg_sets[1] | lambda_answer | FAIL | THUNK
        }
        _ => TOP,
    }
}

/// A divisor the source spells as a number other than zero.
fn nonzero_literal(e: &Expr) -> bool {
    match e {
        Expr::Int(n, _) => !num_traits::Zero::is_zero(n),
        Expr::Float(x, _) => *x != 0.0,
        _ => false,
    }
}

/// Whether the program shows that `e` is never zero, so that a division by
/// it has one answer: a value worked out from literals and constants, one an
/// `if` around the division tested, one an arm above took the zero of, or a
/// sum or product that is at least one.
fn never_zero(ctx: &Ctx<'_>, e: &Expr, env: &Env<'_>) -> bool {
    if nonzero_literal(e) {
        return true;
    }
    let shown = |f: &Fact<'_>| match f {
        Fact::NonZero(t) => same_expr(t, e),
        Fact::NamedNonZero(n) => matches!(e, Expr::Ident(name, _, _) if name == n),
        _ => false,
    };
    ctx.facts.iter().any(shown)
        || floor_of(ctx, e, env).is_some_and(|k| k >= 1)
        || kept_nonzero(ctx, e, env)
        || folded_number(ctx, e, env, 12).is_some_and(|n| n.other_than_zero())
}

/// A product with one side of one or more and the other not zero. Two sides
/// that are merely not zero say nothing, since two small floats can multiply
/// to `0.0`.
fn kept_nonzero(ctx: &Ctx<'_>, e: &Expr, env: &Env<'_>) -> bool {
    let Expr::BinOp { op: "*", lhs, rhs, .. } = e else { return false };
    [(lhs, rhs), (rhs, lhs)].into_iter().any(|(big, other)| {
        floor_of(ctx, big, env).is_some_and(|k| k >= 1) && never_zero(ctx, other, env)
    })
}

/// A number the source spells out, as the engines would work it out.
enum Number {
    Int(num_bigint::BigInt),
    Float(f64),
}

impl Number {
    fn other_than_zero(&self) -> bool {
        match self {
            Number::Int(n) => !num_traits::Zero::is_zero(n),
            Number::Float(x) => *x != 0.0,
        }
    }

    fn float(&self) -> f64 {
        match self {
            Number::Int(n) => num_traits::ToPrimitive::to_f64(n).unwrap_or(f64::INFINITY),
            Number::Float(x) => *x,
        }
    }
}

/// The number `e` comes to where every piece of it is a literal or a constant
/// written from literals. `depth` bounds the walk, since a constant may name
/// itself.
fn folded_number(ctx: &Ctx<'_>, e: &Expr, env: &Env<'_>, depth: u8) -> Option<Number> {
    let deeper = depth.checked_sub(1)?;
    match e {
        Expr::Int(n, _) => Some(Number::Int(n.clone())),
        Expr::Float(x, _) => Some(Number::Float(*x)),
        Expr::Ident(name, _, _) => folded_number(ctx, constant(ctx, name, env)?, env, deeper),
        Expr::BinOp { op, lhs, rhs, .. } if matches!(*op, "+" | "-" | "*" | "/") => {
            let a = folded_number(ctx, lhs, env, deeper)?;
            let b = folded_number(ctx, rhs, env, deeper)?;
            match (*op, &a, &b) {
                ("+", Number::Int(a), Number::Int(b)) => Some(Number::Int(a + b)),
                ("-", Number::Int(a), Number::Int(b)) => Some(Number::Int(a - b)),
                ("*", Number::Int(a), Number::Int(b)) => Some(Number::Int(a * b)),
                ("/", _, zero) if !zero.other_than_zero() => None,
                ("/", Number::Int(a), Number::Int(b)) => Some(Number::Int(a / b)),
                ("+", ..) => Some(Number::Float(a.float() + b.float())),
                ("-", ..) => Some(Number::Float(a.float() - b.float())),
                ("*", ..) => Some(Number::Float(a.float() * b.float())),
                _ => Some(Number::Float(a.float() / b.float())),
            }
        }
        _ => None,
    }
}

/// The one expression a constant is, when that is all its body holds.
fn constant<'a>(ctx: &Ctx<'a>, name: &str, env: &Env<'_>) -> Option<&'a Expr> {
    if env.contains_key(name) {
        return None;
    }
    let &(start, end, _) = ctx.groups.get(&(name, 0))?;
    if end - start != 1 {
        return None;
    }
    match ctx.program.fns[ctx.group_members[start as usize]].body.as_slice() {
        [Stmt::Expr(e)] => Some(e),
        _ => None,
    }
}

/// A number `e` is known not to fall below, where the facts around it say: a
/// literal, a length, a value an `if` bounded, or a sum or product of them.
fn floor_of(ctx: &Ctx<'_>, e: &Expr, env: &Env<'_>) -> Option<i64> {
    let told = ctx.facts.iter().filter_map(|f| match f {
        Fact::Lower(t, k) if same_expr(t, e) => Some(*k),
        Fact::NamedLower(n, k) if matches!(e, Expr::Ident(name, _, _) if name == n) => Some(*k),
        _ => None,
    });
    if let Some(k) = told.max() {
        return Some(k);
    }
    match e {
        Expr::Int(..) => int_of(e),
        Expr::Float(x, _) if *x >= 1.0 => Some(1),
        Expr::BinOp { op: "+", lhs, rhs, .. } => {
            floor_of(ctx, lhs, env)?.checked_add(floor_of(ctx, rhs, env)?)
        }
        Expr::BinOp { op: "*", lhs, rhs, .. } => {
            match (floor_of(ctx, lhs, env)?, floor_of(ctx, rhs, env)?) {
                (a, b) if a >= 0 && b >= 0 => a.checked_mul(b),
                _ => None,
            }
        }
        _ => {
            let xs = length_of(e)?;
            if let Some(Expr::List(items, _)) = constant(ctx, xs, env) {
                return Some(items.len() as i64);
            }
            let least = ctx.facts.iter().filter_map(|f| match f {
                Fact::AtLeast(name, n) if *name == xs => Some(*n),
                _ => None,
            });
            Some(least.max().unwrap_or(0))
        }
    }
}

/// What a parameter annotated `ty` holds once its arm is chosen.
pub fn annotated_set(ty: &str) -> Set {
    match ty {
        "int" => ANY_INT,
        "float64" => FLOAT,
        "string" => STR,
        "bool" => BOOL,
        "err" => UNBOXED,
        t if is_effect_type(t) => DESC | ERR,
        t if t.ends_with("[]") => LIST,
        t if t.contains('[') => MAP,
        _ => REC,
    }
}

pub fn builtin_set(name: &str, args: &[Set]) -> Set {
    builtin_answer(name, args) & !KNOWN
}

/// `builtin_set`, with a none the builtin can answer marked as known.
fn builtin_answer(name: &str, args: &[Set]) -> Set {
    let name = name.strip_prefix("builtin_").unwrap_or(name);
    let fails: Set = args.iter().fold(0, |acc, s| acc | (s & FAIL));
    let arg = |at: usize| args.get(at).copied().unwrap_or(TOP);
    match name {
        // the box built by hand. What goes in is the box's content, value or
        // err, so the argument's failure bits are held rather than carried
        // an err out of its box goes back into one, and a failure is a box
        // already (#2087)
        "effect" => match args[0] & (UNBOXED | FAIL) != 0 {
            true => DESC | ERR,
            false => DESC,
        },
        "at" => {
            let mut out = fails | MISSING;
            if args[0] & BYTES != 0 {
                out |= INT;
            }
            if args[0] & (LIST | MAP) != 0 {
                out |= TOP & !FAIL;
            }
            if args[0] & STR != 0 {
                out |= STR;
            }
            out
        }
        "append" => BYTES | fails,
        "is_desc" => BOOL | fails,
        "bytes" => BYTES | fails,
        "to_bytes" => BYTES | MISSING | fails,
        "base64_spell" => STR | fails,
        "base64_read" => LIST | MISSING | fails,
        "find2" => INT | fails,
        "find2_below" => INT | fails,
        "number_span" => INT | fails,
        "plain_string" => STR | INT | MISSING | fails,
        "unescape" => STR | MISSING | fails,
        "append_escaped" => BYTES | fails,
        "append_key" => BYTES | fails,
        "append_string" => BYTES | fails,
        // a map's entry at a position: its key, an int or a string, or
        // what it holds; past the last entry, none
        "entry_count" => INT | fails,
        // Only std reaches these two, at positions it has counted, so the
        // none past the end is possible and never known to arrive.
        "key_at" => ANY_INT | STR | NONE | fails,
        "value_at" => (TOP & !FAIL) | NONE | fails,
        "slice" => (args[0] & (BYTES | LIST | STR)) | MISSING | fails,
        // std/list's rest after a drop: a list from a position on, or none
        // for anything that is not a list
        "rest_from" => LIST | MISSING | fails,
        // std's own measured ranges (#1890): a range the library took from a
        // scan of the same value never leaves it, so it answers no none.
        "slice_in" => (args[0] & (BYTES | LIST | STR)) | fails,
        "utf8" => STR | MISSING | fails,
        "built_text" => STR | fails,
        "render_value" => STR | fails,
        "length" => INT | fails,
        "push" | "concat" | "chars" | "split" | "entries" | "keys" | "values" | "sort"
        | "filter" => LIST | fails,
        "map" => LIST | fails,
        // a list written at a position answers none outside it (kanso#2086),
        // and only an int is a position: a list handed any other key is
        // refused at run time on every engine, so it never answers none
        "put" => {
            let outside = match args.get(1).is_none_or(|k| k & ANY_INT != 0) {
                true => MISSING,
                false => 0,
            };
            match args[0] & (MAP | LIST) {
                LIST => LIST | outside | fails,
                0 | MAP => MAP | fails,
                // Which of the two it is, nobody knows, and a map holds any
                // key: the none is possible and not known to arrive.
                _ => MAP | LIST | (outside & !MISS) | fails,
            }
        }
        "delete" => MAP | fails,
        "merge" => REC | fails,
        "join" => STR | fails,
        "replace" => STR | fails,
        "to_int" => ANY_INT | MISSING | fails,
        "to_float" => FLOAT | MISSING | fails,
        "from_code" => STR | MISSING | fails,
        "char_code" => INT | fails,
        "sum" => ANY_INT | fails,
        // A right shift by the zero to sixty-three places the runtime allows
        // makes a non-negative word no larger, so it keeps its bound.
        "bit_shr" => WORD | widths(arg(0)) | fails,
        "bit_and" => WORD | bitwise_widths("&", arg(0), arg(1)) | fails,
        "bit_or" | "bit_xor" => WORD | bitwise_widths("|", arg(0), arg(1)) | fails,
        "bit_not" | "bit_shl" => INT | fails,
        "sqrt" => FLOAT | fails,
        // a float may be NaN or infinite, which rounds to `none`; an int
        // passes through as itself
        "round" => match args[0] & FLOAT != 0 {
            true => ANY_INT | MISSING | fails,
            false => (args[0] & ANY_INT) | fails,
        },
        // a worded chain step answers a description when its subject is one,
        // and whatever its callback answers when the subject has settled
        "bind" | "rescue" | "annotate" => TOP,
        n if is_effect_builtin(n) => DESC | fails,
        _ => TOP,
    }
}

/// What each builtin takes at each position, by bare name: the tags the
/// interpreter runs it on. `builtin_set` above says what a builtin answers;
/// this says what it is handed, and the two are the compiler's whole account
/// of a builtin's type. At the positions a row counts as checked, the literal
/// check refuses a literal the row leaves out and the none check refuses a
/// none. At every position, the language server narrows a parameter handed
/// straight to a builtin.
///
/// The number after a row is how many of its leading positions the
/// compile-time checks enforce; the language server reads every position.
///
/// A row is a claim about the interpreter, the oracle, and
/// `tests/a_builtin_refuses_what_its_row_leaves_out.rs` checks every one by
/// running each tag a row leaves out and reading the refusal. Its fillers
/// for the other positions are fixed, so a row says what a position refuses
/// when the others hold ordinary values: `put` takes a list at 0 when the
/// key is an int. A position past a row's end, a position holding `TOP`,
/// and a builtin with no row are unconstrained.
///
/// Builtins without a row: the ones whose positions take anything (`print`
/// renders what it is handed, `push` stores it), the chain words and
/// `effect`, which read the box itself, and the ones only std reaches, with
/// a value the program cannot supply. `net/read` and `pool/take` hand their
/// builtin a record's `handle`, and only their own module builds the record.
pub const BUILTIN_TAKES: &[(&str, &[Set], usize)] = &[
    ("append", &[BYTES, ANY_INT | STR | BYTES], 0),
    ("bytes", &[STR], 1),
    ("to_bytes", &[LIST], 1),
    ("base64_spell", &[LIST | BYTES], 1),
    ("base64_read", &[STR], 1),
    ("char_code", &[STR], 1),
    ("chars", &[STR], 1),
    ("concat", &[LIST | BYTES, LIST | BYTES], 2),
    ("entries", &[MAP], 1),
    ("keys", &[MAP], 1),
    ("values", &[MAP], 1),
    ("find2", &[BYTES, ANY_INT, ANY_INT, ANY_INT], 0),
    ("find2_below", &[BYTES, ANY_INT, ANY_INT, ANY_INT, ANY_INT], 0),
    ("number_span", &[BYTES, ANY_INT], 0),
    ("from_code", &[ANY_INT], 1),
    ("join", &[LIST, STR], 2),
    ("length", &[STR | BYTES | LIST | MAP], 1),
    ("push", &[LIST | BYTES], 1),
    ("put", &[MAP | LIST, ANY_INT | STR], 1),
    ("delete", &[MAP, ANY_INT | STR], 1),
    ("slice", &[STR | BYTES | LIST, ANY_INT, ANY_INT], 0),
    ("replace", &[STR, STR, STR], 3),
    ("split", &[STR, STR], 2),
    ("to_float", &[ANY_INT | FLOAT | STR | BYTES], 0),
    ("to_int", &[ANY_INT | STR | BYTES], 0),
    ("utf8", &[BYTES | LIST], 0),
    ("sqrt", &[ANY_INT | FLOAT], 1),
    ("round", &[ANY_INT | FLOAT], 1),
    ("bit_and", &[INT, INT], 2),
    ("bit_or", &[INT, INT], 2),
    ("bit_xor", &[INT, INT], 2),
    ("bit_not", &[INT], 1),
    ("bit_shl", &[INT, INT], 2),
    ("bit_shr", &[INT, INT], 2),
    ("random", &[ANY_INT], 1),
    ("random_bytes", &[INT], 1),
    ("sleep", &[ANY_INT], 1),
    ("write", &[STR], 1),
    ("write_err", &[STR], 1),
    ("exit", &[ANY_INT], 1),
    ("env", &[STR], 1),
    ("exists", &[STR], 1),
    ("is_dir", &[STR], 1),
    ("modified", &[STR], 1),
    ("list_dir", &[STR], 1),
    ("read_bytes", &[STR], 1),
    ("read_file", &[STR], 1),
    ("make_dir", &[STR], 1),
    ("write_file", &[STR, STR | BYTES], 2),
    ("run", &[STR, LIST], 2),
    ("start", &[STR, LIST], 2),
    ("kill", &[ANY_INT], 1),
    ("listen", &[ANY_INT], 1),
    ("dial", &[STR, ANY_INT], 2),
    ("net_write", &[TOP, STR | BYTES], 2),
    ("net_secure", &[TOP, STR], 2),
    ("pool_make", &[ANY_INT], 1),
];

/// What a builtin takes at a position, by its bare name or its `builtin_`
/// spelling, when its row constrains it.
pub fn builtin_takes(name: &str, at: usize) -> Option<Set> {
    let name = name.strip_prefix("builtin_").unwrap_or(name);
    let (_, row, _) = BUILTIN_TAKES.iter().find(|(n, _, _)| *n == name)?;
    row.get(at).copied().filter(|&s| s != TOP)
}

/// What a builtin takes at a position the compile-time checks enforce: the
/// first `checked` positions of its row. The rest are refused at run time
/// alone, because refusing a value that may be none there would refuse
/// programs that run, which is a change to the language rather than to its
/// account of a builtin.
pub fn builtin_checked(name: &str, at: usize) -> Option<Set> {
    let bare = name.strip_prefix("builtin_").unwrap_or(name);
    let (_, _, checked) = BUILTIN_TAKES.iter().find(|(n, _, _)| *n == bare)?;
    match at < *checked {
        true => builtin_takes(bare, at),
        false => None,
    }
}

/// The builtins that answer a description: the effects, by their bare name
/// or with the `builtin_` prefix the standard library calls them by. The
/// four nullary ones — `args`, `stdin`, `read_line`, `now` — are read as
/// mentions.
pub fn is_effect_builtin(name: &str) -> bool {
    matches!(
        name.strip_prefix("builtin_").unwrap_or(name),
        "read_file"
            | "read_bytes"
            | "random_bytes"
            | "write"
            | "write_err"
            | "exit"
            | "write_file"
            | "make_dir"
            | "sleep"
            | "random"
            | "env"
            | "exists"
            | "is_dir"
            | "modified"
            | "list_dir"
            | "now"
            | "run"
            | "start"
            | "kill"
            | "listen"
            | "net_port"
            | "net_peer"
            | "accept"
            | "net_read"
            | "net_read_bytes"
            | "dial"
            | "net_secure"
            | "net_write"
            | "net_close"
            | "pool_make"
            | "pool_take"
            | "pool_give"
            | "args"
            | "stdin"
            | "read_line"
    )
}
