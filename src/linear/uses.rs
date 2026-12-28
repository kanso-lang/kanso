//! How many uses of a name can still hold its value when a write happens.
//!
//! A write goes into the value it is handed when nothing reads that value
//! afterwards. A read that ran before the write does not count against it:
//! `put m k (bump m[k])` names `m` twice and holds it once. So this walk
//! keeps apart the uses that hold the value and the reads that let it go, and
//! asks of each read whether it ran first. One that ran after a use, or that
//! may have, counts as a use itself (kanso#2608).
//!
//! Each path is counted alone. One arm of an `if` runs, or the other does,
//! and the answer is the busier one.

use super::*;

/// What one path does with the name.
#[derive(Clone, Copy, Default)]
struct Uses {
    /// Mentions that may hold the value.
    held: usize,
    /// Reads that run where they are written and let the value go.
    placed: usize,
    /// Reads that let the value go, in an expression that may run late.
    loose: usize,
}

impl Uses {
    /// This, then `next` below it on the same path.
    fn then(self, next: Uses) -> Uses {
        let mut all = Uses { held: self.held + next.held, ..Uses::default() };
        match self.held > 0 {
            true => all.held += next.placed + next.loose,
            false => {
                all.placed = next.placed;
                all.loose = next.loose;
            }
        }
        match next.held > 0 {
            true => all.held += self.loose,
            false => all.loose += self.loose,
        }
        all.placed += self.placed;
        all
    }

    /// This or `other`, whichever runs.
    fn or(self, other: Uses) -> Uses {
        Uses {
            held: self.held.max(other.held),
            placed: self.placed.max(other.placed),
            loose: self.loose.max(other.loose),
        }
    }

    /// A condition, which is finished before the arm it picks.
    fn finished(self) -> Uses {
        Uses { placed: self.placed + self.loose, loose: 0, ..self }
    }

    /// An expression inside another, which may run after what follows it.
    fn unplaced(self) -> Uses {
        Uses { placed: 0, loose: self.placed + self.loose, ..self }
    }
}

/// Which reads let the value go, beyond a condition's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reads {
    /// None: a mention outside a condition is a use.
    Conditions,
    /// And those in a write's other arguments, which a builtin forces before
    /// it writes.
    Siblings,
    /// And those bound to a name that is finished with before the write.
    Bindings,
}

impl From<Reads> for Ask<'_> {
    fn from(reads: Reads) -> Self {
        Ask { reads, at: None }
    }
}

/// What a count asks: which reads let the value go, and where the write is.
#[derive(Clone, Copy)]
struct Ask<'t> {
    reads: Reads,
    /// An expression every counted path runs through. An arm that does not
    /// lead to it runs on some other call.
    at: Option<&'t Expr>,
}

impl Ask<'_> {
    /// The two arms of a choice, or the one that leads to where the count was
    /// asked.
    fn choose(self, one: Arm<'_>, other: Arm<'_>, uses: impl Fn(Arm<'_>) -> Uses) -> Uses {
        match self.at {
            Some(at) if one.leads_to(at) => uses(one),
            Some(at) if other.leads_to(at) => uses(other),
            _ => uses(one).or(uses(other)),
        }
    }
}

/// What one side of a choice runs.
#[derive(Clone, Copy)]
enum Arm<'e> {
    Of(&'e Expr),
    Below(&'e [Stmt]),
}

impl Arm<'_> {
    fn leads_to(self, at: &Expr) -> bool {
        fn holds(e: &Expr, at: &Expr) -> bool {
            std::ptr::eq(e, at) || child_exprs(e).any(|c| holds(c, at))
        }
        match self {
            Arm::Of(e) => holds(e, at),
            Arm::Below(stmts) => stmts.iter().any(|s| holds(s.expr(), at)),
        }
    }
}

/// Uses of `var` that could still hold the value when a write happens.
pub(super) fn effective_uses(var: &str, body: &[Stmt]) -> usize {
    // every caller asks only whether this is more than one, so the walk over
    // the bindings is owed only when it could matter
    match of_body(var, body, Reads::Siblings.into()).held {
        held if held <= 1 => held,
        _ => of_body(var, body, Reads::Bindings.into()).held,
    }
}

/// `effective_uses`, on the paths that run `at`, an expression of the body.
/// `return go st if c` hands `st` on whole and the lines below it read two of
/// its fields, and no call does both.
pub(super) fn effective_uses_at(var: &str, body: &[Stmt], at: &Expr) -> usize {
    of_body(var, body, Ask { reads: Reads::Bindings, at: Some(at) }).held
}

/// `effective_uses`, of the field `f` of `p`, with `p.f` standing for a name.
/// The caller has checked that no lambda reads `p`, so no scope hides it.
pub(super) fn effective_uses_of_field(p: &str, f: &str, body: &[Stmt]) -> usize {
    uses_named(p, f, body, &|e| field_path(e).is_some_and(|(base, path)| base == p && path == f))
}

/// `effective_uses_of_field`, where a use of what `f` stands in, the record or
/// one on the way to `f`, is a use of `f` too.
pub(super) fn effective_uses_within(p: &str, f: &str, body: &[Stmt]) -> usize {
    uses_named(p, f, body, &|e| match field_path(e) {
        Some((base, path)) => base == p && (path == f || below_path(f, &path)),
        None => matches!(e, Expr::Ident(n, _, _) if n == p),
    })
}

/// The uses of `p.f`, with every expression `is` picks standing for it.
fn uses_named(p: &str, f: &str, body: &[Stmt], is: &dyn Fn(&Expr) -> bool) -> usize {
    fn named(e: &mut Expr, p: &str, f: &str, is: &dyn Fn(&Expr) -> bool, name: &crate::name::Name) {
        if is(e) {
            *e = Expr::Ident(name.clone(), e.span(), Default::default());
            return;
        }
        // `p.g` names `p` and is no use of `p.f`; `p.f.g` holds one
        if field_path(e).is_some_and(|(base, path)| base == p && !below_path(&path, f)) {
            return;
        }
        crate::for_each_child_mut(e, &mut |c| named(c, p, f, is, name));
    }
    let name = format!("{p}{FIELD}{f}");
    let ident = crate::name::Name::from(name.as_str());
    let mut body = body.to_vec();
    for stmt in &mut body {
        named(stmt.expr_mut(), p, f, is, &ident);
    }
    effective_uses(&name, &body)
}

/// What joins a record and its field in the name `effective_uses_of_field`
/// counts. No name a program writes contains it.
const FIELD: char = '.';

/// `effective_uses`, of one expression.
pub(super) fn effective_uses_in(var: &str, e: &Expr) -> usize {
    of(var, e, Reads::Bindings.into()).held
}

/// Uses of `var` on the busiest path through `body`, less only the reads a
/// condition makes before anything else has the value.
pub(super) fn count_uses(var: &str, body: &[Stmt]) -> usize {
    of_body(var, body, Reads::Conditions.into()).held
}

/// `count_uses`, of one expression.
pub(super) fn count_in_expr(var: &str, e: &Expr) -> usize {
    of(var, e, Reads::Conditions.into()).held
}

/// The uses of `var` in a join that writes onto it and on the paths that run
/// the join. They are equal when nothing outside the join holds the value: a
/// read in a condition, or one bound to a name the join renders, is finished
/// before the join writes, and `return "{s}|{s}" if done` runs on a call that
/// never gets to the join.
pub(super) fn uses_around_a_join(var: &str, join: &Expr, body: &[Stmt]) -> (usize, usize) {
    (of(var, join, Reads::Bindings.into()).held, effective_uses_at(var, body, join))
}

/// Uses of `var` in a body that could still hold its value when the body's
/// last line writes into it.
pub(super) fn held_in_body(var: &str, body: &[Stmt]) -> usize {
    of_body(var, body, Reads::Bindings.into()).held
}

/// Uses of `var` in a condition that could still hold its value once the
/// condition has answered.
pub(super) fn held_by_condition(var: &str, cond: &Expr) -> usize {
    in_condition(var, cond, Reads::Conditions.into()).held
}

fn of_body(var: &str, body: &[Stmt], ask: Ask<'_>) -> Uses {
    let mut all = Uses::default();
    for (i, stmt) in body.iter().enumerate() {
        all = all.then(match stmt {
            Stmt::Bind { .. } if ask.reads == Reads::Bindings => match binding(var, body, i) {
                Binding::Held(e) => of(var, e, ask).unplaced(),
                Binding::Placed(n) => Uses { placed: n, ..Uses::default() },
                Binding::Fed => Uses::default(),
            },
            Stmt::Expr(e) if i + 1 == body.len() => of(var, e, ask),
            Stmt::Bind { expr, .. } | Stmt::Expr(expr) => of(var, expr, ask).unplaced(),
        });
    }
    all
}

/// The uses in `e`. Its conditions' reads are placed when `e` is where a body
/// ends, and a caller that puts `e` anywhere else says so with `unplaced`.
fn of(var: &str, e: &Expr, ask: Ask<'_>) -> Uses {
    if let Some((what, below)) = crate::order::line(e) {
        return of(var, what, ask).unplaced().then(of(var, below, ask));
    }
    match e {
        Expr::Ident(n, _, _) => Uses { held: (n == var) as usize, ..Uses::default() },
        // `return early if cond`: the guard fires or the rest runs
        Expr::Guard { cond, early, rest, .. } => in_condition(var, cond, ask).finished().then(
            ask.choose(Arm::Of(early), Arm::Below(rest), |arm| match arm {
                Arm::Of(e) => of(var, e, ask),
                Arm::Below(stmts) => of_body(var, stmts, ask),
            }),
        ),
        Expr::Block(body, _) => of_body(var, body, ask),
        // `if c a b`: the condition always runs, exactly one arm follows it
        Expr::App { args, .. } if is_if(e) => in_condition(var, &args[0], ask).finished().then(
            ask.choose(Arm::Of(&args[1]), Arm::Of(&args[2]), |arm| match arm {
                Arm::Of(e) => of(var, e, ask),
                Arm::Below(stmts) => of_body(var, stmts, ask),
            }),
        ),
        Expr::App { args, .. } if ask.reads != Reads::Conditions && writes_into(var, e) => {
            let one = Uses { held: 1, ..Uses::default() };
            args[1..]
                .iter()
                .filter(|sibling| holds(var, sibling))
                .fold(one, |all, sibling| all.then(of(var, sibling, ask).unplaced()))
        }
        _ => child_exprs(e).fold(Uses::default(), |all, c| all.then(of(var, c, ask).unplaced())),
    }
}

/// The uses in the condition of an `if` or a guard. `m[k]` with a key that
/// calls and compares nothing answers the element and lets the map go, and so
/// does `st.seen[k]` off a record's field, so `if (m[k] == none) (put m k
/// true) m` holds `m` once, and adding a key a set did not hold does not copy
/// the set. A comparison and a `length` answer a bool and an int, so
/// `return s if length s >= n` and `if (s == "") a b` let `s` go too.
fn in_condition(var: &str, cond: &Expr, ask: Ask<'_>) -> Uses {
    if let Expr::Index { base, index, .. } = cond {
        let field = field_read(base).is_some_and(|(b, _)| b == var) && cheap_key(index);
        if field || strict_read(var, cond) {
            let one = Uses { loose: 1, ..Uses::default() };
            return one.then(in_condition(var, index, ask).unplaced());
        }
    }
    let one = Uses { loose: 1, ..Uses::default() };
    match cond {
        Expr::BinOp { op, lhs, rhs, .. } if compares(op) => {
            let side = |e: &Expr| match e {
                Expr::Ident(n, _, _) if n == var => one,
                _ => in_condition(var, e, ask).unplaced(),
            };
            side(lhs).then(side(rhs))
        }
        Expr::App { head, args, .. }
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == "length")
                && matches!(args.as_slice(), [Expr::Ident(n, _, _)] if n == var) =>
        {
            one
        }
        Expr::App { args, .. } if is_if(cond) => in_condition(var, &args[0], ask)
            .finished()
            .then(in_condition(var, &args[1], ask).or(in_condition(var, &args[2], ask))),
        Expr::App { .. } if ask.reads != Reads::Conditions && writes_into(var, cond) => {
            of(var, cond, ask)
        }
        Expr::Ident(..) | Expr::Lambda { .. } | Expr::Guard { .. } | Expr::Block(..) => {
            of(var, cond, ask)
        }
        _ => child_exprs(cond)
            .fold(Uses::default(), |all, c| all.then(in_condition(var, c, ask).unplaced())),
    }
}

pub(super) fn compares(op: &str) -> bool {
    matches!(op, "==" | "!=" | "<" | "<=" | ">" | ">=")
}

pub(super) fn is_if(e: &Expr) -> bool {
    matches!(e, Expr::App { head, args, .. }
        if args.len() == 3 && matches!(head.as_ref(), Expr::Ident(n, _, _) if n == "if"))
}

/// Whether `e` is a builtin write into `var` by name.
pub(super) fn writes_into(var: &str, e: &Expr) -> bool {
    matches!(e, Expr::App { head, args, .. }
        if matches!(args.first(), Some(Expr::Ident(n, _, _)) if n == var)
            && matches!(head.as_ref(), Expr::Ident(h, _, _)
                if matches!(h.as_str(), "put" | grows_first!())))
}

/// What a binding does with the name.
enum Binding<'e> {
    /// It may hold the value, as any expression may.
    Held(&'e Expr),
    /// Its reads, which run where the binding is written.
    Placed(usize),
    /// Its reads, which a write of the name forces before it writes.
    Fed,
}

/// The binding at `at`: `v = m[i]` then `put m i (v + 1)`. The read answers
/// the element and lets the map go, and every use of `v` is an operand the
/// builtin forces before it writes, so the binding is finished with `m`
/// before the write, exactly as `put m i (m[i] + 1)` is. A use of `v`
/// anywhere else, inside a lambda or a list or passed to another call, could
/// force the read once the map has changed under it, and the binding holds.
fn binding<'e>(var: &str, body: &'e [Stmt], at: usize) -> Binding<'e> {
    let Stmt::Bind { pattern, expr } = &body[at] else { return Binding::Fed };
    let held = Binding::Held(expr);
    let Pattern::Var(v, _) = pattern else { return held };
    let reads = mentions(var, expr);
    let binds = |name: &str| {
        body.iter()
            .filter(|s| matches!(s, Stmt::Bind { pattern: Pattern::Var(n, _), .. } if n == name))
            .count()
    };
    // `sep = if (s == "") "" ","` reads `s` in its condition alone, so what it
    // answers is no part of `s`.
    let keeps = holds(var, expr) && of(var, expr, Reads::Bindings.into()).held > 0;
    if reads == 0 || keeps || binds(var) > 0 || binds(v) > 1 || v == var {
        return held;
    }
    // A plain read of the map is never a thunk (`demand::expensive` keeps a
    // bind with no call and no comparison strict on every engine), so the
    // name holds the element before anything below it runs, wherever the name
    // goes next. toml's `seen = m[key]` handed to `counted` inside the put
    // copied the map every time. A read off a record's field is a call to its getter and may
    // be deferred.
    if strict_read(var, expr)
        && !v.as_str().starts_with(crate::ahead::POOLED)
        && !var.contains(FIELD)
    {
        return Binding::Placed(reads);
    }
    let later = &body[at + 1..];
    let total: usize = later.iter().map(|s| mentions(v, s.expr())).sum();
    let fed = later.iter().try_fold(0, |n, s| fed_to_consumer(var, v, s.expr()).map(|k| n + k));
    match total > 0 && fed == Some(total) {
        true => Binding::Fed,
        false => held,
    }
}
