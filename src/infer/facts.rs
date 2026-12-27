//! What the conditions above an expression prove about it, and what a loop's
//! callers prove about its parameters: that an index is inside a list, that a
//! counter has a floor, that a parameter holds a length.

use super::*;

/// What an enclosing `if` has established about the reads under one of its
/// arms (ruled 2026-09-16, the bound the checker discharges): the condition
/// holds in the first arm and fails in the second, and `and`, `or` and
/// `not` are `if`s the parser wrote, so one walk reads them all. A fact
/// names the expressions it saw, and a read matches one by shape
/// (`same_expr`), so `chars[at + 1]` under `at + 1 <= length chars` is the
/// read the fact is about and `chars[at]` is not.
#[derive(Clone, Copy)]
pub(super) enum Fact<'a> {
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
pub(super) fn length_of(e: &Expr) -> Option<&str> {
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

pub(super) fn int_of(e: &Expr) -> Option<i64> {
    match e {
        Expr::Int(n, _) => num_traits::ToPrimitive::to_i64(n),
        _ => None,
    }
}

/// Two expressions written the same way: a name, a literal, an operator over
/// two of them, a field read, or a `length` of a name.
pub(super) fn same_expr(a: &Expr, b: &Expr) -> bool {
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
pub(super) fn read_from(e: &Expr) -> Option<&str> {
    match e {
        Expr::Ident(name, _, _) => Some(name),
        Expr::Field { base, .. } => read_from(base),
        _ => read_from(getter_of(e)?.1),
    }
}

/// The getter a call is of and what it reads.
pub(super) fn getter_of(e: &Expr) -> Option<(&str, &Expr)> {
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
pub(super) fn outlives(fact: &Fact<'_>, params: &[(String, crate::diag::Span)]) -> bool {
    let read = match fact {
        Fact::Present(read) | Fact::NonZero(read) => read_from(read),
        Fact::NamedNonZero(name) | Fact::NamedLiteral(name, _) => Some(*name),
        _ => None,
    };
    read.is_some_and(|name| !params.iter().any(|(p, _)| p == name))
}

/// `set` without the none an enclosing test ruled out of `read`.
pub(super) fn unless_present(ctx: &Ctx<'_>, read: &Expr, set: Set) -> Set {
    let present = set & MISS != 0
        && ctx.facts.iter().any(|f| matches!(f, Fact::Present(p) if same_expr(p, read)));
    match present {
        true => set & !MISSING,
        false => set,
    }
}

/// The facts a condition establishes when it `holds`, or when it does not.
pub(super) fn facts_when<'a>(cond: &'a Expr, holds: bool, out: &mut Vec<Fact<'a>>) {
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
pub(super) fn offset_of(e: &Expr) -> (Option<&Expr>, i64) {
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
pub(super) fn rebinds(body: &[Stmt], name: &str) -> bool {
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
pub(super) fn is_one_of(few: &[&str], name: &str) -> bool {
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
pub(super) fn handed_lengths<'p>(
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
            Expr::App { head, args, .. } => {
                if let Expr::Ident(name, _, _) = head.as_ref() {
                    if is_one_of(w.candidates, name) {
                        if !w.arities.contains(&(name.as_str(), args.len())) {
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
pub(super) fn counter_floors<'p>(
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
            Expr::App { head, args, .. } => {
                if let Expr::Ident(name, _, _) = head.as_ref() {
                    if !is_one_of(w.candidates, name) {
                        for arg in args {
                            visit(arg, caller, w);
                        }
                        return;
                    }
                    // a call short of every arm hands the group
                    // on, and its later arguments come from out of sight
                    if !w.arities.contains(&(name.as_str(), args.len())) {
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
pub(super) fn in_range(facts: &[Fact<'_>], index: &Expr, list: &str) -> bool {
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
