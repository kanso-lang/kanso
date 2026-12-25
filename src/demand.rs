//! Whole-program demand analysis for the lazy v1 fragment.
//!
//! The log's 2026-07-21 ruling, "ship the proven lazy fragment", pins the
//! surface: a binding is conditionally
//! demanded — and compiles to a thunk — when every use passes it,
//! unscrutinized, into a dispatch argument position where at least one arm
//! of the callee group discards that parameter. Dispatch is kanso's only
//! branch, so "some arm ignores it" is exactly "demand depends on which
//! arm wins." Every other binding stays strict: any misclassification here
//! errs toward strict, which is today's behavior.

use crate::ast::{Expr, Pattern, Program, Stmt, TemplatePart};
use crate::hash::{Map as HashMap, Set as HashSet};

pub struct DemandInfo<'a> {
    /// (owning fn name, owning fn arity, statement index) of each lazy bind.
    ///
    /// The names are borrowed from the program. Owning them meant a `String`
    /// per key while the votes were tallied — one per statement per
    /// declaration, for names the program was already holding — and another
    /// on every query, to build a key that was thrown away.
    lazy_binds: HashSet<(&'a str, usize, usize)>,
    /// The subset whose cell provably dies with its frame: every use targets
    /// a safe callee position, so the frame epilogue may release it (guarded
    /// by the returned-thunk alias check at runtime).
    releasable: HashSet<(&'a str, usize, usize)>,
}

impl<'a> DemandInfo<'a> {
    pub fn is_lazy_bind(&self, fn_name: &str, arity: usize, stmt_index: usize) -> bool {
        self.lazy_binds.contains(&(fn_name, arity, stmt_index))
    }

    pub fn is_releasable(&self, fn_name: &str, arity: usize, stmt_index: usize) -> bool {
        self.releasable.contains(&(fn_name, arity, stmt_index))
    }

    pub fn lazy_bind_count(&self) -> usize {
        self.lazy_binds.len()
    }
}

/// Whether an expression reads `name` anywhere inside it.
fn mentions(e: &Expr, name: &str) -> bool {
    matches!(e, Expr::Ident(id, _, _) | Expr::Partial(id, _) if id == name)
        || crate::any_child(e, |c| mentions(c, name))
}

/// Whether a callback written in `e` reads `name`. The callback is a value
/// the frame hands on, and it is called after the frame has returned.
fn captured(e: &Expr, name: &str) -> bool {
    match e {
        Expr::Lambda { body, .. } => mentions(body, name),
        _ => crate::any_child(e, |c| captured(c, name)),
    }
}

/// Occurrences of a bound parameter that cannot leak its cell past the
/// callee's frame: forced positions (operands, index bases and keys,
/// interpolations — codegen forces each when a thunk may arrive) and the
/// bare-result return. Anything else — stored into a literal, captured,
/// passed onward — may outlive the frame, so the position is unsafe. One
/// level deep by design: passing the parameter to another call is unsafe
/// even if that callee would qualify, erring sound.
fn param_stays_local(body: &[Stmt], name: &str, may_answer_it: bool) -> bool {
    fn operand_is(e: &Expr, name: &str) -> bool {
        matches!(e, Expr::Ident(id, _, _) if id == name)
    }
    fn expr_safe(e: &Expr, name: &str, is_result: bool) -> bool {
        match e {
            Expr::Guard { .. } => false,
            Expr::Ident(id, _, _) if id == name => is_result,
            Expr::Int(..)
            | Expr::Float(..)
            | Expr::Bytes(..)
            | Expr::Ident(..)
            | Expr::Partial(..) => true,
            Expr::BinOp { lhs, rhs, .. } => {
                (operand_is(lhs, name) || expr_safe(lhs, name, false))
                    && (operand_is(rhs, name) || expr_safe(rhs, name, false))
            }
            Expr::Index { base, index, .. } => {
                (operand_is(base, name) || expr_safe(base, name, false))
                    && (operand_is(index, name) || expr_safe(index, name, false))
            }
            Expr::Str(parts, _) => parts.iter().all(|p| match p {
                TemplatePart::Lit(_) => true,
                TemplatePart::Interp(inner) => {
                    operand_is(inner, name) || expr_safe(inner, name, false)
                }
            }),
            Expr::Block(stmts, _) => param_stays_local_at(stmts, name, is_result),
            Expr::App { head, args, .. } => {
                expr_safe(head, name, false) && args.iter().all(|a| expr_safe(a, name, false))
            }
            Expr::List(items, _) => items.iter().all(|a| expr_safe(a, name, false)),
            Expr::MapLit(entries, _) => {
                entries.iter().all(|(k, v)| expr_safe(k, name, false) && expr_safe(v, name, false))
            }
            Expr::Field { base, .. } => expr_safe(base, name, false),
            Expr::Upcast { expr, .. } => expr_safe(expr, name, false),
            Expr::Join { lhs: a, rhs: b, .. } => {
                expr_safe(a, name, false) && expr_safe(b, name, false)
            }
            // A callback is called after this frame has gone, so one that
            // reads the parameter holds its cell past the frame.
            Expr::Lambda { body, .. } => !mentions(body, name),
        }
    }
    fn param_stays_local_at(body: &[Stmt], name: &str, result_ok: bool) -> bool {
        let last = body.len().saturating_sub(1);
        body.iter().enumerate().all(|(i, stmt)| match stmt {
            Stmt::Bind { expr, .. } => expr_safe(expr, name, false),
            Stmt::Expr(expr) => expr_safe(expr, name, result_ok && i == last),
        })
    }
    param_stays_local_at(body, name, may_answer_it)
}

/// Whether some arm of the callee can answer the cell it was handed, unread.
/// Asked of a position `safe_position` passed, so the cell goes nowhere else.
fn hands_back(program: &Program, group: &str, arity: usize, position: usize) -> bool {
    program.fns.iter().any(|f| {
        f.name == group
            && f.params.len() == arity
            && matches!(&f.params[position],
                Pattern::Var(name, _) if !param_stays_local(&f.body, name, false))
    })
}

/// Where a call's answer goes, for a call that may answer the cell itself.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// The frame's own result, where the epilogue sees the cell leave and
    /// does not free it.
    Result,
    /// An operand, an interpolation, an index, the subject of `.>`: the
    /// value is read out of the cell and the cell is let go.
    Read,
    /// Anywhere else: a list, an argument, a name. The cell is kept there
    /// past anything the frame can see.
    Kept,
}

/// Whether the statements keep a cell that a call handed back. A function
/// with an arm that answers its parameter unread answers the cell, and a
/// frame that stores that answer has stored the cell.
fn keeps_what_is_handed_back(stmts: &[Stmt], name: &str, program: &Program, at: Place) -> bool {
    let last = stmts.len().saturating_sub(1);
    stmts.iter().enumerate().any(|(i, stmt)| match stmt {
        Stmt::Bind { expr, .. } => keeps_handed_back(expr, name, program, Place::Kept),
        Stmt::Expr(expr) => {
            let place = if i == last { at } else { Place::Kept };
            keeps_handed_back(expr, name, program, place)
        }
    })
}

fn keeps_handed_back(e: &Expr, name: &str, program: &Program, at: Place) -> bool {
    let go = |e: &Expr, at: Place| keeps_handed_back(e, name, program, at);
    match e {
        Expr::App { head, args, .. } => {
            let answers_it = match head.as_ref() {
                Expr::Ident(callee, _, _) => args.iter().enumerate().any(|(i, arg)| {
                    matches!(arg, Expr::Ident(id, _, _) if id == name)
                        && hands_back(program, callee, args.len(), i)
                }),
                _ => false,
            };
            (answers_it && at == Place::Kept)
                || go(head, Place::Kept)
                || args.iter().any(|arg| go(arg, Place::Kept))
        }
        Expr::BinOp { lhs, rhs, .. } => go(lhs, Place::Read) || go(rhs, Place::Read),
        Expr::Index { base, index, .. } => go(base, Place::Read) || go(index, Place::Read),
        Expr::Str(parts, _) => parts.iter().any(|part| match part {
            TemplatePart::Interp(inner) => go(inner, Place::Read),
            TemplatePart::Lit(_) => false,
        }),
        Expr::Join { lhs, rhs, .. } => go(lhs, Place::Read) || go(rhs, Place::Kept),
        Expr::Block(stmts, _) => keeps_what_is_handed_back(stmts, name, program, at),
        Expr::Guard { cond, early, rest, .. } => {
            go(cond, Place::Read)
                || go(early, at)
                || keeps_what_is_handed_back(rest, name, program, at)
        }
        _ => crate::any_child(e, |c| go(c, Place::Kept)),
    }
}

/// A callee position is safe when every arm either never binds the value
/// (wildcard or literal pattern — the dispatcher forces literals to compare)
/// or binds it and keeps it frame-local.
fn safe_position(program: &Program, group: &str, arity: usize, position: usize) -> bool {
    let mut any = false;
    for f in &program.fns {
        if f.name != group || f.params.len() != arity {
            continue;
        }
        any = true;
        match &f.params[position] {
            Pattern::Wildcard(_)
            | Pattern::IntLit(..)
            | Pattern::StrLit(..)
            | Pattern::Nullary(..) => {}
            Pattern::Var(name, _) => {
                if !param_stays_local(&f.body, name, true) {
                    return false;
                }
            }
            Pattern::Annotated { .. } | Pattern::Ctor { .. } | Pattern::Keyed { .. } => {
                return false;
            }
        }
    }
    any
}

/// The (group, arity, position) targets a binding's uses flow into. The
/// demand rule already guarantees every use is a direct argument; this
/// records where.
fn use_targets(expr: &Expr, name: &str, out: &mut Vec<(String, usize, usize)>) {
    match expr {
        Expr::Partial(..) => {}
        Expr::Guard { cond, early, rest, .. } => {
            use_targets(cond, name, out);
            use_targets(early, name, out);
            for st in rest.iter() {
                match st {
                    Stmt::Bind { expr, .. } | Stmt::Expr(expr) => use_targets(expr, name, out),
                }
            }
        }
        Expr::App { head, args, .. } => {
            if !matches!(head.as_ref(), Expr::Ident(..)) {
                use_targets(head, name, out);
            }
            for (i, arg) in args.iter().enumerate() {
                match arg {
                    Expr::Ident(id, _, _) if id == name => {
                        if let Expr::Ident(callee, _, _) = head.as_ref() {
                            out.push((callee.to_string(), args.len(), i));
                        }
                    }
                    _ => use_targets(arg, name, out),
                }
            }
        }
        Expr::Block(stmts, _) => {
            for stmt in stmts {
                match stmt {
                    Stmt::Bind { expr, .. } | Stmt::Expr(expr) => use_targets(expr, name, out),
                }
            }
        }
        Expr::MapLit(entries, _) => {
            for (k, v) in entries {
                use_targets(k, name, out);
                use_targets(v, name, out);
            }
        }
        Expr::Str(parts, _) => {
            for part in parts {
                if let TemplatePart::Interp(e) = part {
                    use_targets(e, name, out);
                }
            }
        }
        Expr::List(items, _) => {
            for item in items {
                use_targets(item, name, out);
            }
        }
        Expr::Field { base, .. } => use_targets(base, name, out),
        Expr::Upcast { expr, .. } => use_targets(expr, name, out),
        Expr::Index { base, index, .. } => {
            use_targets(base, name, out);
            use_targets(index, name, out);
        }
        Expr::Join { lhs: a, rhs: b, .. } => {
            use_targets(a, name, out);
            use_targets(b, name, out);
        }
        Expr::Lambda { body, .. } => use_targets(body, name, out),
        Expr::BinOp { lhs, rhs, .. } => {
            use_targets(lhs, name, out);
            use_targets(rhs, name, out);
        }
        Expr::Int(..) | Expr::Float(..) | Expr::Bytes(..) | Expr::Ident(..) => {}
    }
}

/// For each (group name, arity), which argument positions have at least one
/// arm that discards the parameter outright.
// A group none of whose arms discards anything has no entry, which reads the
// same as a row of `false` at the one place this is consulted. Building that
// row for every group was a zeroed allocation per group, 410 on lib/json.
fn discard_positions(program: &Program) -> HashMap<(&str, usize), Vec<bool>> {
    let mut positions: HashMap<(&str, usize), Vec<bool>> = HashMap::default();
    for f in &program.fns {
        for (i, param) in f.params.iter().enumerate() {
            if matches!(param, Pattern::Wildcard(_)) {
                positions
                    .entry((f.name.as_str(), f.params.len()))
                    .or_insert_with(|| vec![false; f.params.len()])[i] = true;
            }
        }
    }
    positions
}

#[derive(Default)]
struct Uses {
    /// Appearances as a direct argument at a discard-capable position.
    deferrable: usize,
    /// Any other appearance: scrutiny, arithmetic, interpolation, capture,
    /// or an argument position every arm binds.
    demanding: usize,
}

fn collect_uses(
    expr: &Expr,
    name: &str,
    discard: &HashMap<(&str, usize), Vec<bool>>,
    uses: &mut Uses,
) {
    match expr {
        Expr::Ident(id, _, _) | Expr::Partial(id, _) if id == name => uses.demanding += 1,
        Expr::Int(..) | Expr::Float(..) | Expr::Bytes(..) | Expr::Ident(..) | Expr::Partial(..) => {
        }
        Expr::Guard { cond, early, rest, .. } => {
            collect_uses(cond, name, discard, uses);
            collect_uses(early, name, discard, uses);
            for st in rest.iter() {
                match st {
                    Stmt::Bind { expr, .. } | Stmt::Expr(expr) => {
                        collect_uses(expr, name, discard, uses)
                    }
                }
            }
        }
        Expr::Block(stmts, _) => {
            for stmt in stmts {
                match stmt {
                    Stmt::Bind { expr, .. } | Stmt::Expr(expr) => {
                        collect_uses(expr, name, discard, uses)
                    }
                }
            }
        }
        Expr::App { head, args, .. } => {
            let discard_slots = match head.as_ref() {
                Expr::Ident(callee, _, _) => discard.get(&(callee.as_str(), args.len())),
                _ => None,
            };
            if !matches!(head.as_ref(), Expr::Ident(..)) {
                collect_uses(head, name, discard, uses);
            }
            for (i, arg) in args.iter().enumerate() {
                match arg {
                    Expr::Ident(id, _, _) if id == name => {
                        let deferrable =
                            discard_slots.is_some_and(|slots| slots.get(i).copied() == Some(true));
                        match deferrable {
                            true => uses.deferrable += 1,
                            false => uses.demanding += 1,
                        }
                    }
                    _ => collect_uses(arg, name, discard, uses),
                }
            }
        }
        Expr::MapLit(entries, _) => {
            for (k, v) in entries {
                collect_uses(k, name, discard, uses);
                collect_uses(v, name, discard, uses);
            }
        }
        Expr::Str(parts, _) => {
            for part in parts {
                if let TemplatePart::Interp(e) = part {
                    collect_uses(e, name, discard, uses);
                }
            }
        }
        Expr::List(items, _) => {
            for item in items {
                collect_uses(item, name, discard, uses);
            }
        }
        Expr::Field { base, .. } => collect_uses(base, name, discard, uses),
        Expr::Upcast { expr, .. } => collect_uses(expr, name, discard, uses),
        Expr::Index { base, index, .. } => {
            collect_uses(base, name, discard, uses);
            collect_uses(index, name, discard, uses);
        }
        Expr::Join { lhs: a, rhs: b, .. } => {
            collect_uses(a, name, discard, uses);
            collect_uses(b, name, discard, uses);
        }
        Expr::Lambda { body, .. } => collect_uses(body, name, discard, uses),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_uses(lhs, name, discard, uses);
            collect_uses(rhs, name, discard, uses);
        }
    }
}

/// The cost gate (demand x cost x slack): a thunk cell only pays for itself
/// when the deferred work is real. A user-function call can recurse
/// arbitrarily; a bare builtin chain (push, at, arithmetic) is cheaper than
/// the cell, so it compiles strict.
fn expensive(expr: &Expr, fns: &HashSet<&str>) -> bool {
    match expr {
        Expr::Partial(..) => false,
        Expr::Guard { cond, early, rest, .. } => {
            expensive(cond, fns)
                || expensive(early, fns)
                || rest.iter().any(|st| match st {
                    Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expensive(expr, fns),
                })
        }
        Expr::Block(stmts, _) => stmts.iter().any(|st| match st {
            Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expensive(expr, fns),
        }),
        Expr::App { head, args, .. } => {
            if let Expr::Ident(callee, _, _) = head.as_ref() {
                if fns.contains(callee.as_str()) {
                    return true;
                }
            }
            args.iter().any(|a| expensive(a, fns))
        }
        // A comparison's cost is its operands' shape, which no syntax shows:
        // two knots bisimulate, two lazy sequences may never end. Treating
        // it as expensive keeps an undemanded verdict a cell — the cascade
        // collapses at IO, not at the binding.
        Expr::BinOp { op, lhs, rhs, .. } => {
            *op == "==" || *op == "!=" || expensive(lhs, fns) || expensive(rhs, fns)
        }
        Expr::Join { lhs, rhs, .. } => expensive(lhs, fns) || expensive(rhs, fns),
        Expr::List(items, _) => items.iter().any(|a| expensive(a, fns)),
        Expr::MapLit(entries, _) => {
            entries.iter().any(|(k, v)| expensive(k, fns) || expensive(v, fns))
        }
        Expr::Str(parts, _) => parts.iter().any(|p| match p {
            TemplatePart::Interp(e) => expensive(e, fns),
            TemplatePart::Lit(_) => false,
        }),
        Expr::Field { base, .. } => expensive(base, fns),
        Expr::Upcast { expr, .. } => expensive(expr, fns),
        Expr::Index { base, index, .. } => expensive(base, fns) || expensive(index, fns),
        Expr::Lambda { .. }
        | Expr::Ident(..)
        | Expr::Int(..)
        | Expr::Float(..)
        | Expr::Bytes(..) => false,
    }
}

pub fn analyze<'a>(program: &'a Program) -> DemandInfo<'a> {
    // The worst-case measurement mode: force everything by thunking nothing.
    // A measurement tool, not a semantics switch — forcing runs what laziness
    // would skip (design/compiler-log.md, strict-mode thread).
    if std::env::var_os("KANSO_STRICT").is_some() {
        return DemandInfo { lazy_binds: HashSet::default(), releasable: HashSet::default() };
    }
    let discard = discard_positions(program);
    let fn_names: HashSet<&str> = program.fns.iter().map(|f| f.name.as_str()).collect();
    // A (group, arity, index) key names a statement in EVERY arm of the
    // group, and codegen consults it with no arm to disambiguate. So the
    // verdict has to hold for all of them: one arm whose bind at this index
    // is a plain comparison would otherwise be thunked because a sibling arm
    // binds a recursive call there. regexp's character-class arm paid
    // 501,502 thunks for its lookahead sibling's laziness. The releasability
    // fold below already works this way.
    let mut lazy_votes: HashMap<(&str, usize, usize), bool> = HashMap::default();
    for f in &program.fns {
        for (i, stmt) in f.body.iter().enumerate() {
            let Stmt::Bind { pattern: Pattern::Var(name, _), .. } = stmt else {
                continue;
            };
            // A later rebind of the same name would make use-attribution
            // ambiguous; treat the whole name as strict in that case.
            let rebound = f.body[i + 1..].iter().any(|later| {
                matches!(later, Stmt::Bind { pattern: Pattern::Var(n, _), .. } if n == name)
            });
            let mut uses = Uses::default();
            for later in &f.body[i + 1..] {
                let e = match later {
                    Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expr,
                };
                collect_uses(e, name, &discard, &mut uses);
            }
            let Stmt::Bind { expr, .. } = stmt else { unreachable!() };
            // A cell the work-ahead pool forces is a cell by construction:
            // `ahead::pool` made the binding to hand the pool its work, and
            // a strict one would run that work before the sleep it follows.
            let pooled = name.as_str().starts_with(crate::ahead::POOLED);
            let qualifies = pooled
                || (!rebound
                    && uses.deferrable > 0
                    && uses.demanding == 0
                    && expensive(expr, &fn_names));
            let key = (f.name.as_str(), f.params.len(), i);
            let seen = lazy_votes.entry(key).or_insert(true);
            *seen = *seen && qualifies;
        }
    }
    let lazy_binds: HashSet<(&str, usize, usize)> =
        lazy_votes.into_iter().filter_map(|(key, ok)| ok.then_some(key)).collect();
    // A (group, arity, index) key can name a bind in more than one arm of
    // the group; the release verdict must hold for every arm it names.
    let mut verdicts: HashMap<(&str, usize, usize), bool> = HashMap::default();
    for decl in &program.fns {
        for (i, stmt) in decl.body.iter().enumerate() {
            let key = (decl.name.as_str(), decl.params.len(), i);
            if !lazy_binds.contains(&key) {
                continue;
            }
            let Stmt::Bind { pattern: Pattern::Var(name, _), .. } = stmt else {
                let slot = verdicts.entry(key).or_insert(true);
                *slot = false;
                continue;
            };
            // The pool holds a pooled cell past the frame that made it.
            if name.as_str().starts_with(crate::ahead::POOLED) {
                verdicts.insert(key, false);
                continue;
            }
            let mut targets = Vec::new();
            let mut kept = false;
            for later in &decl.body[i + 1..] {
                let e = match later {
                    Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expr,
                };
                use_targets(e, name, &mut targets);
                kept |= captured(e, name);
            }
            let ok = !kept
                && targets.iter().all(|(g, a, p)| safe_position(program, g, *a, *p))
                && !keeps_what_is_handed_back(&decl.body[i + 1..], name, program, Place::Result);
            let slot = verdicts.entry(key).or_insert(true);
            *slot = *slot && ok;
        }
    }
    let releasable = verdicts.into_iter().filter_map(|(key, ok)| ok.then_some(key)).collect();
    DemandInfo { lazy_binds, releasable }
}

#[cfg(test)]
mod tests {
    use super::analyze;

    fn program(source: &str) -> crate::ast::Program {
        let lexed = crate::lexer::lex(source).expect("lexes");
        crate::parser::parse(&lexed).expect("parses")
    }

    #[test]
    fn discard_capable_argument_is_lazy() {
        let p = program(
            "fn burn 0 acc\n  acc\n\nfn burn n acc\n  burn (n - 1) (acc + n)\n\n\
             fn pick false _\n  0\n\nfn pick true chosen\n  chosen\n\n\
             pub play =\n  expensive = burn 2000 0\n  print \"picked: {pick false expensive}\"\n",
        );
        let info = analyze(&p);
        assert!(
            info.is_lazy_bind("play", 0, 0),
            "expensive flows only to pick's discard-capable slot"
        );
    }

    #[test]
    fn scrutinized_binding_stays_strict() {
        let p = program(
            "fn double n\n  n + n\n\npub play =\n  shared = double 21\n  print \"sum: {shared + shared}\"\n",
        );
        let info = analyze(&p);
        assert_eq!(info.lazy_bind_count(), 0, "arithmetic scrutiny demands the value");
    }
}
