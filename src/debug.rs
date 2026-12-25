//! `debug/see`, told where it is written (#2622).
//!
//! The library's `see` cannot know the line it was called from, so each
//! call becomes `seen` with the place in front: `debug/see x` is
//! `debug/seen "total.kso:4" x`. Handed to a function, `debug/see` is a
//! function that makes that call.
//!
//! Both rewrites run once names are resolved, so the word means the
//! library's function wherever it stands.

use crate::ast::{Expr, FnDecl, Program, Resolution, Stmt, TemplatePart};
use crate::diag::Span;
use crate::name::Name;

const FILE: &str = "std/debug/debug.kso";

/// Whether the program was compiled with `std/debug` in it.
pub fn held(program: &Program) -> bool {
    program.fns.iter().any(ours)
}

fn ours(d: &FnDecl) -> bool {
    &*d.file == FILE
}

/// Each name the library's `see` goes by here, with the `seen` it calls. A
/// module's functions go by the word its importer gave it, so `import look
/// "std/debug"` has `look/see`, and `{ see:spy }` declares it again as `spy`.
fn spelled(program: &Program) -> Vec<(Name, Name)> {
    let ours = program.fns.iter().filter(|d| ours(d));
    let see = ours.filter_map(|d| match d.body.as_slice() {
        [Stmt::Expr(Expr::App { head, args, .. })] => match (&**head, args.first()) {
            (Expr::Ident(seen, _, _), Some(Expr::Str(place, _))) if place.is_empty() => {
                Some((Name::new(&d.name), seen.clone()))
            }
            _ => None,
        },
        _ => None,
    });
    see.collect()
}

/// The program with every `debug/see x` read as `x`, which is what the checks
/// are asked about: putting one in, or taking it out, never changes whether a
/// program compiles. A program without `std/debug` answers none and is read
/// as it stands.
pub fn looked_past(program: &Program) -> Option<Program> {
    held(program).then(|| {
        let mut plain = program.clone();
        rewrite(&mut plain, &|_, _, args| match args.len() {
            1 => Some(args.remove(0)),
            // another count is left for the arity check to refuse
            _ => None,
        });
        plain
    })
}

/// Writes the place into every mention, for the program that is run.
pub fn place(program: &mut Program) {
    if held(program) {
        rewrite(program, &|seen, (file, span), args| {
            let place = vec![TemplatePart::Lit(format!("{file}:{}", span.line))];
            let mut args = std::mem::take(args);
            args.insert(0, Expr::Str(place, span));
            let head = Box::new(Expr::Ident(seen.clone(), span, Resolution::default()));
            Some(Expr::App { piped: false, head, args, span })
        });
    }
}

/// What a call of `see` becomes, given the `seen` behind it, its place and what it was
/// handed; none leaves it as it is.
type Becomes<'a> = &'a dyn Fn(&Name, (&str, Span), &mut Vec<Expr>) -> Option<Expr>;

fn rewrite(program: &mut Program, becomes: Becomes) {
    let see = spelled(program);
    for d in program.fns.iter_mut().filter(|d| !ours(d)) {
        for Stmt::Bind { expr, .. } | Stmt::Expr(expr) in &mut d.body {
            walk(expr, &d.file, &see, becomes);
        }
    }
}

fn walk(e: &mut Expr, file: &str, see: &[(Name, Name)], becomes: Becomes) {
    if let Expr::App { head, args, .. } = e {
        if let Expr::Ident(name, span, _) = &**head {
            args.iter_mut().for_each(|a| walk(a, file, see, becomes));
            if let Some((_, seen)) = see.iter().find(|(see, _)| see == name) {
                if let Some(made) = becomes(seen, (file, *span), args) {
                    *e = made;
                }
            }
            return;
        }
    }
    crate::for_each_child_mut(e, &mut |child| walk(child, file, see, becomes));
    // held as a value, it is a function of the value it will see
    if let Expr::Ident(name, span, _) | Expr::Partial(name, span) = e {
        if let Some((_, seen)) = see.iter().find(|(see, _)| see == name) {
            let span = *span;
            let value = "seen~";
            let mut args = vec![Expr::Ident(Name::new(value), span, Resolution::default())];
            if let Some(body) = becomes(seen, (file, span), &mut args) {
                let params = vec![(value.to_string(), span)];
                *e = Expr::Lambda { params, body: Box::new(body), span };
            }
        }
    }
}

/// Writes a line the interpreter saw. A page has no standard error, so there
/// it is kept until the page asks for what the run said.
#[cfg(not(target_arch = "wasm32"))]
pub fn say(line: &str) {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    eprint!("{line}");
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static SAID: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

#[cfg(target_arch = "wasm32")]
pub fn say(line: &str) {
    SAID.with(|s| s.borrow_mut().push_str(line));
}

/// What `debug/see` has written on a page since the last time this was asked.
pub fn said() -> String {
    #[cfg(target_arch = "wasm32")]
    return SAID.with(std::cell::RefCell::take);
    #[cfg(not(target_arch = "wasm32"))]
    String::new()
}
