//! One name for each binding (#2604).
//!
//! A body may bind a name it has already bound, a parameter's included, and
//! each version is read until the next (`check/shadow.rs` asks only that it is
//! read). The analyses behind the emitter compare names: `beat` takes a
//! self-tail-call's `s` for the parameter `s`, and follows a local through a
//! map with one binding for each name. A loop that rebuilt `s` was therefore
//! compiled as one that hands `s` on, and the rewind freed what it had built.
//!
//! The interpreter writes in place where the linearity analysis says it may,
//! and that analysis followed names too: `p = q` over a parameter `p` made a
//! write to `p` a write to `q`.
//!
//! So a binder that covers a name still in scope is renamed before anything
//! reads the program, together with every read of it. Two lambdas side by side
//! may keep a name each: neither is in the other's scope.

use crate::ast::{Expr, FnDecl, Pattern, Program, Stmt};
use crate::name::Name;

/// Whether any declaration binds a name over one still in scope, so a caller
/// lending its program copies it only when there is something to rename.
pub fn covers(program: &Program) -> bool {
    program.fns.iter().any(covered)
}

/// What `ask` answers over `program` with its names parted, for an analysis
/// that answers places in the source and so may read a renamed copy.
pub fn over_parted<T>(program: &Program, ask: impl FnOnce(&Program) -> T) -> T {
    if !covers(program) {
        return ask(program);
    }
    let mut own = program.clone();
    part(&mut own);
    ask(&own)
}

/// Renames each binder that covers a name in scope, and the reads of it.
pub fn part(program: &mut Program) {
    for decl in program.fns.iter_mut() {
        if covered(decl) {
            part_decl(decl);
        }
    }
}

fn covered(decl: &FnDecl) -> bool {
    let mut scope = Vec::new();
    let mut found = false;
    for p in &decl.params {
        p.each_name(&mut |n| find(n, &mut scope, &mut found));
    }
    find_in_body(&decl.body, &mut scope, &mut found);
    found
}

fn find<'a>(name: &'a str, scope: &mut Vec<&'a str>, found: &mut bool) {
    if name != "_" {
        *found = *found || scope.contains(&name);
        scope.push(name);
    }
}

fn find_in_body<'a>(body: &'a [Stmt], scope: &mut Vec<&'a str>, found: &mut bool) {
    for st in body {
        match st {
            Stmt::Bind { pattern, expr } => {
                find_in(expr, scope, found);
                pattern.each_name(&mut |n| find(n, scope, found));
            }
            Stmt::Expr(e) => find_in(e, scope, found),
        }
    }
}

fn find_in<'a>(e: &'a Expr, scope: &mut Vec<&'a str>, found: &mut bool) {
    if *found {
        return;
    }
    let outer = scope.len();
    match e {
        Expr::Lambda { params, body, .. } => {
            params.iter().for_each(|(n, _)| find(n, scope, found));
            find_in(body, scope, found);
        }
        Expr::Block(body, _) => find_in_body(body, scope, found),
        Expr::Guard { cond, early, rest, .. } => {
            find_in(cond, scope, found);
            find_in(early, scope, found);
            find_in_body(rest, scope, found);
        }
        _ => crate::for_each_child(e, |c| find_in(c, scope, found)),
    }
    scope.truncate(outer);
}

/// The names in scope, innermost last, each with the name its binding now has.
struct Scope {
    names: Vec<(Name, Name)>,
    made: usize,
}

impl Scope {
    /// Binds `name`, and answers what to call it. A source name begins with a
    /// lowercase letter or `_`, so no program can spell the ones made here.
    fn bind(&mut self, name: &str) -> Name {
        let plain = Name::new(name);
        let called = match name != "_" && self.names.iter().any(|(n, _)| n.as_str() == name) {
            true => {
                self.made += 1;
                Name::new(&format!("V{}_{name}", self.made))
            }
            false => plain.clone(),
        };
        self.names.push((plain, called.clone()));
        called
    }

    fn bind_pattern(&mut self, pattern: &mut Pattern) {
        match pattern {
            Pattern::Var(n, _) => *n = self.bind(n.as_str()),
            Pattern::Annotated { name, .. } => *name = self.bind(name.as_str()),
            Pattern::Ctor { fields, whole, .. } => {
                fields.iter_mut().for_each(|f| self.bind_pattern(f));
                if let Some(w) = whole {
                    w.0 = self.bind(w.0.as_str());
                }
            }
            Pattern::Keyed { entries, .. } => {
                for e in entries {
                    e.bind_name = self.bind(&e.bind_name).to_string();
                }
            }
            Pattern::IntLit(..)
            | Pattern::StrLit(..)
            | Pattern::Nullary(..)
            | Pattern::Wildcard(..) => {}
        }
    }

    fn body(&mut self, body: &mut [Stmt]) {
        for st in body {
            match st {
                Stmt::Bind { pattern, expr } => {
                    self.expr(expr);
                    self.bind_pattern(pattern);
                }
                Stmt::Expr(e) => self.expr(e),
            }
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        let outer = self.names.len();
        match e {
            Expr::Ident(n, _, _) => {
                if let Some((_, called)) = self.names.iter().rev().find(|(plain, _)| plain == n) {
                    *n = called.clone();
                }
            }
            Expr::Lambda { params, body, .. } => {
                for (n, _) in params {
                    *n = self.bind(n).to_string();
                }
                self.expr(body);
            }
            Expr::Block(body, _) => self.body(body),
            Expr::Guard { cond, early, rest, .. } => {
                self.expr(cond);
                self.expr(early);
                self.body(rest);
            }
            _ => crate::for_each_child_mut(e, &mut |c| self.expr(c)),
        }
        self.names.truncate(outer);
    }
}

fn part_decl(decl: &mut FnDecl) {
    let mut scope = Scope { names: Vec::new(), made: 0 };
    for p in decl.params.iter_mut() {
        scope.bind_pattern(p);
    }
    scope.body(&mut decl.body);
}
