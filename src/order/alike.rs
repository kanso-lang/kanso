//! Copies that came out the same are one.
//!
//! The pass learns that a value may act long before it knows whether anybody
//! calls it. A map of functions beside strings hands on strings that may act,
//! and every function one of them reaches is copied for it. Most of those
//! copies read exactly as the declaration they were taken from, since a body
//! that never calls the argument has no bind to write. Each one costs every
//! later pass a second reading, so they are folded back here.
//!
//! Two copies are the same when they read the same, their calls of other
//! copies included, and those may lead round in a circle. So every copy starts
//! out standing for its declaration, and is parted from it only where a body
//! differs under what is still believed.

use crate::ast::{Expr, FnDecl, Pattern, Stmt, TemplatePart};
use crate::hash::Map;
use crate::name::Name;

/// A copy: the name it was given, the group it is of, and its arms, each by
/// its place among the copies and that of the declaration it was taken from.
struct Copied {
    name: String,
    of: String,
    arms: Vec<(usize, usize)>,
}

/// Which copy, by place, each of them stands as. `None` is the declaration.
type Stands = Vec<Option<usize>>;

/// What has to hold for two bodies to be one: that the names in each pair
/// stand for the same function. `None` is two bodies that differ besides.
type Pairs<'a> = Option<Vec<(&'a Name, &'a Name)>>;

/// Takes out of `copies` each one that reads as its declaration or as an
/// earlier copy, and names that one wherever the other was named. `from` holds
/// the declaration each was taken from, and `written` says which of the
/// declarations the pass wrote.
pub fn fold(fns: &mut [FnDecl], copies: &mut Vec<FnDecl>, from: &[usize], written: &[bool]) {
    let mut copied: Vec<Copied> = Vec::new();
    let mut met: Map<&str, usize> = Map::default();
    for (i, (copy, &origin)) in copies.iter().zip(from).enumerate() {
        let k = *met.entry(copy.name.as_str()).or_insert_with(|| {
            let of = fns[origin].name.clone();
            copied.push(Copied { name: copy.name.clone(), of, arms: Vec::new() });
            copied.len() - 1
        });
        copied[k].arms.push((i, origin));
    }
    let stands = settled(fns, copies, &copied);
    let mut names: Map<&str, Name> = Map::default();
    let mut dropped = vec![false; copies.len()];
    for (k, c) in copied.iter().enumerate() {
        if stands[k] == Some(k) {
            continue;
        }
        let to = stands[k].map_or(c.of.as_str(), |j| copied[j].name.as_str());
        names.insert(c.name.as_str(), Name::new(to));
        c.arms.iter().for_each(|&(i, _)| dropped[i] = true);
    }
    if names.is_empty() {
        return;
    }
    let mut at = 0;
    copies.retain(|_| {
        at += 1;
        !dropped[at - 1]
    });
    let wrote = fns.iter_mut().zip(written).filter(|(_, wrote)| **wrote).map(|(f, _)| f);
    for decl in wrote.chain(copies) {
        for s in &mut decl.body {
            renamed(s.expr_mut(), &names);
        }
    }
}

fn renamed(e: &mut Expr, names: &Map<&str, Name>) {
    if let Expr::Ident(name, ..) | Expr::Partial(name, _) = e {
        if let Some(to) = names.get(name.as_str()) {
            *name = to.clone();
        }
    }
    crate::for_each_child_mut(e, &mut |child| renamed(child, names));
}

/// Parts the copies until every two that stand as one read the same.
fn settled(fns: &[FnDecl], copies: &[FnDecl], copied: &[Copied]) -> Stands {
    let at: Map<&str, usize> =
        copied.iter().enumerate().map(|(k, c)| (c.name.as_str(), k)).collect();
    let mut groups: Map<&str, Vec<usize>> = Map::default();
    for (k, c) in copied.iter().enumerate() {
        groups.entry(c.of.as_str()).or_default().push(k);
    }
    let same = |a: &Name, b: &Name, stands: &Stands| {
        a == b || stood_for(a, &at, copied, stands) == stood_for(b, &at, copied, stands)
    };
    let hold = |pairs: &Pairs, stands: &Stands| {
        pairs.as_ref().is_some_and(|p| p.iter().all(|(a, b)| same(a, b, stands)))
    };
    let of_declaration: Vec<Pairs> = copied
        .iter()
        .map(|c| pairs(c.arms.iter().map(|&(i, origin)| (&copies[i], &fns[origin]))))
        .collect();
    let mut stands: Stands = vec![None; copied.len()];
    loop {
        let mut next: Stands = Vec::with_capacity(copied.len());
        for (k, c) in copied.iter().enumerate() {
            let held = stands[k];
            if held.is_none() && hold(&of_declaration[k], &stands) {
                next.push(None);
                continue;
            }
            let reads_as = |j: usize| {
                let other = &copied[j].arms;
                next[j] == Some(j)
                    && stands[j] == held
                    && other.len() == c.arms.len()
                    && other.iter().zip(&c.arms).all(|(a, b)| a.1 == b.1)
                    && hold(
                        &pairs(
                            other.iter().zip(&c.arms).map(|(a, b)| (&copies[a.0], &copies[b.0])),
                        ),
                        &stands,
                    )
            };
            let mut earlier = groups[c.of.as_str()].iter().copied().take_while(|&j| j < k);
            next.push(Some(earlier.find(|&j| reads_as(j)).unwrap_or(k)));
        }
        if next == stands {
            return stands;
        }
        stands = next;
    }
}

/// The function a name stands for: a copy's is its declaration until the two
/// are parted.
fn stood_for<'n>(
    name: &'n Name,
    at: &Map<&str, usize>,
    copied: &'n [Copied],
    stands: &Stands,
) -> &'n str {
    match at.get(name.as_str()) {
        Some(&k) => stands[k].map_or(&copied[k].of, |j| &copied[j].name),
        None => name.as_str(),
    }
}

fn pairs<'a>(mut arms: impl Iterator<Item = (&'a FnDecl, &'a FnDecl)>) -> Pairs<'a> {
    let mut reading = Reading { pairs: Vec::new() };
    arms.all(|(a, b)| reading.stmts(&a.body, &b.body)).then_some(reading.pairs)
}

/// Two bodies read side by side, and the names that differ between them.
struct Reading<'a> {
    pairs: Vec<(&'a Name, &'a Name)>,
}

impl<'a> Reading<'a> {
    fn names(&mut self, a: &'a Name, b: &'a Name) -> bool {
        if a != b {
            self.pairs.push((a, b));
        }
        true
    }

    fn stmts(&mut self, a: &'a [Stmt], b: &'a [Stmt]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).all(|(a, b)| match (a, b) {
                (Stmt::Expr(a), Stmt::Expr(b)) => self.exprs(a, b),
                (Stmt::Bind { pattern: p, expr: a }, Stmt::Bind { pattern: q, expr: b }) => {
                    patterns(p, q) && self.exprs(a, b)
                }
                _ => false,
            })
    }

    fn all(&mut self, a: &'a [Expr], b: &'a [Expr]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| self.exprs(a, b))
    }

    fn exprs(&mut self, a: &'a Expr, b: &'a Expr) -> bool {
        match (a, b) {
            (Expr::Int(a, _), Expr::Int(b, _)) => a == b,
            (Expr::Float(a, _), Expr::Float(b, _)) => a.to_bits() == b.to_bits(),
            (Expr::Bytes(a, _), Expr::Bytes(b, _)) => a == b,
            (Expr::Ident(a, ..), Expr::Ident(b, ..)) => self.names(a, b),
            (Expr::Partial(a, _), Expr::Partial(b, _)) => self.names(a, b),
            (Expr::List(a, _), Expr::List(b, _)) => self.all(a, b),
            (Expr::Block(a, _), Expr::Block(b, _)) => self.stmts(a, b),
            (Expr::Str(a, _), Expr::Str(b, _)) => {
                a.len() == b.len()
                    && a.iter().zip(b).all(|(a, b)| match (a, b) {
                        (TemplatePart::Lit(a), TemplatePart::Lit(b)) => a == b,
                        (TemplatePart::Interp(a), TemplatePart::Interp(b)) => self.exprs(a, b),
                        _ => false,
                    })
            }
            (Expr::MapLit(a, _), Expr::MapLit(b, _)) => {
                a.len() == b.len()
                    && a.iter().zip(b).all(|((k, v), (l, w))| self.exprs(k, l) && self.exprs(v, w))
            }
            (
                Expr::App { piped: p, head: f, args: a, .. },
                Expr::App { piped: q, head: g, args: b, .. },
            ) => p == q && self.exprs(f, g) && self.all(a, b),
            (Expr::Field { base: a, name: n, .. }, Expr::Field { base: b, name: m, .. }) => {
                n == m && self.exprs(a, b)
            }
            (Expr::Index { base: a, index: i, .. }, Expr::Index { base: b, index: j, .. }) => {
                self.exprs(a, b) && self.exprs(i, j)
            }
            (Expr::Lambda { params: p, body: a, .. }, Expr::Lambda { params: q, body: b, .. }) => {
                p.len() == q.len()
                    && p.iter().zip(q).all(|((n, _), (m, _))| n == m)
                    && self.exprs(a, b)
            }
            (
                Expr::BinOp { op: o, lhs: a, rhs: b, .. },
                Expr::BinOp { op: p, lhs: c, rhs: d, .. },
            ) => o == p && self.exprs(a, c) && self.exprs(b, d),
            (Expr::Join { lhs: a, rhs: b, .. }, Expr::Join { lhs: c, rhs: d, .. })
            | (Expr::Seq { lhs: a, rhs: b, .. }, Expr::Seq { lhs: c, rhs: d, .. }) => {
                self.exprs(a, c) && self.exprs(b, d)
            }
            (Expr::Upcast { expr: a, ty: t, .. }, Expr::Upcast { expr: b, ty: u, .. }) => {
                t == u && self.exprs(a, b)
            }
            (
                Expr::Guard { cond: a, early: b, rest: c, .. },
                Expr::Guard { cond: d, early: e, rest: f, .. },
            ) => self.exprs(a, d) && self.exprs(b, e) && self.stmts(c, f),
            _ => false,
        }
    }
}

fn patterns(a: &Pattern, b: &Pattern) -> bool {
    match (a, b) {
        (Pattern::IntLit(a, _), Pattern::IntLit(b, _)) => a == b,
        (Pattern::StrLit(a, _), Pattern::StrLit(b, _)) => a == b,
        (Pattern::Nullary(a, _), Pattern::Nullary(b, _)) => a == b,
        (Pattern::Var(a, _), Pattern::Var(b, _)) => a == b,
        (Pattern::Wildcard(_), Pattern::Wildcard(_)) => true,
        (Pattern::Annotated { name: a, ty: t, .. }, Pattern::Annotated { name: b, ty: u, .. }) => {
            a == b && t == u
        }
        (
            Pattern::Ctor { ty: t, fields: a, whole: w },
            Pattern::Ctor { ty: u, fields: b, whole: x },
        ) => {
            t == u
                && w.as_ref().map(|w| &w.0) == x.as_ref().map(|x| &x.0)
                && a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| patterns(a, b))
        }
        (Pattern::Keyed { entries: a, .. }, Pattern::Keyed { entries: b, .. }) => {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| a.field == b.field && a.bind_name == b.bind_name)
        }
        _ => false,
    }
}
