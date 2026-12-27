//! What the values of a map hold, and whether one may be taken out, written into
//! and put back in place: `v = m[k]`, then `put m k (push v x)`.

use super::*;

impl<'a> Analysis<'a> {
    /// The candidates for `elems_params` and `returns_elems`, and none in a
    /// program where no arm takes an element out of a parameter, `v = m[k]`:
    /// there the facts could license nothing. Otherwise every parameter used
    /// as a map is one, read, written or handed on, so that a loop that hands
    /// its map to a helper doing the take can carry the promise, and every
    /// group that answers a map is one too.
    pub(super) fn seed_elems(&mut self) {
        let takes = self.real.iter().any(|d| takes_an_element(d));
        if !takes {
            return;
        }
        for decl in &self.real {
            let arity = decl.params.len();
            if !self.called_by_name(&decl.name, arity) {
                continue;
            }
            self.returns_elems.insert((decl.name.clone(), arity));
            for (j, param) in decl.params.iter().enumerate() {
                let Some(p) = param.bound() else { continue };
                if used_as_map(p, &decl.body) {
                    self.elems_params.insert((decl.name.clone(), arity, j));
                }
            }
        }
    }

    /// One round of the map parameters' greatest fixpoint: drop each whose
    /// callers or arms no longer prove it. True when something was dropped.
    pub(super) fn drop_elems(&mut self) -> bool {
        // Each entry goes as soon as its check fails, as in `field_fixpoint`.
        let mut changed = false;
        let params: Vec<_> = self.elems_params.iter().cloned().collect();
        for k in params {
            let (name, arity, j) = &k;
            let stays = self.group(name, *arity).all(|d| match d.params[*j].bound() {
                Some(p) => self.elems_stay_below(p, &d.body, d, Kept::Answer),
                None => true,
            }) && self.elems_handed_over(name, *arity, *j);
            if !stays {
                self.elems_params.remove(&k);
                changed = true;
            }
        }
        let returns: Vec<_> = self.returns_elems.iter().cloned().collect();
        for k in returns {
            let (name, arity) = &k;
            let alone = self
                .group(name, *arity)
                .all(|d| matches!(d.body.last(), Some(Stmt::Expr(e)) if self.elems_alone(e, d)));
            if !alone {
                self.returns_elems.remove(&k);
                changed = true;
            }
        }
        changed
    }

    /// Every call to the group hands in, at `j`, a map whose values only the
    /// map holds. A call under a lambda runs when somebody else decides.
    pub(super) fn elems_handed_over(&self, name: &str, arity: usize, j: usize) -> bool {
        fn sites(a: &Analysis, ctx: &FnDecl, e: &Expr, q: (&str, usize, usize), lam: bool) -> bool {
            let (name, arity, j) = q;
            if let Expr::App { head, args, .. } = e {
                if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == name)
                    && args.len() == arity
                    && (lam || !a.elems_alone(&args[j], ctx))
                {
                    return false;
                }
            }
            let inner = lam || matches!(e, Expr::Lambda { .. });
            child_exprs(e).all(|c| sites(a, ctx, c, q, inner))
        }
        self.mentions.mentioning(name).iter().all(|&d| {
            let caller = &self.program.fns[d];
            caller.body.iter().all(|stmt| {
                let e = stmt.expr();
                sites(self, caller, e, (name, arity, j), false)
            })
        })
    }

    /// The map `e` evaluates to holds values nothing else holds: a literal
    /// of unique values, a write into such a map that nobody else holds of a
    /// value nobody else holds, or a parameter or binding that is one.
    pub(super) fn elems_alone(&self, e: &Expr, ctx: &FnDecl) -> bool {
        match e {
            Expr::MapLit(entries, _) => entries.iter().all(|(_, v)| self.unique_in(v, ctx, None)),
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                    self.elems_alone(&args[1], ctx) && self.elems_alone(&args[2], ctx)
                }
                Expr::Ident(n, _, _) if n == "put" && args.len() == 3 => {
                    self.elems_alone(&args[0], ctx)
                        && self.unique_in(&args[0], ctx, None)
                        && self.unique_in(&args[2], ctx, None)
                }
                Expr::Ident(n, _, _) if n == "delete" && args.len() == 2 => {
                    self.elems_alone(&args[0], ctx) && self.unique_in(&args[0], ctx, None)
                }
                Expr::Ident(n, _, _) => self.returns_elems.contains(&(n.to_string(), args.len())),
                _ => false,
            },
            Expr::Guard { early, rest, .. } => {
                self.elems_alone(early, ctx)
                    && matches!(rest.last(), Some(Stmt::Expr(t)) if self.elems_alone(t, ctx))
            }
            Expr::Ident(n, _, _) => {
                let arity = ctx.params.len();
                match ctx.params.iter().position(|p| p.bound() == Some(n.as_str())) {
                    Some(j) => self.elems_params.contains(&(ctx.name.clone(), arity, j)),
                    None => bound_in(&ctx.body, n).is_some_and(|b| self.elems_alone(b, ctx)),
                }
            }
            _ => false,
        }
    }

    /// No value of map `p` is kept by `e` beyond the map: `p` is written
    /// into, counted, handed to a parameter that keeps the same promise or
    /// answered whole, and an element is read only to be compared, read
    /// further or interpolated, or taken out to go back in at its key.
    pub(super) fn elems_stay(&self, p: &str, e: &Expr, ctx: &FnDecl, kept: Kept) -> bool {
        if let Some((what, below)) = crate::order::line(e) {
            return self.elems_stay(p, what, ctx, Kept::Held)
                && self.elems_stay(p, below, ctx, kept);
        }
        let named = |x: &Expr| matches!(x, Expr::Ident(n, _, _) if n == p);
        match e {
            Expr::Ident(n, _, _) if n == p => kept == Kept::Answer,
            Expr::Index { base, index, .. } if named(base) => {
                (kept == Kept::Read || goes_back(p, e, &ctx.body))
                    && self.elems_stay(p, index, ctx, Kept::Read)
            }
            Expr::Index { base, index, .. } => {
                self.elems_stay(p, base, ctx, Kept::Read)
                    && self.elems_stay(p, index, ctx, Kept::Read)
            }
            Expr::BinOp { op, lhs, rhs, .. } => {
                let k = match matches!(*op, "<" | "<=" | ">" | ">=" | "==" | "!=") {
                    true => Kept::Read,
                    false => Kept::Held,
                };
                self.elems_stay(p, lhs, ctx, k) && self.elems_stay(p, rhs, ctx, k)
            }
            Expr::Str(parts, _) => parts.iter().all(|part| match part {
                TemplatePart::Lit(_) => true,
                TemplatePart::Interp(x) => self.elems_stay(p, x, ctx, Kept::Read),
            }),
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                    self.elems_stay(p, &args[0], ctx, Kept::Read)
                        && self.elems_stay(p, &args[1], ctx, kept)
                        && self.elems_stay(p, &args[2], ctx, kept)
                }
                Expr::Ident(n, _, _)
                    if matches!(n.as_str(), "put" | "delete")
                        && args.first().is_some_and(named) =>
                {
                    args[1..].iter().all(|a| self.elems_stay(p, a, ctx, Kept::Held))
                }
                Expr::Ident(n, _, _)
                    if matches!(n.as_str(), "length" | "keys") && args.len() == 1 =>
                {
                    named(&args[0]) || self.elems_stay(p, &args[0], ctx, Kept::Held)
                }
                Expr::Ident(n, _, _) => args.iter().enumerate().all(|(i, a)| match named(a) {
                    true => self.elems_params.contains(&(n.to_string(), args.len(), i)),
                    false => self.elems_stay(p, a, ctx, Kept::Held),
                }),
                _ => mentions(p, e) == 0,
            },
            Expr::Guard { cond, early, rest, .. } => {
                self.elems_stay(p, cond, ctx, Kept::Read)
                    && self.elems_stay(p, early, ctx, Kept::Answer)
                    && self.elems_stay_below(p, rest, ctx, kept)
            }
            Expr::Block(stmts, _) => self.elems_stay_below(p, stmts, ctx, kept),
            Expr::Lambda { .. } => mentions(p, e) == 0,
            _ => child_exprs(e).all(|c| self.elems_stay(p, c, ctx, Kept::Held)),
        }
    }

    pub(super) fn elems_stay_below(
        &self,
        p: &str,
        stmts: &[Stmt],
        ctx: &FnDecl,
        kept: Kept,
    ) -> bool {
        stmts.iter().enumerate().all(|(n, stmt)| match stmt {
            Stmt::Expr(t) if n + 1 == stmts.len() => self.elems_stay(p, t, ctx, kept),
            Stmt::Bind { expr, .. } | Stmt::Expr(expr) => self.elems_stay(p, expr, ctx, Kept::Held),
        })
    }

    /// A read `p[k]` that takes the element away: `p` is a map parameter
    /// whose values only it holds, every caller hands it over and this arm
    /// writes it in place, and the read is bound to a name that goes back
    /// into `p` at the same key, written into there and only read besides.
    /// Until the write puts it back, the map holds the element and nobody
    /// reads the map.
    pub(super) fn element_moves(&self, p: &str, read: &Expr, ctx: &FnDecl) -> bool {
        let arity = ctx.params.len();
        let Some(j) = ctx.params.iter().position(|q| q.bound() == Some(p)) else {
            return false;
        };
        // a linear parameter that is written is used once in every arm, so
        // the outer write is in place too
        self.elems_params.contains(&(ctx.name.clone(), arity, j))
            && self.linear_params.contains(&ctx.name, arity, j)
            && goes_back(p, read, &ctx.body)
    }
}

/// Where a map element read sits in the program: a value that is kept, an
/// operand read and let go, or the answer of the arm.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kept {
    Held,
    Read,
    Answer,
}

/// Whether `body` uses `p` as a map: reads an element of it, writes into it
/// or hands it whole to a call.
pub(super) fn used_as_map(p: &str, body: &[Stmt]) -> bool {
    fn uses(p: &str, e: &Expr) -> bool {
        let named = |x: &Expr| matches!(x, Expr::Ident(n, _, _) if n == p);
        let here = match e {
            Expr::Index { base, .. } => named(base),
            Expr::App { args, .. } => args.iter().any(named),
            _ => false,
        };
        here || crate::any_child(e, |c| uses(p, c))
    }
    body.iter().any(|stmt| uses(p, stmt.expr()))
}

/// Whether some binding in `decl` reads an element of a parameter, or some
/// template starts with one.
pub(super) fn takes_an_element(decl: &FnDecl) -> bool {
    fn reads(decl: &FnDecl, e: &Expr) -> bool {
        matches!(e, Expr::Index { base, .. } if matches!(base.as_ref(), Expr::Ident(n, _, _)
            if decl.params.iter().any(|p| p.bound() == Some(n))))
            || crate::any_child(e, |c| reads(decl, c))
    }
    fn starts_with(decl: &FnDecl, e: &Expr) -> bool {
        first_piece(e).is_some_and(|first| reads(decl, first))
            || crate::any_child(e, |c| starts_with(decl, c))
    }
    fn binds(decl: &FnDecl, body: &[Stmt]) -> bool {
        body.iter().any(|stmt| match stmt {
            Stmt::Bind { expr, .. } => reads(decl, expr),
            Stmt::Expr(e) => below(e).is_some_and(|rest| binds(decl, rest)),
        })
    }
    // most functions read no element at all, and one walk says so
    decl.body.iter().any(|s| reads(decl, s.expr()))
        && (binds(decl, &decl.body) || decl.body.iter().any(|s| starts_with(decl, s.expr())))
}

/// Whether the element `read` takes out of `p` goes back in at its key, by way
/// of a name or straight into the write: `put p k "{f p[k]}…"`.
pub(super) fn goes_back(p: &str, read: &Expr, body: &[Stmt]) -> bool {
    take_of(p, read, body).is_some() || body.iter().any(|s| joined_back(p, read, s.expr()))
}

/// `put p k "{p[k]}…"` or `put p k "{f p[k]}…"` somewhere in `e`, where the
/// element read is `read` itself.
pub(super) fn joined_back(p: &str, read: &Expr, e: &Expr) -> bool {
    let is = |x: &Expr, n: &str| matches!(x, Expr::Ident(m, _, _) if m == n);
    if matches!(e, Expr::Lambda { .. }) {
        return false;
    }
    if let (Expr::App { head, args, .. }, Expr::Index { index, .. }) = (e, read) {
        if is(head, "put") && args.len() == 3 && is(&args[0], p) && same_key(&args[1], index) {
            return first_piece(&args[2]).is_some_and(|first| match first {
                Expr::App { args, .. } => args.len() == 1 && std::ptr::eq(&args[0], read),
                _ => std::ptr::eq(first, read),
            });
        }
    }
    crate::any_child(e, |c| joined_back(p, read, c))
}

/// Whether two keys are written the same: one name, or one literal.
pub(super) fn same_key(a: &Expr, b: &Expr) -> bool {
    match (a, b) {
        (Expr::Ident(a, _, _), Expr::Ident(b, _, _)) => a == b,
        (Expr::Int(a, _), Expr::Int(b, _)) => a == b,
        (Expr::Str(a, _), Expr::Str(b, _)) => match (a.as_slice(), b.as_slice()) {
            ([TemplatePart::Lit(a)], [TemplatePart::Lit(b)]) => a == b,
            _ => false,
        },
        _ => false,
    }
}

/// What a template of several pieces starts with, when that is a value.
pub(super) fn first_piece(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::Str(parts, _) if parts.len() > 1 => match parts.first() {
            Some(TemplatePart::Interp(first)) => Some(first),
            _ => None,
        },
        _ => None,
    }
}

/// The name a take binds, when `read` is `p[k]` in `v = f p[k]` (or `v =
/// p[k]`) and every later mention of `v` is in the one write `put p k (w v
/// …)` that puts it back at the same key: `w` is a builtin write into `v`
/// whose other arguments only read it, or a template that starts with it.
/// Neither `p` nor `k` is bound again in the block, and `p` is read nowhere
/// else in the binding.
pub(super) fn take_of<'b>(p: &str, read: &Expr, body: &'b [Stmt]) -> Option<&'b str> {
    let Expr::Index { index, .. } = read else { return None };
    if !same_key(index, index) {
        return None;
    }
    for (i, stmt) in body.iter().enumerate() {
        match stmt {
            Stmt::Expr(e) => {
                if let Some(v) = below(e).and_then(|rest| take_of(p, read, rest)) {
                    return Some(v);
                }
            }
            Stmt::Bind { pattern: Pattern::Var(v, _), expr } if contains(expr, read) => {
                let wrapped = match expr {
                    Expr::App { args, .. } => args.len() == 1 && std::ptr::eq(&args[0], read),
                    _ => std::ptr::eq(expr, read),
                };
                let binds = |name: &str| {
                    body.iter()
                        .filter(|s| matches!(s, Stmt::Bind { pattern: Pattern::Var(n, _), .. } if n == name))
                        .count()
                };
                // `p` is a parameter and `k` and `v` are each bound once
                let key_moves = matches!(index.as_ref(), Expr::Ident(k, _, _) if binds(k) > 1);
                if !wrapped || mentions(p, expr) != 1 || binds(p) > 0 || key_moves {
                    return None;
                }
                let later = &body[i + 1..];
                let total: usize = later.iter().map(|s| mentions(v, s.expr())).sum();
                let back: usize = later.iter().map(|s| puts_back(p, index, v, s.expr())).sum();
                return (total > 0 && back == total && binds(v) == 1).then_some(v.as_str());
            }
            _ => {}
        }
    }
    None
}

/// Mentions of `v` inside writes `put p k (w v …)` in `e`, where `w` writes
/// into `v` and its other arguments only read `v`.
pub(super) fn puts_back(p: &str, k: &Expr, v: &str, e: &Expr) -> usize {
    let is = |x: &Expr, n: &str| matches!(x, Expr::Ident(m, _, _) if m == n);
    if let Expr::App { head, args, .. } = e {
        if is(head, "put") && args.len() == 3 && is(&args[0], p) && same_key(&args[1], k) {
            // a template reads every piece before it joins
            if first_piece(&args[2]).is_some_and(|first| is(first, v)) {
                return mentions(v, &args[2]);
            }
            if let Expr::App { head: wh, args: wargs, .. } = &args[2] {
                let writes = matches!(wh.as_ref(), Expr::Ident(h, _, _)
                    if matches!(h.as_str(), "put" | grows_first!()));
                if writes
                    && wargs.first().is_some_and(|f| is(f, v))
                    && wargs[1..].iter().all(|a| !holds(v, a))
                {
                    return mentions(v, &args[2]);
                }
            }
            return 0;
        }
    }
    let mut n = 0;
    crate::for_each_child(e, |c| n += puts_back(p, k, v, c));
    n
}
