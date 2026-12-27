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

/// A name the library's `see` goes by here.
struct Spelled {
    see: Name,
    /// The `seen` it calls.
    seen: Name,
    /// The program declares a function of this name with one argument too, and
    /// a call of it is an ordinary call.
    taken: bool,
    /// The program declares a function of this name, whatever it takes.
    shared: bool,
}

/// Each name the library's `see` goes by here. A module's functions go by the
/// word its importer gave it, so `import look "std/debug"` has `look/see`, and
/// `{ see:spy }` declares it again as `spy`.
fn spelled(program: &Program) -> Vec<Spelled> {
    let theirs = |name: &str, takes: fn(usize) -> bool| {
        program.fns.iter().any(|d| !ours(d) && d.name == name && takes(d.params.len()))
    };
    let ours = program.fns.iter().filter(|d| ours(d));
    let see = ours.filter_map(|d| match d.body.as_slice() {
        [Stmt::Expr(Expr::App { head, args, .. })] => match (&**head, args.first()) {
            (Expr::Ident(seen, _, _), Some(Expr::Str(place, _))) if place.is_empty() => {
                Some(Spelled {
                    see: Name::new(&d.name),
                    seen: seen.clone(),
                    taken: theirs(&d.name, |n| n == 1),
                    shared: theirs(&d.name, |_| true),
                })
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
        rewrite(&mut plain, &|_, _, value| value);
        plain
    })
}

/// Writes the place into every mention, for the program that is run.
pub fn place(program: &mut Program) {
    if held(program) {
        rewrite(program, &|seen, (file, span), value| {
            let place = vec![TemplatePart::Lit(format!("{file}:{}", span.line))];
            let head = Box::new(Expr::Ident(seen.clone(), span, Resolution::default()));
            Expr::App { piped: false, head, args: vec![Expr::Str(place, span), value], span }
        });
    }
}

/// What a call of `see` becomes, given the `seen` behind it, its place and what it was
/// handed.
type Becomes<'a> = &'a dyn Fn(&Name, (&str, Span), Expr) -> Expr;

fn rewrite(program: &mut Program, becomes: Becomes) {
    let see = spelled(program);
    for d in program.fns.iter_mut().filter(|d| !ours(d)) {
        for Stmt::Bind { expr, .. } | Stmt::Expr(expr) in &mut d.body {
            walk(expr, &d.file, &see, becomes);
        }
    }
}

fn walk(e: &mut Expr, file: &str, see: &[Spelled], becomes: Becomes) {
    if let Expr::App { head, args, .. } = e {
        if let Expr::Ident(name, span, _) = &**head {
            args.iter_mut().for_each(|a| walk(a, file, see, becomes));
            // another count is left for the arity check to refuse
            if args.len() == 1 {
                if let Some(s) = see.iter().find(|s| s.see == *name && !s.taken) {
                    *e = becomes(&s.seen, (file, *span), args.remove(0));
                }
            }
            return;
        }
    }
    crate::for_each_child_mut(e, &mut |child| walk(child, file, see, becomes));
    // held as a value, it is a function of the value it will see
    if let Expr::Ident(name, span, _) | Expr::Partial(name, span) = e {
        if let Some(s) = see.iter().find(|s| s.see == *name && !s.shared) {
            let span = *span;
            let value = "seen~";
            let handed = Expr::Ident(Name::new(value), span, Resolution::default());
            let body = Box::new(becomes(&s.seen, (file, span), handed));
            *e = Expr::Lambda { params: vec![(value.to_string(), span)], body, span };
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
