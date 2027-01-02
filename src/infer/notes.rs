//! What the pass writes down for the checker: an outcome nobody handles, a
//! value something never takes, and what an operator is owed.

use super::*;

/// Notes the outcomes of the program's own in `left`, which reach something
/// that turns them down among the `whole` of a value.
#[inline]
pub(super) fn note_named(
    ctx: &mut Ctx<'_>,
    called: &str,
    at: crate::diag::Span,
    pos: usize,
    left: Set,
    whole: Set,
) {
    if !ctx.for_check {
        return;
    }
    let left = left & NAMED;
    if left != 0 {
        let decl = ctx.current_index as u32;
        let arrival = Arrival::new(decl, called, at, pos, Outcome::Named);
        ctx.arrivals.insert(arrival);
        *ctx.untaken.entry(arrival).or_insert(0) |= left | (whole & RUN);
    }
}

/// Notes the outcomes a line of a body answers, which nothing reads.
#[inline]
pub(super) fn note_dropped<'a>(ctx: &mut Ctx<'a>, line: &'a Expr) {
    if !ctx.for_check {
        return;
    }
    if !ctx.outcomes.named.is_empty() {
        let answer = desc_yield_of(ctx, line);
        note_unread(ctx, line.span(), answer);
    }
}

/// Notes the outcomes in an answer nothing reads. An answer of one type alone
/// says the same thing every time, so leaving it unread hides nothing.
#[inline]
pub(super) fn note_unread(ctx: &mut Ctx<'_>, at: crate::diag::Span, answer: Set) {
    if !ctx.for_check {
        return;
    }
    if (answer & !(EFFECT | THUNK)).count_ones() > 1 {
        note_named(ctx, DROPPED, at, 0, answer, answer);
    }
}

/// The outcomes among `named` that have no field `field`.
pub(super) fn without_field(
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
#[inline]
pub(super) fn note_arrivals(ctx: &mut Ctx<'_>, called: &str, at: crate::diag::Span, sets: &[Set]) {
    if !ctx.for_check {
        return;
    }
    for (pos, set) in sets.iter().enumerate() {
        for (bit, outcome) in [(MISS, Outcome::Missing), (ZERO, Outcome::ZeroDivisor)] {
            if set & bit != 0 {
                let decl = ctx.current_index as u32;
                ctx.arrivals.insert(Arrival::new(decl, called, at, pos, outcome));
            }
        }
    }
}

/// The kinds a group's arms take at each position only as written values. An
/// arm for 0 and an arm for 1 leave every other number without one; a `true`
/// arm alone leaves `false`. For an operator, every number, string and bool
/// its arms leave out: the arms are asked about one that stands beside a
/// record. `==` answers for any two values, whatever its arms take.
pub(super) fn unlisted(
    program: &Program,
    groups: &HashMap<(&str, usize), (u32, u32, u32)>,
    members: &[usize],
    passed_over: &[bool],
    types: &HashMap<&str, usize>,
    rows: usize,
) -> Vec<Set> {
    let mut left: Vec<Set> = Vec::new();
    for (key, &(start, end, row)) in groups {
        let arms = || {
            (start as usize..end as usize)
                .filter(|&k| !passed_over[k])
                .map(|k| &program.fns[members[k]].params)
        };
        let operator = key.0 != "==" && crate::is_operator(key.0);
        for pos in 0..key.1 {
            let written = match operator {
                true => PRIMS,
                false => arms().fold(0, |held, params| held | written_kind(&params[pos])),
            };
            if written == 0 {
                continue;
            }
            let open =
                written & !arms().fold(0, |t, params| t | takes(&params[pos], program, types));
            if open != 0 {
                left.resize(rows, 0);
                left[row as usize + pos] = open;
            }
        }
    }
    left
}

/// What an operator's arms are asked about beside a record.
pub(super) const PRIMS: Set = ANY_INT | FLOAT | STR | BOOL;

/// The kind of value a pattern writes out, if it writes one.
pub(super) fn written_kind(pattern: &Pattern) -> Set {
    match pattern {
        Pattern::IntLit(..) => ANY_INT,
        Pattern::StrLit(..) => STR,
        Pattern::Nullary(name, _) if name == "true" || name == "false" => BOOL,
        _ => 0,
    }
}

/// The numbers, strings and bools an arm takes whatever their value is.
pub(super) fn takes(pattern: &Pattern, program: &Program, types: &HashMap<&str, usize>) -> Set {
    match pattern {
        Pattern::Var(..) | Pattern::Wildcard(..) | Pattern::Keyed { .. } => TOP,
        Pattern::Nullary(name, _) if name == "true" => TRUE,
        Pattern::Nullary(name, _) if name == "false" => FALSE,
        Pattern::Annotated { ty, .. } => type_takes(ty, program, types, 0),
        _ => 0,
    }
}

pub(super) fn type_takes(
    ty: &str,
    program: &Program,
    types: &HashMap<&str, usize>,
    steps: usize,
) -> Set {
    match ty {
        "int" => ANY_INT,
        "string" => STR,
        "bool" => BOOL,
        "float64" => FLOAT,
        "bytes" | "none" | "done" => 0,
        "some" | "any" => TOP,
        _ if ty.contains('[') => 0,
        _ => {
            // a name nothing declares is reported where it is written, and a
            // type that names itself by way of another is too
            let Some(&at) = types.get(ty).filter(|_| steps <= program.types.len()) else {
                return TOP;
            };
            let parts = &program.types[at];
            let each = parts.members.iter().chain(parts.parent.as_ref());
            each.fold(0, |t, part| t | type_takes(part, program, types, steps + 1))
        }
    }
}

/// The kinds in `set` that say what the value is. A division by zero answers
/// `divide_by_zero`, which a set holds as a string and a record together, so
/// a string beside a record may be no string of the program's.
pub(super) fn told_apart(set: Set) -> Set {
    match set & (STR | REC) == STR | REC {
        true => set & !STR,
        false => set,
    }
}

/// Notes an argument known to be of a kind its position takes only as written
/// values. A set grows as the pass goes on, and one that has grown to what the
/// pass knows nothing about says nothing, so the last visit to a call decides.
pub(super) fn note_unlisted(
    ctx: &mut Ctx<'_>,
    called: &str,
    at: crate::diag::Span,
    row: usize,
    sets: &[Set],
) {
    const ANYTHING: Set = FLOAT | STR | LIST | MAP;
    if ctx.unlisted.is_empty() {
        return;
    }
    for (pos, &set) in sets.iter().enumerate() {
        let left = told_apart(set) & ctx.unlisted[row + pos];
        if left == 0 {
            continue;
        }
        let decl = ctx.current_index as u32;
        let arrival = Arrival::new(decl, called, at, pos, Outcome::Unlisted);
        match set & ANYTHING == ANYTHING {
            true => ctx.arrivals.remove(&arrival),
            false => ctx.arrivals.insert(arrival),
        };
    }
}

/// Notes a number, a string or a bool beside a record, where an operator's
/// arms leave it out: the record sends the pair to the arms. A side that may
/// be something else says nothing, since the pair may then be the builtin's.
pub(super) fn note_left_out(
    ctx: &mut Ctx<'_>,
    op: &str,
    at: crate::diag::Span,
    row: usize,
    a: Set,
    b: Set,
) {
    if ctx.unlisted.is_empty() {
        return;
    }
    let a_record = |set: Set| set & RECS != 0 && set & !(RECS | THUNK | RUN) == 0;
    for (pos, beside, set) in [(0, b, a), (1, a, b)] {
        let decl = ctx.current_index as u32;
        let arrival = Arrival::new(decl, op, at, pos, Outcome::Unlisted);
        let left = told_apart(set) & ctx.unlisted[row + pos];
        // a set only grows, so the last visit says what the pair is
        if left != 0 && a_record(beside) && set & TOP != TOP {
            let sole = set & !(left | THUNK) == 0;
            ctx.arrivals.insert(arrival);
            ctx.untaken.insert(arrival, if sole { left } else { left | RUN });
        } else {
            ctx.arrivals.remove(&arrival);
        }
    }
}

/// Notes an operand known to be of no kind its operator takes, and a pair no
/// order is defined for (#2629). The arithmetic operators take numbers, the
/// bitwise three whole numbers, and an ordering two numbers or two strings. A
/// record goes to the operator's arms where it has some. Where it has none, a
/// record may still stand for the number or the string its type is built on,
/// so it is known to be neither only in a program with no such type.
#[inline]
pub(super) fn note_unfit(
    ctx: &mut Ctx<'_>,
    op: &str,
    at: crate::diag::Span,
    armed: bool,
    a: Set,
    b: Set,
) {
    if !ctx.for_check || matches!(op, "==" | "!=") {
        return;
    }
    let record = if ctx.stands_for_a_value { RECS } else { 0 };
    let takes = crate::owed::operand(op) | record;
    let to_the_arms = armed && (a | b) & RECS != 0;
    let never = |set: Set| known(set) && !to_the_arms && kinds(set) & takes == 0;
    let (a_never, b_never) = (never(a), never(b));
    let apart =
        crate::owed::orders(op) && !(a_never || b_never || to_the_arms) && no_order(a, b, record);
    for (pos, set, unfit) in [(0, a, a_never || apart), (1, b, b_never || apart)] {
        note_fit(ctx, op, at, pos, set, unfit);
    }
}

/// Whether two values are known to be a number and a string, which have no
/// order between them. `record` is what may stand for either.
pub(super) fn no_order(a: Set, b: Set, record: Set) -> bool {
    let without = |kind: Set| kinds(a) & kind == 0 || kinds(b) & kind == 0;
    known(a) && known(b) && without(crate::owed::NUMBER | record) && without(STR | record)
}

/// Notes an argument known to be of no kind a builtin takes there (#2631), by
/// `BUILTIN_TAKES`. A record may stand for a value here as it may beside an
/// operator, and a none has checks of its own.
#[inline]
pub(super) fn note_unfit_arguments(
    ctx: &mut Ctx<'_>,
    name: &str,
    at: crate::diag::Span,
    sets: &[Set],
) {
    if !ctx.for_check {
        return;
    }
    let record = if ctx.stands_for_a_value { RECS } else { 0 };
    for (pos, &set) in sets.iter().enumerate() {
        if !(known(set) || ctx.unfit) {
            continue;
        }
        let Some(takes) = builtin_takes(name, pos) else { continue };
        let taken = takes | record | NONE | if takes & INT != 0 { ANY_INT } else { 0 };
        note_fit(ctx, name, at, pos, set, known(set) && kinds(set) & taken == 0);
    }
}

/// Notes an argument known to be of no kind that gets past what the function
/// does with it (`owed`), and a number beside a string where it orders the two.
#[inline]
pub(super) fn note_owed(
    ctx: &mut Ctx<'_>,
    name: &str,
    at: crate::diag::Span,
    row: usize,
    sets: &[Set],
) {
    if !ctx.for_check {
        return;
    }
    let record = if ctx.stands_for_a_value { RECS } else { 0 };
    for (pos, &set) in sets.iter().enumerate() {
        let owed = ctx.owed[row + pos];
        if owed.takes & TOP == TOP && owed.beside == 0 {
            continue;
        }
        let never = known(set) && kinds(set) & (owed.takes | record | NONE) == 0;
        let apart = (sets.iter().enumerate().take(64))
            .any(|(i, &other)| owed.beside >> i & 1 == 1 && no_order(set, other, record));
        note_fit(ctx, name, at, pos, set, never || apart);
    }
}

/// What a value is, without the marks that say how it arrived.
pub(super) fn kinds(set: Set) -> Set {
    set & (TOP | NAMED) & !THUNK
}

/// Whether a set says what a value is. An outcome and an effect have checks of
/// their own, and a value nothing reaches is of no kind at all.
pub(super) fn known(set: Set) -> bool {
    kinds(set) != 0 && set & (KNOWN | NAMED | DESC) == 0
}

/// Notes a value handed to something that never takes it, or takes the note
/// back: a set only grows, so the last visit says what the value is.
#[inline(always)]
pub(super) fn note_fit(
    ctx: &mut Ctx<'_>,
    called: &str,
    at: crate::diag::Span,
    pos: usize,
    set: Set,
    unfit: bool,
) {
    if !ctx.for_check {
        return;
    }
    if unfit || ctx.unfit {
        note_or_forget(ctx, called, at, pos, set, unfit);
    }
}

#[cold]
pub(super) fn note_or_forget(
    ctx: &mut Ctx<'_>,
    called: &str,
    at: crate::diag::Span,
    pos: usize,
    set: Set,
    unfit: bool,
) {
    let arrival = Arrival::new(ctx.current_index as u32, called, at, pos, Outcome::Unfit);
    if unfit {
        ctx.arrivals.insert(arrival);
        ctx.untaken.insert(arrival, kinds(set));
        ctx.unfit = true;
    } else if ctx.arrivals.remove(&arrival) {
        ctx.untaken.remove(&arrival);
    }
}
