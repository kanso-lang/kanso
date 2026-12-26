//! Whether a line may run something its function was handed.
//!
//! A module is checked before anybody has imported it, so a line that calls a
//! function out of a table a caller passes in does no IO yet, and may do some
//! once there is a caller. Such a line is not one nobody reads. This is asked
//! only of a line that is about to be refused.

use crate::ast::{Expr, FnDecl, Pattern, Stmt};
use crate::hash::Map;

/// The names whose values came in from outside the function.
pub(super) type Held = Vec<String>;

pub(super) struct Reach<'a> {
    groups: Map<&'a str, Vec<&'a FnDecl>>,
    /// Whether a function may call what its argument at a place holds. One
    /// still being asked about answers no, since a way back to it is no way
    /// out of it.
    calls: Map<(String, usize, usize), bool>,
}

impl<'a> Reach<'a> {
    pub(super) fn of(fns: &'a [FnDecl]) -> Reach<'a> {
        let mut groups: Map<&str, Vec<&FnDecl>> = Map::default();
        for f in fns {
            groups.entry(f.name.as_str()).or_default().push(f);
        }
        Reach { groups, calls: Map::default() }
    }

    /// Whether a line may run something one of `held` holds.
    pub(super) fn line(&mut self, e: &Expr, held: &mut Held) -> bool {
        let found = self.runs(e, held);
        if found {
            // a no met on the way to a yes may have been one still being asked
            self.calls.clear();
        }
        found
    }

    fn runs(&mut self, e: &Expr, held: &mut Held) -> bool {
        match e {
            Expr::Block(stmts, _) => return self.lines(stmts, held),
            Expr::Guard { cond, early, rest, .. } => {
                return self.runs(cond, held) || self.runs(early, held) || self.lines(rest, held);
            }
            Expr::App { head, args, .. } if self.called(head, args, held) => return true,
            _ => {}
        }
        crate::any_child(e, |child| self.runs(child, held))
    }

    fn lines(&mut self, stmts: &[Stmt], held: &mut Held) -> bool {
        let floor = held.len();
        let found = stmts.iter().any(|s| {
            let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = s;
            if self.runs(expr, held) {
                return true;
            }
            if let (Stmt::Bind { pattern, .. }, true) = (s, touches(expr, held)) {
                names(pattern, held);
            }
            false
        });
        held.truncate(floor);
        found
    }

    fn called(&mut self, head: &Expr, args: &[Expr], held: &mut Held) -> bool {
        let name = match head {
            Expr::Ident(name, ..) => crate::ast::spoken(name.as_str()).into_owned(),
            // a bound answer, whose name may hold what the answer does
            Expr::Lambda { params, body, .. } => {
                let floor = held.len();
                if args.iter().any(|a| touches(a, held)) {
                    held.extend(params.iter().map(|(name, _)| name.clone()));
                }
                let found = self.runs(body, held);
                held.truncate(floor);
                return found;
            }
            Expr::Partial(..) => return false,
            computed => return touches(computed, held),
        };
        if held.contains(&name) {
            return true;
        }
        (0..args.len()).any(|k| touches(&args[k], held) && self.calls_its(&name, args.len(), k))
    }

    fn calls_its(&mut self, name: &str, arity: usize, k: usize) -> bool {
        let asked = (name.to_string(), arity, k);
        if let Some(&known) = self.calls.get(&asked) {
            return known;
        }
        self.calls.insert(asked.clone(), false);
        let group = self.groups.get(name).cloned().unwrap_or_default();
        // what a constant of the name holds is somebody's function
        let counts = group.iter().map(|f| f.params.len());
        let found = super::called_through(counts, arity, false)
            || group.iter().filter(|f| f.params.len() == arity).any(|f| {
                let mut held = Held::new();
                names(&f.params[k], &mut held);
                self.lines(&f.body, &mut held)
            });
        self.calls.insert(asked, found);
        found
    }
}

/// Whether an expression reads a held name. What it makes of it may hold what
/// the name does.
fn touches(e: &Expr, held: &Held) -> bool {
    match e {
        Expr::Ident(name, ..) | Expr::Partial(name, _) => held.iter().any(|h| h == name.as_str()),
        _ => crate::any_child(e, |child| touches(child, held)),
    }
}

fn names(p: &Pattern, held: &mut Held) {
    match p {
        Pattern::Var(name, _) => held.push(name.as_str().to_string()),
        Pattern::Annotated { name, .. } => held.push(name.as_str().to_string()),
        Pattern::Ctor { fields, whole, .. } => {
            held.extend(whole.iter().map(|w| w.0.as_str().to_string()));
            fields.iter().for_each(|f| names(f, held));
        }
        Pattern::Keyed { entries, .. } => {
            held.extend(entries.iter().map(|e| e.bind_name.as_str().to_string()));
        }
        _ => {}
    }
}
