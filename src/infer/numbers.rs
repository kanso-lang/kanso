//! What is known about a number: that it is not zero, that it is spelled out,
//! or that it has a floor.

use super::*;

/// A divisor the source spells as a number other than zero.
pub(super) fn nonzero_literal(e: &Expr) -> bool {
    match e {
        Expr::Int(n, _) => !num_traits::Zero::is_zero(n),
        Expr::Float(x, _) => *x != 0.0,
        _ => false,
    }
}

/// Whether the program shows that `e` is never zero, so that a division by
/// it has one answer: a value worked out from literals and constants, one an
/// `if` around the division tested, one an arm above took the zero of, or a
/// sum or product that is at least one.
pub(super) fn never_zero(ctx: &Ctx<'_>, e: &Expr, env: &Env<'_>) -> bool {
    if nonzero_literal(e) {
        return true;
    }
    let shown = |f: &Fact<'_>| match f {
        Fact::NonZero(t) => same_expr(t, e),
        Fact::NamedNonZero(n) => matches!(e, Expr::Ident(name, _, _) if name == n),
        _ => false,
    };
    ctx.facts.iter().any(shown)
        || floor_of(ctx, e, env).is_some_and(|k| k >= 1)
        || kept_nonzero(ctx, e, env)
        || folded_number(ctx, e, env, 12).is_some_and(|n| n.other_than_zero())
}

/// A product with one side of one or more and the other not zero. Two sides
/// that are merely not zero say nothing, since two small floats can multiply
/// to `0.0`.
pub(super) fn kept_nonzero(ctx: &Ctx<'_>, e: &Expr, env: &Env<'_>) -> bool {
    let Expr::BinOp { op: "*", lhs, rhs, .. } = e else { return false };
    [(lhs, rhs), (rhs, lhs)].into_iter().any(|(big, other)| {
        floor_of(ctx, big, env).is_some_and(|k| k >= 1) && never_zero(ctx, other, env)
    })
}

/// A number the source spells out, as the engines would work it out.
pub(super) enum Number {
    Int(num_bigint::BigInt),
    Float(f64),
}

impl Number {
    fn other_than_zero(&self) -> bool {
        match self {
            Number::Int(n) => !num_traits::Zero::is_zero(n),
            Number::Float(x) => *x != 0.0,
        }
    }

    fn float(&self) -> f64 {
        match self {
            Number::Int(n) => num_traits::ToPrimitive::to_f64(n).unwrap_or(f64::INFINITY),
            Number::Float(x) => *x,
        }
    }
}

/// The number `e` comes to where every piece of it is a literal or a constant
/// written from literals. `depth` bounds the walk, since a constant may name
/// itself.
pub(super) fn folded_number(ctx: &Ctx<'_>, e: &Expr, env: &Env<'_>, depth: u8) -> Option<Number> {
    let deeper = depth.checked_sub(1)?;
    match e {
        Expr::Int(n, _) => Some(Number::Int(n.clone())),
        Expr::Float(x, _) => Some(Number::Float(*x)),
        Expr::Ident(name, _, _) => folded_number(ctx, constant(ctx, name, env)?, env, deeper),
        Expr::BinOp { op, lhs, rhs, .. } if matches!(*op, "+" | "-" | "*" | "/") => {
            let a = folded_number(ctx, lhs, env, deeper)?;
            let b = folded_number(ctx, rhs, env, deeper)?;
            match (*op, &a, &b) {
                ("+", Number::Int(a), Number::Int(b)) => Some(Number::Int(a + b)),
                ("-", Number::Int(a), Number::Int(b)) => Some(Number::Int(a - b)),
                ("*", Number::Int(a), Number::Int(b)) => Some(Number::Int(a * b)),
                ("/", _, zero) if !zero.other_than_zero() => None,
                ("/", Number::Int(a), Number::Int(b)) => Some(Number::Int(a / b)),
                ("+", ..) => Some(Number::Float(a.float() + b.float())),
                ("-", ..) => Some(Number::Float(a.float() - b.float())),
                ("*", ..) => Some(Number::Float(a.float() * b.float())),
                _ => Some(Number::Float(a.float() / b.float())),
            }
        }
        _ => None,
    }
}

/// The one expression a constant is, when that is all its body holds.
pub(super) fn constant<'a>(ctx: &Ctx<'a>, name: &str, env: &Env<'_>) -> Option<&'a Expr> {
    if env.contains_key(name) {
        return None;
    }
    let &(start, end, _) = ctx.groups.get(&(name, 0))?;
    if end - start != 1 {
        return None;
    }
    match ctx.program.fns[ctx.group_members[start as usize]].body.as_slice() {
        [Stmt::Expr(e)] => Some(e),
        _ => None,
    }
}

/// A number `e` is known not to fall below, where the facts around it say: a
/// literal, a length, a value an `if` bounded, or a sum or product of them.
pub(super) fn floor_of(ctx: &Ctx<'_>, e: &Expr, env: &Env<'_>) -> Option<i64> {
    let told = ctx.facts.iter().filter_map(|f| match f {
        Fact::Lower(t, k) if same_expr(t, e) => Some(*k),
        Fact::NamedLower(n, k) if matches!(e, Expr::Ident(name, _, _) if name == n) => Some(*k),
        _ => None,
    });
    if let Some(k) = told.max() {
        return Some(k);
    }
    match e {
        Expr::Int(..) => int_of(e),
        Expr::Float(x, _) if *x >= 1.0 => Some(1),
        Expr::BinOp { op: "+", lhs, rhs, .. } => {
            floor_of(ctx, lhs, env)?.checked_add(floor_of(ctx, rhs, env)?)
        }
        Expr::BinOp { op: "*", lhs, rhs, .. } => {
            match (floor_of(ctx, lhs, env)?, floor_of(ctx, rhs, env)?) {
                (a, b) if a >= 0 && b >= 0 => a.checked_mul(b),
                _ => None,
            }
        }
        _ => {
            let xs = length_of(e)?;
            if let Some(Expr::List(items, _)) = constant(ctx, xs, env) {
                return Some(items.len() as i64);
            }
            let least = ctx.facts.iter().filter_map(|f| match f {
                Fact::AtLeast(name, n) if *name == xs => Some(*n),
                _ => None,
            });
            Some(least.max().unwrap_or(0))
        }
    }
}
