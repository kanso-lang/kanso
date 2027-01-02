//! What the values of a map hold, and whether one may be taken out, written
//! into and put back in place: `v = m[k]`, then `put m k (push v x)`. The map
//! may be a parameter or sit in a record, and the value may be a record with
//! the list or the string in one of its fields.

use super::*;

/// The step of a path that goes into a map, `users.[].log`. No field is
/// spelled so.
pub(super) const ELEMENT: &str = "[]";

/// A value reached from a parameter by reading fields and map elements:
/// `s.users[k]` is at `users.[]` of `s`.
pub(super) struct Place<'e> {
    pub(super) param: &'e str,
    pub(super) path: String,
    /// The last element read on the way there, `s.users[k]`.
    element: Option<&'e Expr>,
}

impl<'e> Place<'e> {
    fn below(mut self, step: &str) -> Place<'e> {
        self.path = joined(&self.path, step);
        self
    }

    /// The path of the map the last element came out of, and the path from
    /// that element down.
    fn split(&self) -> Option<(&str, &str)> {
        let at = self.path.rfind(ELEMENT)?;
        Some((
            self.path[..at].trim_end_matches(PATH),
            self.path[at + ELEMENT.len()..].trim_start_matches(PATH),
        ))
    }
}

/// `above` and then `below`, where either may be no steps at all.
pub(super) fn joined(above: &str, below: &str) -> String {
    match (above, below) {
        ("", path) | (path, "") => path.to_string(),
        _ => format!("{above}{PATH}{below}"),
    }
}

/// Whether the value at `inner` is the one at `outer` or inside it.
fn within(inner: &str, outer: &str) -> bool {
    outer.is_empty() || inner == outer || below_path(inner, outer)
}

/// The name an element goes by while its arm is asked about. No name a
/// program writes contains a space.
const TAKEN: &str = "the element";

impl<'a> Analysis<'a> {
    /// The place `e` reads, looking through a name, which means one binding
    /// (`versions.rs`), and a function that hands back what it is given,
    /// `list_of m[k]`.
    pub(super) fn place<'e>(&self, e: &'e Expr, ctx: &'e FnDecl) -> Option<Place<'e>> {
        match e {
            Expr::Ident(n, _, _) => {
                if ctx.params.iter().any(|p| p.bound() == Some(n.as_str())) {
                    return Some(Place { param: n, path: String::new(), element: None });
                }
                self.place(bound_in(&ctx.body, n)?, ctx)
            }
            Expr::Field { base, name, .. } => Some(self.place(base, ctx)?.below(name)),
            Expr::Index { base, .. } => {
                let mut at = self.place(base, ctx)?.below(ELEMENT);
                at.element = Some(e);
                Some(at)
            }
            Expr::App { head, args, .. } if args.len() == 1 => {
                let Expr::Ident(g, _, _) = head.as_ref() else { return None };
                if let Some(field) = crate::ast::getter_field(g) {
                    return Some(self.place(&args[0], ctx)?.below(field));
                }
                match self.hands_back.contains(g.as_str()) {
                    true => self.place(&args[0], ctx),
                    false => None,
                }
            }
            _ => None,
        }
    }

    /// Whether the fields' facts say the parameter at a place holds the value
    /// at `path` alone.
    fn held_alone(&self, param: &str, path: &str, ctx: &FnDecl) -> bool {
        let slot = ctx.params.iter().position(|q| q.bound() == Some(param));
        slot.is_some_and(|j| self.field_params.contains(&ctx.name, ctx.params.len(), j, path))
    }

    /// Whether the value at `path` below the place is alone.
    pub(super) fn place_holds_alone(&self, at: &Place, path: &str, ctx: &FnDecl) -> bool {
        if at.path.is_empty() {
            return self.held_alone(at.param, path, ctx);
        }
        self.held_alone(at.param, &joined(&at.path, path), ctx)
    }

    /// Whether `e` reads an element, or something inside one, and takes it.
    pub(super) fn taken_out(&self, e: &Expr, ctx: &FnDecl) -> bool {
        !self.field_params.is_empty()
            && self.place(e, ctx).is_some_and(|at| self.element_moves(&at, ctx))
    }

    /// A read of a map's element, or of something inside one, that takes the
    /// value away. Nothing but the map holds the element, the map is written
    /// in place, and the write puts back at the same key whatever becomes of
    /// the element, which this arm holds nowhere else. Until the write the map
    /// still has the element, and nobody reads the map.
    pub(super) fn element_moves(&self, at: &Place, ctx: &FnDecl) -> bool {
        let (Some((map, inside)), Some(Expr::Index { index, .. })) = (at.split(), at.element)
        else {
            return false;
        };
        if !self.held_alone(at.param, &at.path, ctx) {
            return false;
        }
        let take = Take { a: self, param: at.param, map, key: index, ctx };
        let mut puts = Vec::new();
        ctx.body.iter().for_each(|s| take.puts(s.expr(), &mut puts));
        if puts.is_empty()
            || !puts.iter().all(|(target, put, new)| {
                take.keeps_to_itself(new) && self.unique_in_with(target, ctx, None, Some(put))
            })
        {
            return false;
        }
        // and nothing outside the writes keeps it
        moves_within(TAKEN, inside, &take.arm(true)) && effective_uses(TAKEN, &take.arm(false)) == 0
    }

    /// The group's arms, and the lambda of the fold it is when it is one.
    fn arms_and_folder(&self, name: &str, arity: usize) -> impl Iterator<Item = &FnDecl> {
        let folder = self.folders.get(name).and_then(|f| f.lambda.as_ref());
        self.group(name, arity).chain(folder)
    }

    /// No arm of the group keeps an element that the parameter at `j` holds at
    /// `path`. A field moves when its record is finished with, but a map goes
    /// on after an element is read, so every read of one has to let it go or
    /// put it back. The map itself is counted as any value is, and an arm that
    /// answers an element is finished with the map.
    pub(super) fn arms_let_go(&self, name: &str, arity: usize, j: usize, path: &str) -> bool {
        self.arms_and_folder(name, arity).all(|d| match d.params[j].bound() {
            Some(p) => self.lets_go_below(p, path, &d.body, d, false),
            None => true,
        })
    }

    /// Whether no arm of the group reads an element or holds a lambda, which are
    /// all an arm could keep an element with.
    pub(super) fn arms_read_no_element(&self, name: &str, arity: usize) -> bool {
        fn reads(e: &Expr) -> bool {
            matches!(e, Expr::Index { .. } | Expr::Lambda { .. }) || crate::any_child(e, reads)
        }
        !self.arms_and_folder(name, arity).any(|d| d.body.iter().any(|stmt| reads(stmt.expr())))
    }

    fn lets_go_below(&self, p: &str, path: &str, stmts: &[Stmt], ctx: &FnDecl, kept: bool) -> bool {
        stmts.iter().enumerate().all(|(n, stmt)| match stmt {
            Stmt::Expr(t) if n + 1 == stmts.len() => self.lets_go(p, path, t, ctx, kept),
            // each mention of the name is asked about where it stands
            Stmt::Bind { pattern: Pattern::Var(..), expr } if self.place(expr, ctx).is_some() => {
                self.lets_go(p, path, expr, ctx, false)
            }
            Stmt::Bind { expr, .. } | Stmt::Expr(expr) => self.lets_go(p, path, expr, ctx, true),
        })
    }

    /// Whether `e` keeps no element that `p` holds at `path`. `kept` says that
    /// whatever `e` answers may be kept.
    fn lets_go(&self, p: &str, path: &str, e: &Expr, ctx: &FnDecl, kept: bool) -> bool {
        if let Some((what, below)) = crate::order::line(e) {
            return self.lets_go(p, path, what, ctx, true)
                && self.lets_go(p, path, below, ctx, kept);
        }
        if let Some(at) = self.place(e, ctx) {
            let here = !kept
                || at.element.is_none()
                || at.param != p
                || !within(path, &at.path)
                || self.element_moves(&at, ctx);
            return here && self.keys_let_go(p, path, e, ctx);
        }
        let read = |x: &Expr| self.lets_go(p, path, x, ctx, false);
        let held = |x: &Expr| self.lets_go(p, path, x, ctx, true);
        match e {
            Expr::Index { .. } | Expr::Str(..) => child_exprs(e).all(read),
            Expr::BinOp { op, .. } if uses::compares(op) => child_exprs(e).all(read),
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                    read(&args[0]) && args[1..].iter().all(|a| self.lets_go(p, path, a, ctx, kept))
                }
                Expr::Ident(n, _, _) if n == "length" => args.iter().all(read),
                _ => child_exprs(e).all(held),
            },
            Expr::Guard { cond, early, rest, .. } => {
                read(cond)
                    && self.lets_go(p, path, early, ctx, false)
                    && self.lets_go_below(p, path, rest, ctx, kept)
            }
            Expr::Block(stmts, _) => self.lets_go_below(p, path, stmts, ctx, kept),
            // a name bound to a place goes in as the place itself would
            Expr::Lambda { .. } => !self.reaches(p, e, ctx),
            _ => child_exprs(e).all(held),
        }
    }

    /// The keys and the calls on the way to a place are read there.
    fn keys_let_go(&self, p: &str, path: &str, e: &Expr, ctx: &FnDecl) -> bool {
        match e {
            Expr::Index { base, index, .. } => {
                self.lets_go(p, path, index, ctx, false) && self.keys_let_go(p, path, base, ctx)
            }
            Expr::Field { base, .. } => self.keys_let_go(p, path, base, ctx),
            Expr::App { args, .. } => self.keys_let_go(p, path, &args[0], ctx),
            _ => true,
        }
    }

    /// Whether `e` mentions `p`, or a name bound to something read from it.
    fn reaches(&self, p: &str, e: &Expr, ctx: &FnDecl) -> bool {
        let here =
            matches!(e, Expr::Ident(..)) && self.place(e, ctx).is_some_and(|at| at.param == p);
        here || crate::any_child(e, |c| self.reaches(p, c, ctx))
    }
}

/// What `moves_within` asks of an element in the arm that takes it.
struct Take<'t, 'a> {
    a: &'t Analysis<'a>,
    param: &'t str,
    /// Where the map is, from the parameter.
    map: &'t str,
    key: &'t Expr,
    ctx: &'t FnDecl,
}

impl<'t> Take<'t, '_> {
    /// Whether `e` reads the element itself.
    fn is_element(&self, e: &Expr) -> bool {
        self.a.place(e, self.ctx).is_some_and(|at| {
            at.param == self.param
                && at.split() == Some((self.map, ""))
                && matches!(at.element, Some(Expr::Index { index, .. }) if same_key(index, self.key))
        })
    }

    /// The writes that put something back where the element was: each one's
    /// map, the write and the new value.
    fn puts<'e>(&self, e: &'e Expr, out: &mut Vec<(&'e Expr, &'e Expr, &'e Expr)>) {
        if matches!(e, Expr::Lambda { .. }) {
            return;
        }
        if let Some((target, new)) = self.put(e) {
            out.push((target, e, new));
        }
        child_exprs(e).for_each(|c| self.puts(c, out));
    }

    fn put<'e>(&self, e: &'e Expr) -> Option<(&'e Expr, &'e Expr)> {
        let Expr::App { head, args, .. } = e else { return None };
        let ([target, key, new], Expr::Ident(n, _, _)) = (args.as_slice(), head.as_ref()) else {
            return None;
        };
        if n != "put" || !same_key(key, self.key) {
            return None;
        }
        let at = self.a.place(target, self.ctx)?;
        (at.param == self.param && at.element.is_none() && at.path == self.map)
            .then_some((target, new))
    }

    /// Whether `new` reads the map for nothing but the element. Its parts run
    /// in the order they are written, and one after the write into the element
    /// would find it there. A builtin write and a template have read
    /// everything else by the time they write.
    fn keeps_to_itself(&self, new: &Expr) -> bool {
        let first = match new {
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(h, _, _) if matches!(h.as_str(), "put" | grows_first!()) => {
                    args.first()
                }
                _ => None,
            },
            _ => first_piece(new),
        };
        first.is_some_and(|first| self.is_element(first)) || !self.reads_the_map(new)
    }

    fn reads_the_map(&self, e: &Expr) -> bool {
        if self.is_element(e) {
            return false;
        }
        let here = self.a.place(e, self.ctx).is_some_and(|at| {
            at.param == self.param && (within(self.map, &at.path) || within(&at.path, self.map))
        });
        match (here, e) {
            // `a.log` is a read of the element
            (true, Expr::Field { base, .. }) => self.reads_the_map(base),
            (true, Expr::App { args, .. }) => self.reads_the_map(&args[0]),
            (true, _) => true,
            _ => crate::any_child(e, |c| self.reads_the_map(c)),
        }
    }

    /// The arm with every read of the element spelled `TAKEN`, the names it was
    /// bound to gone, and with what the writes put back or without it.
    fn arm(&self, whole: bool) -> Vec<Stmt> {
        let mut body = self.ctx.body.clone();
        self.renamed(&mut body, whole);
        body
    }

    fn renamed(&self, body: &mut [Stmt], whole: bool) {
        for stmt in body {
            let bound = matches!(stmt, Stmt::Bind { .. });
            let e = stmt.expr_mut();
            match bound && self.is_element(e) {
                true => *e = Expr::Int(0.into(), e.span()),
                false => self.rename(e, whole),
            }
        }
    }

    fn rename(&self, e: &mut Expr, whole: bool) {
        if self.is_element(e) {
            *e = Expr::Ident(TAKEN.into(), e.span(), Default::default());
            return;
        }
        let puts_back = self.put(e).is_some();
        match e {
            Expr::App { args, .. } if puts_back && !whole => {
                args[2] = Expr::Int(0.into(), args[2].span());
            }
            Expr::Guard { cond, early, rest, .. } => {
                self.rename(cond, whole);
                self.rename(early, whole);
                self.renamed(rest, whole);
            }
            Expr::Block(stmts, _) => self.renamed(stmts, whole),
            _ => crate::for_each_child_mut(e, &mut |c| self.rename(c, whole)),
        }
    }
}

/// Whether `body` hands `p` to a call or reads `step`, the first of a path, off
/// it.
pub(super) fn may_hold(p: &str, step: &str, body: &[Stmt]) -> bool {
    fn uses(p: &str, step: &str, e: &Expr) -> bool {
        let named = |x: &Expr| matches!(x, Expr::Ident(n, _, _) if n == p);
        let here = match e {
            Expr::Index { base, .. } => step == ELEMENT && named(base),
            Expr::Field { base, name, .. } => step == name && named(base),
            Expr::App { head, args, .. } => {
                args.iter().any(named)
                    && match head.as_ref() {
                        Expr::Ident(g, _, _) => {
                            crate::ast::getter_field(g).is_none_or(|f| f == step)
                        }
                        _ => true,
                    }
            }
            _ => false,
        };
        here || crate::any_child(e, |c| uses(p, step, c))
    }
    body.iter().any(|stmt| uses(p, step, stmt.expr()))
}

/// Whether two keys are written the same: a name, a literal, a field, or
/// arithmetic over them.
pub(super) fn same_key(a: &Expr, b: &Expr) -> bool {
    match (a, b) {
        (Expr::Ident(a, _, _), Expr::Ident(b, _, _)) => a == b,
        (Expr::Int(a, _), Expr::Int(b, _)) => a == b,
        (Expr::Str(a, _), Expr::Str(b, _)) => match (a.as_slice(), b.as_slice()) {
            ([TemplatePart::Lit(a)], [TemplatePart::Lit(b)]) => a == b,
            _ => false,
        },
        (Expr::BinOp { op, lhs, rhs, .. }, Expr::BinOp { op: other, lhs: l, rhs: r, .. }) => {
            op == other && same_key(lhs, l) && same_key(rhs, r)
        }
        _ => match (field_read(a), field_read(b)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        },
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
