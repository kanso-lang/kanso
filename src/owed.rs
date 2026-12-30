//! What each parameter has to be for a call to be worth making (#2633).
//!
//! `fn left n = 4 - n` stops the run on a string, whoever hands it one. What a
//! parameter holds is joined over every call, so one caller with a number
//! hides another with a string. This reads the bodies instead: a parameter
//! owes what an operator or a builtin takes of it on every path through its
//! arm, and what a function it is handed on to takes of it there. Inference
//! holds each call to that (`infer::note_owed`).
//!
//! A body runs all it says, in order. An `if` runs one of its branches, a
//! guard one of its two, a lambda and a continuation run when somebody calls
//! them, and a binding `demand` calls lazy may never run. So what two branches
//! owe is joined, and what the last three hold is left out.

use crate::ast::{Expr, FnDecl, Pattern, Program, Stmt};
use crate::infer::{Set, ANY_INT, BOOL, FLOAT, LIST, NONE, STR, TOP};

pub const NUMBER: Set = ANY_INT | FLOAT;

/// The kinds that name themselves in a type or a literal.
const PLAIN: Set = NUMBER | STR | BOOL;

/// What one parameter owes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Owed {
    /// The kinds that get past everything the body does with it.
    pub takes: Set,
    /// The parameters it is ordered beside, a bit each. Two numbers have an
    /// order and two strings have, and a number beside a string has none.
    pub beside: u64,
}

const FREE: Owed = Owed { takes: TOP, beside: 0 };

/// What a group is taken to let through until it has been read. A function that
/// does nothing but call itself stays here, and answers nothing either.
const NOTHING: Owed = Owed { takes: 0, beside: !0 };

/// What an operator takes of an operand when the program gives it no arms.
pub fn operand(op: &str) -> Set {
    match op {
        "==" | "!=" => TOP,
        "&" | "|" | "^" => ANY_INT,
        "<" | "<=" | ">" | ">=" => NUMBER | STR,
        _ => NUMBER,
    }
}

pub fn orders(op: &str) -> bool {
    matches!(op, "<" | "<=" | ">" | ">=")
}

/// The kinds a pattern takes. A record's place in a union or under a parent is
/// left to the checks that read types, so every kind that has no name of its
/// own is let through.
fn pattern_takes(pattern: &Pattern, declared: &dyn Fn(&str) -> Set) -> Set {
    match pattern {
        Pattern::IntLit(..) => ANY_INT,
        Pattern::StrLit(..) => STR,
        Pattern::Nullary(name, _) if name == "none" => NONE,
        Pattern::Nullary(name, _) if name == "true" || name == "false" => BOOL,
        Pattern::Annotated { ty, .. } => match ty.as_str() {
            "int" => ANY_INT,
            "float64" => FLOAT,
            "string" => STR,
            "bool" => BOOL,
            ty if ty.ends_with("[]") => LIST,
            ty => declared(ty) & PLAIN | TOP & !PLAIN,
        },
        _ => TOP,
    }
}

/// The program's dispatch groups, as inference has them.
pub struct Arms<'a, 'r> {
    pub program: &'a Program,
    pub groups: &'r crate::hash::Map<(&'a str, usize), (u32, u32, u32)>,
    pub members: &'r [usize],
    pub demand: &'r crate::demand::DemandInfo<'a>,
    /// What a declared type takes of the plain kinds.
    pub declared: &'r dyn Fn(&str) -> Set,
}

/// An unconditional call `f ... x ...` inside a function body where `f` is
/// parameter `fn_pos`, `x` is parameter `arg_pos`, and `x` is passed at
/// `callee_pos` of `f`.
pub type ParamCall = (u8, u8, u8);

/// What every group's parameters owe, plus any unconditional calls through a
/// callback parameter with another parameter as an argument.
pub struct OwedInfo {
    pub owed: Vec<Owed>,
    pub param_calls: crate::hash::Map<u32, Vec<ParamCall>>,
}

/// What every parameter of every group owes, by the group's row, which is the
/// third number `groups` holds for it.
///
/// A group is read again only when one it hands a parameter to has moved since
/// it was read. The first reads go in the program's order, where a library
/// stands ahead of what imports it, so most callers find their answer there.
pub fn owed(arms: &Arms<'_, '_>, rows: usize) -> OwedInfo {
    let Some(any) = arms.program.fns.first() else {
        return OwedInfo { owed: Vec::new(), param_calls: Default::default() };
    };
    let mut order: Vec<Group> = arms.groups.values().copied().collect();
    order.sort_unstable_by_key(|&(start, ..)| arms.members[start as usize]);
    let mut walk = Walk {
        arms,
        owed: vec![NOTHING; rows],
        moved: vec![0; rows],
        reads: 0,
        decl: any,
        held: Vec::new(),
        base: 0,
        gone: 0,
        hands_to: Vec::new(),
        calls: Vec::new(),
        param_calls: Default::default(),
    };
    let mut callers: Vec<(Group, u32, Vec<u32>)> = Vec::new();
    for group in order {
        walk.group(group);
        if !walk.hands_to.is_empty() {
            callers.push((group, walk.reads, std::mem::take(&mut walk.hands_to)));
        }
    }
    loop {
        let mut again = false;
        for (group, read, to) in &mut callers {
            if to.iter().any(|&row| walk.moved[row as usize] > *read) {
                walk.group(*group);
                *read = walk.reads;
                walk.hands_to.clear();
                again = true;
            }
        }
        if !again {
            return OwedInfo { owed: walk.owed, param_calls: walk.param_calls };
        }
    }
}

/// Where a group's arms start and end in `Arms::members`, and its row.
type Group = (u32, u32, u32);

struct Walk<'a, 'r, 's> {
    arms: &'s Arms<'a, 'r>,
    owed: Vec<Owed>,
    /// The read in which what a group owes last moved, by its row.
    moved: Vec<u32>,
    /// How many groups have been read, a group read twice counted twice.
    reads: u32,
    /// The arm being read.
    decl: &'a FnDecl,
    /// What it owes so far, one entry to a parameter from `base` on. A branch
    /// has entries of its own above them until it is joined with the other.
    held: Vec<Owed>,
    base: usize,
    /// The parameters whose names the body has bound again, a bit each.
    gone: u64,
    /// The rows of the groups it hands a parameter to.
    hands_to: Vec<u32>,
    /// Unconditional callback parameter calls seen on the current arm/branch.
    calls: Vec<ParamCall>,
    /// Unconditional callback parameter calls shared by every arm of a group.
    param_calls: crate::hash::Map<u32, Vec<ParamCall>>,
}

impl<'a> Walk<'a, '_, '_> {
    fn group(&mut self, (start, end, row): Group) {
        let (program, row) = (self.arms.program, row as usize);
        let members = &self.arms.members[start as usize..end as usize];
        let arity = program.fns[members[0]].params.len();
        self.reads += 1;
        if arity == 0 {
            return;
        }
        let mut joined = [NOTHING; 64];
        let joined = &mut joined[..arity.min(64)];
        let mut group_calls: Option<Vec<ParamCall>> = None;
        for &i in members {
            self.decl = &program.fns[i];
            self.held.clear();
            self.held.resize(arity, FREE);
            self.base = 0;
            self.gone = 0;
            self.calls.clear();
            // a body with no bare parameter in it owes what its patterns say
            if self.decl.params.iter().any(|p| matches!(p, Pattern::Var(..))) {
                self.body(&self.decl.body, true);
            }
            for ((all, held), param) in joined.iter_mut().zip(&self.held).zip(&self.decl.params) {
                all.takes |= held.takes & pattern_takes(param, self.arms.declared);
                all.beside &= held.beside;
            }
            group_calls = match group_calls {
                None => Some(std::mem::take(&mut self.calls)),
                Some(mut prev) => {
                    prev.retain(|c| self.calls.contains(c));
                    Some(prev)
                }
            };
        }
        if let Some(calls) = group_calls.filter(|c| !c.is_empty()) {
            self.param_calls.insert(row as u32, calls);
        }
        if self.owed[row..row + joined.len()] != *joined {
            self.owed[row..row + joined.len()].copy_from_slice(joined);
            self.moved[row] = self.reads;
        }
        self.owed[row + joined.len()..row + arity].fill(FREE);
    }

    fn body(&mut self, stmts: &[Stmt], top: bool) {
        let decl = self.decl;
        for (i, stmt) in stmts.iter().enumerate() {
            match stmt {
                Stmt::Expr(e) => self.value(e),
                Stmt::Bind { pattern, expr } => {
                    if !(top && self.arms.demand.is_lazy_bind(&decl.name, decl.params.len(), i)) {
                        self.value(expr);
                    }
                    pattern.each_name(&mut |name| {
                        self.gone |= position(decl, name).map_or(0, |at| 1 << at);
                    });
                }
            }
        }
    }

    /// An expression the body runs whenever it gets this far.
    fn value(&mut self, e: &Expr) {
        match e {
            Expr::Lambda { .. } => {}
            Expr::Block(stmts, _) => self.body(stmts, false),
            Expr::Guard { cond, early, rest, .. } => {
                self.value(cond);
                self.either(|walk| walk.value(early), |walk| walk.body(rest, false));
            }
            Expr::App { head, args, .. } => self.call(head, args),
            Expr::BinOp { op, lhs, rhs, .. } => {
                self.value(lhs);
                self.value(rhs);
                self.operands(op, lhs, rhs);
            }
            _ => crate::for_each_child(e, |c| self.value(c)),
        }
    }

    /// One of two runs, so what both owe is owed.
    fn either(&mut self, first: impl FnOnce(&mut Self), second: impl FnOnce(&mut Self)) {
        let (outer, arity) = (self.base, self.decl.params.len());
        let (one, two) = (self.held.len(), self.held.len() + arity);
        let saved_calls = std::mem::take(&mut self.calls);
        self.held.resize(two, FREE);
        self.base = one;
        first(self);
        let first_calls = std::mem::take(&mut self.calls);
        self.held.resize(two + arity, FREE);
        self.base = two;
        second(self);
        let second_calls = std::mem::take(&mut self.calls);
        self.base = outer;
        for i in 0..arity {
            let (a, b) = (self.held[one + i], self.held[two + i]);
            let held = &mut self.held[outer + i];
            held.takes &= a.takes | b.takes;
            held.beside |= a.beside & b.beside;
        }
        self.held.truncate(one);
        self.calls = saved_calls;
        for c in first_calls {
            if second_calls.contains(&c) && !self.calls.contains(&c) {
                self.calls.push(c);
            }
        }
    }

    fn call(&mut self, head: &Expr, args: &[Expr]) {
        let name = match head {
            Expr::Ident(name, ..) => name.as_str(),
            _ => {
                self.value(head);
                args.iter().for_each(|a| self.value(a));
                return;
            }
        };
        if let ("if", [cond, yes, no]) = (name, args) {
            self.value(cond);
            self.either(|walk| walk.value(yes), |walk| walk.value(no));
            return;
        }
        args.iter().for_each(|a| self.value(a));
        // A call through one of this declaration's own parameters: record
        // any other parameter handed straight to it so callers can hold
        // that argument to whatever the callback owes.
        if let Some(fn_held) = self.named(head) {
            let fn_pos = (fn_held - self.base) as u8;
            for (callee_pos, arg) in args.iter().enumerate().take(64) {
                if let Some(arg_held) = self.named(arg) {
                    let entry = (fn_pos, callee_pos as u8, (arg_held - self.base) as u8);
                    if !self.calls.contains(&entry) {
                        self.calls.push(entry);
                    }
                }
            }
            return;
        }
        let Some(&(.., row)) = self.arms.groups.get(&(name, args.len())) else {
            for (at, arg) in args.iter().enumerate() {
                let Some(held) = self.named(arg) else { continue };
                if let Some(takes) = crate::infer::builtin_takes(name, at) {
                    let ints = if takes & ANY_INT != 0 { ANY_INT } else { 0 };
                    self.held[held].takes &= takes | ints;
                }
            }
            return;
        };
        for (at, arg) in args.iter().enumerate().take(64) {
            // one that owes nothing stays so, and there is nothing to wait for
            if self.owed[row as usize + at] == FREE {
                continue;
            }
            let Some(held) = self.named(arg).filter(|_| !self.binds(name)) else { continue };
            if !self.hands_to.contains(&row) {
                self.hands_to.push(row);
            }
            let owed = self.owed[row as usize + at];
            self.held[held].takes &= owed.takes;
            for (other, arg) in args.iter().enumerate().take(64) {
                if owed.beside >> other & 1 == 1 && other != at {
                    self.ordered(held, arg);
                }
            }
        }
    }

    fn operands(&mut self, op: &str, lhs: &Expr, rhs: &Expr) {
        // a program's own arm may take what the operator alone does not
        if self.arms.groups.contains_key(&(op, 2)) {
            return;
        }
        for (one, other) in [(lhs, rhs), (rhs, lhs)] {
            let Some(held) = self.named(one) else { continue };
            self.held[held].takes &= operand(op);
            if orders(op) {
                self.ordered(held, other);
            }
        }
    }

    /// Holds a parameter to a kind that has an order beside `other`.
    fn ordered(&mut self, held: usize, other: &Expr) {
        match other {
            Expr::Int(..) | Expr::Float(..) => self.held[held].takes &= NUMBER,
            Expr::Str(..) => self.held[held].takes &= STR,
            _ => {
                let beside = self.named(other).map_or(0, |at| 1 << (at - self.base));
                self.held[held].beside |= beside;
            }
        }
    }

    /// Whether a call to `name` is a call to a parameter.
    fn binds(&self, name: &str) -> bool {
        let mut binds = false;
        let mut held = |n: &str| binds |= n == name;
        self.decl.params.iter().for_each(|p| p.each_name(&mut held));
        binds
    }

    /// Where the parameter `e` names is held, when `e` is one and still means
    /// what the call handed over.
    fn named(&self, e: &Expr) -> Option<usize> {
        let Expr::Ident(name, ..) = e else { return None };
        let at = position(self.decl, name.as_str())?;
        (self.gone >> at & 1 == 0).then_some(self.base + at)
    }
}

/// Which bare parameter a declaration spells `name`, among its first
/// sixty-four. One with a type is held to that type by its pattern.
fn position(decl: &FnDecl, name: &str) -> Option<usize> {
    decl.params.iter().take(64).position(|p| match p {
        Pattern::Var(n, _) => n.as_str() == name,
        _ => false,
    })
}

/// What each parameter of a lambda owes on every path through its body.
pub fn lambda_owed(
    groups: &crate::hash::Map<(&str, usize), (u32, u32, u32)>,
    owed: &[Owed],
    params: &[(String, crate::diag::Span)],
    body: &Expr,
) -> Vec<Owed> {
    let arity = params.len();
    if arity == 0 {
        return Vec::new();
    }
    struct LWalk<'a, 'r> {
        groups: &'r crate::hash::Map<(&'a str, usize), (u32, u32, u32)>,
        owed: &'r [Owed],
        params: &'a [(String, crate::diag::Span)],
        held: Vec<Owed>,
        base: usize,
        gone: u64,
    }
    impl<'a> LWalk<'a, '_> {
        fn named(&self, e: &Expr) -> Option<usize> {
            let Expr::Ident(name, ..) = e else { return None };
            let at = self.params.iter().take(64).position(|(n, _)| n.as_str() == name.as_str())?;
            (self.gone >> at & 1 == 0).then_some(self.base + at)
        }
        fn ordered(&mut self, held: usize, other: &Expr) {
            match other {
                Expr::Int(..) | Expr::Float(..) => self.held[held].takes &= NUMBER,
                Expr::Str(..) => self.held[held].takes &= STR,
                _ => {
                    let beside = self.named(other).map_or(0, |at| 1 << (at - self.base));
                    self.held[held].beside |= beside;
                }
            }
        }
        fn either(&mut self, first: impl FnOnce(&mut Self), second: impl FnOnce(&mut Self)) {
            let (outer, arity) = (self.base, self.params.len());
            let (one, two) = (self.held.len(), self.held.len() + arity);
            self.held.resize(two, FREE);
            self.base = one;
            first(self);
            self.held.resize(two + arity, FREE);
            self.base = two;
            second(self);
            self.base = outer;
            for i in 0..arity {
                let (a, b) = (self.held[one + i], self.held[two + i]);
                let held = &mut self.held[outer + i];
                held.takes &= a.takes | b.takes;
                held.beside |= a.beside & b.beside;
            }
            self.held.truncate(one);
        }
        fn stmts(&mut self, stmts: &[Stmt]) {
            let saved = self.gone;
            for stmt in stmts {
                match stmt {
                    Stmt::Expr(e) => self.value(e),
                    Stmt::Bind { pattern, expr } => {
                        self.value(expr);
                        pattern.each_name(&mut |name| {
                            if let Some(at) =
                                self.params.iter().take(64).position(|(n, _)| n.as_str() == name)
                            {
                                self.gone |= 1 << at;
                            }
                        });
                    }
                }
            }
            self.gone = saved;
        }
        fn value(&mut self, e: &Expr) {
            match e {
                Expr::Lambda { .. } => {}
                Expr::Block(stmts, _) => self.stmts(stmts),
                Expr::Guard { cond, early, rest, .. } => {
                    self.value(cond);
                    self.either(|w| w.value(early), |w| w.stmts(rest));
                }
                Expr::BinOp { op, lhs, rhs, .. } => {
                    self.value(lhs);
                    self.value(rhs);
                    if self.groups.contains_key(&(*op, 2)) {
                        return;
                    }
                    for (one, other) in [(lhs, rhs), (rhs, lhs)] {
                        let Some(held) = self.named(one) else { continue };
                        self.held[held].takes &= operand(op);
                        if orders(op) {
                            self.ordered(held, other);
                        }
                    }
                }
                Expr::App { head, args, .. } => {
                    let name = match head.as_ref() {
                        Expr::Ident(name, ..) => name.as_str(),
                        _ => {
                            self.value(head);
                            args.iter().for_each(|a| self.value(a));
                            return;
                        }
                    };
                    if let ("if", [cond, yes, no]) = (name, args.as_slice()) {
                        self.value(cond);
                        self.either(|w| w.value(yes), |w| w.value(no));
                        return;
                    }
                    args.iter().for_each(|a| self.value(a));
                    if self.named(head).is_some() {
                        return;
                    }
                    let Some(&(.., row)) = self.groups.get(&(name, args.len())) else {
                        for (at, arg) in args.iter().enumerate() {
                            let Some(held) = self.named(arg) else { continue };
                            if let Some(takes) = crate::infer::builtin_takes(name, at) {
                                let ints = if takes & ANY_INT != 0 { ANY_INT } else { 0 };
                                self.held[held].takes &= takes | ints;
                            }
                        }
                        return;
                    };
                    for (at, arg) in args.iter().enumerate().take(64) {
                        let owed = self.owed[row as usize + at];
                        if owed == FREE {
                            continue;
                        }
                        let Some(held) = self.named(arg) else { continue };
                        self.held[held].takes &= owed.takes;
                        for (other, arg) in args.iter().enumerate().take(64) {
                            if owed.beside >> other & 1 == 1 && other != at {
                                self.ordered(held, arg);
                            }
                        }
                    }
                }
                _ => crate::for_each_child(e, |c| self.value(c)),
            }
        }
    }
    let mut walk = LWalk { groups, owed, params, held: vec![FREE; arity], base: 0, gone: 0 };
    walk.value(body);
    walk.held
}
