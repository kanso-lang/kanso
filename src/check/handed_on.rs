//! Whether a function that takes an outcome by a bare name passes it to one
//! that has an arm for it.
//!
//! `none_exhaustive_at` asks a receiver for an arm. A receiver whose body does
//! nothing with the value but hand it to another function, or ask whether it
//! is one with `x != none`, has none to write: `fn called a req` over
//! `routed a req` leaves a none to `routed none _`. A
//! named outcome is read through such a call by `Refusals`; this answers the
//! same for a none and a zero divisor, and is asked only where a refusal is
//! about to be written, so a program that compiles never pays for it.

use super::for_each_param_name;
use crate::ast::{Expr, FnDecl, Pattern, Program, Stmt};

/// Whether each arm of `name` that a value nothing names would reach only
/// hands position `pos` on to calls that take it. `takes` says whether some
/// arm of a group names the outcome at a position.
pub(super) fn handed_on<'a>(
    program: &'a Program,
    name: &'a str,
    arity: usize,
    pos: usize,
    takes: &dyn Fn(&str, usize, usize) -> bool,
) -> bool {
    Way { program, takes, asked: Vec::new() }.through(name, arity, pos)
}

struct Way<'a, 't> {
    program: &'a Program,
    takes: &'t dyn Fn(&str, usize, usize) -> bool,
    /// The positions already asked about. One met again is a function that
    /// calls itself with the value, which does nothing else with it.
    asked: Vec<(&'a str, usize, usize)>,
}

impl<'a> Way<'a, '_> {
    fn through(&mut self, name: &'a str, arity: usize, pos: usize) -> bool {
        if (self.takes)(name, arity, pos) || self.asked.contains(&(name, arity, pos)) {
            return true;
        }
        self.asked.push((name, arity, pos));
        let mut arms = 0;
        for d in self.program.fns.iter().filter(|d| d.name == name && d.params.len() == arity) {
            match &d.params[pos] {
                Pattern::Var(held, _) => {
                    arms += 1;
                    if !self.only_handed(d, held) {
                        return false;
                    }
                }
                // a wildcard drops the value, unless the arm was picked for
                // what it names in another position
                Pattern::Wildcard(_) if !names_another(&d.params, pos) => return false,
                // `some` takes any value
                Pattern::Annotated { ty, .. } if ty == "some" => return false,
                _ => {}
            }
        }
        arms > 0
    }

    fn only_handed(&mut self, d: &'a FnDecl, held: &str) -> bool {
        let mut bound: Vec<&'a str> = Vec::new();
        d.params.iter().for_each(|p| for_each_param_name(p, &mut |name| bound.push(name)));
        self.body(&d.body, held, &mut bound)
    }

    fn body(&mut self, body: &'a [Stmt], held: &str, bound: &mut Vec<&'a str>) -> bool {
        body.iter().all(|stmt| match stmt {
            Stmt::Bind { pattern, expr } => {
                let fine = self.handed_in(expr, held, bound);
                for_each_param_name(pattern, &mut |name| bound.push(name));
                fine
            }
            Stmt::Expr(expr) => self.handed_in(expr, held, bound),
        })
    }

    /// Whether every place `held` stands in `e` is compared with something, or
    /// is an argument of a call that takes it. A function the body was handed
    /// says nothing about what it takes, and shares its name with a
    /// declaration by chance, so `bound` holds the names that are no
    /// declaration's.
    fn handed_in(&mut self, e: &'a Expr, held: &str, bound: &mut Vec<&'a str>) -> bool {
        let is_held = |e: &Expr| matches!(e, Expr::Ident(name, ..) if name == held);
        if is_held(e) {
            return false;
        }
        match e {
            Expr::App { head, args, .. } => {
                if let Expr::Ident(name, ..) = head.as_ref() {
                    let declared = !bound.contains(&name.as_str());
                    return args.iter().enumerate().all(|(pos, arg)| match is_held(arg) {
                        true => declared && self.through(name, args.len(), pos),
                        false => self.handed_in(arg, held, bound),
                    }) && name != held;
                }
            }
            // `x != none` answers true or false of any value, and of a none
            Expr::BinOp { op: "==" | "!=", lhs, rhs, .. } => {
                return [lhs, rhs]
                    .into_iter()
                    .all(|side| is_held(side) || self.handed_in(side, held, bound));
            }
            Expr::Lambda { params, .. } => bound.extend(params.iter().map(|(p, _)| p.as_str())),
            Expr::Block(body, _) => return self.body(body, held, bound),
            Expr::Guard { cond, early, rest, .. } => {
                return self.handed_in(cond, held, bound)
                    && self.handed_in(early, held, bound)
                    && self.body(rest, held, bound);
            }
            _ => {}
        }
        let mut fine = true;
        crate::for_each_child(e, |child| fine = fine && self.handed_in(child, held, bound));
        fine
    }
}

/// Whether an arm names something at a position other than `pos`.
fn names_another(params: &[Pattern], pos: usize) -> bool {
    let named = |p: &Pattern| !matches!(p, Pattern::Var(..) | Pattern::Wildcard(_));
    params.iter().enumerate().any(|(at, p)| at != pos && named(p))
}
