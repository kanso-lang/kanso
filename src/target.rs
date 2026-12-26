//! What a build target's host can do, and the refusal of a program that asks
//! it for more (#2573).
//!
//! A page has no files, processes, sockets or standard input, and a crash in
//! one ends the program whatever is around it. A program built for a page that
//! reaches a function needing any of them is refused where it is compiled, with the calls that lead there. What a module merely declares is
//! no matter: a file the server and the page share may read a file in a
//! function the page never calls.
//!
//! A release build is asked the same question about `debug/see`, which is for
//! the person writing the program and is refused before it ships (#2622).
//!
//! A function a derivation left out of the program (`derive/leave_out`) is
//! asked about the same way: its body runs in another program, so a call that
//! reaches it here is refused (#2392).
//!
//! `os/args` and `os/env` are a page's to answer. A program run with no
//! arguments and nothing set in its environment is an ordinary one, and that is
//! how a page runs every program.

use crate::ast::{Expr, FnDecl, Program, Stmt, ENTRY};
use crate::check::for_each_param_name;
use crate::diag::{Diagnostic, Span};

/// Each builtin a page's host cannot serve, and what it would need. The runtime
/// built for wasm32 has no code for any of them.
const NOT_IN_A_PAGE: [(&str, &str); 24] = [
    ("builtin_accept", "sockets"),
    ("builtin_contain", "a way to outlive a crash"),
    ("builtin_dial", "sockets"),
    ("builtin_exists", "files"),
    ("builtin_is_dir", "files"),
    ("builtin_kill", "processes"),
    ("builtin_list_dir", "files"),
    ("builtin_listen", "sockets"),
    ("builtin_make_dir", "files"),
    ("builtin_modified", "files"),
    ("builtin_net_close", "sockets"),
    ("builtin_net_peer", "sockets"),
    ("builtin_net_port", "sockets"),
    ("builtin_net_read", "sockets"),
    ("builtin_net_read_bytes", "sockets"),
    ("builtin_net_secure", "sockets"),
    ("builtin_net_write", "sockets"),
    ("builtin_read_bytes", "files"),
    ("builtin_read_file", "files"),
    ("builtin_read_line", "standard input"),
    ("builtin_run", "processes"),
    ("builtin_start", "processes"),
    ("builtin_stdin", "standard input"),
    ("builtin_write_file", "files"),
];

/// The builtin a release build refuses.
const NOT_IN_A_RELEASE: &str = "builtin_see";

/// Where the program is to run.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Native,
    Browser,
}

thread_local! {
    static TARGET: std::cell::Cell<Target> = const {
        std::cell::Cell::new(match cfg!(target_arch = "wasm32") {
            true => Target::Browser,
            false => Target::Native,
        })
    };
    static RELEASE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Where each function left out of the program being compiled is declared,
    /// and the derivation that left it out.
    static OMITTED: std::cell::RefCell<Vec<Omission>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

type Omission = (std::sync::Arc<str>, Span, String);

/// Notes that the function declared here is left out of the program.
pub(crate) fn omit(file: &std::sync::Arc<str>, at: Span, by: &str) {
    OMITTED.with(|o| o.borrow_mut().push((file.clone(), at, by.to_string())));
}

/// Sets what is left out, and answers what was.
pub(crate) fn omissions(now: Vec<Omission>) -> Vec<Omission> {
    OMITTED.with(|o| o.replace(now))
}

/// Why this program may not reach `d`, if a derivation left it out.
fn omitted(d: &FnDecl) -> Option<String> {
    OMITTED.with(|o| {
        let o = o.borrow();
        let (_, _, by) = o.iter().find(|(file, at, _)| *file == d.file && *at == d.span)?;
        Some(format!("runs in another program: `{by}` leaves it out of this one"))
    })
}

/// Compiles for `target` from here on.
pub fn build_for(target: Target) {
    TARGET.with(|t| t.set(target));
}

/// Compiles to ship from here on.
pub fn build_release() {
    RELEASE.with(|r| r.set(true));
}

/// Why what this build makes may not hold `builtin`, if it may not.
fn refusal(builtin: &str) -> Option<String> {
    if RELEASE.with(|r| r.get()) && builtin == NOT_IN_A_RELEASE {
        let why = "is for looking at a program while you write it, so a release build refuses it";
        return Some(why.to_string());
    }
    if TARGET.with(|t| t.get()) == Target::Native {
        return None;
    }
    let (_, what) = NOT_IN_A_PAGE.iter().find(|(asked, _)| *asked == builtin)?;
    Some(format!("needs {what}, which a browser does not have"))
}

/// What the program reaches that its target cannot do. Nothing is asked of a
/// native build that is not a release, or of a program that never loaded a
/// module that could ask.
pub fn check(program: &Program) -> Vec<Diagnostic> {
    let browser = TARGET.with(|t| t.get()) == Target::Browser;
    let asks = |d: &FnDecl| {
        browser
            && ["std/fiber/", "std/io/", "std/net/", "std/os/"]
                .iter()
                .any(|m| d.file.starts_with(m))
    };
    let looks = RELEASE.with(|r| r.get()) && crate::debug::held(program);
    let omits = OMITTED.with(|o| !o.borrow().is_empty());
    if !looks && !omits && !program.fns.iter().any(asks) {
        return Vec::new();
    }
    Reach::of(program).missing()
}

struct Reach<'a> {
    program: &'a Program,
    /// The declaration that calls each one reached, and where; its own index
    /// for the entry. Every declaration is first reached by a shortest route.
    called_by: Vec<Option<(usize, Span)>>,
    /// Each declaration that may not be reached: the builtin it asks for,
    /// none for one left out of the program, why it is refused, and where.
    needs: Vec<(usize, Option<String>, String, Span)>,
}

impl<'a> Reach<'a> {
    fn of(program: &'a Program) -> Self {
        let mut named: crate::hash::Map<&str, Vec<usize>> = crate::hash::Map::default();
        for (i, d) in program.fns.iter().enumerate() {
            named.entry(d.name.as_str()).or_default().push(i);
        }
        let mut called_by = vec![None; program.fns.len()];
        let mut needs = Vec::new();
        let mut queue: std::collections::VecDeque<usize> =
            named.get(ENTRY).into_iter().flatten().copied().collect();
        for &at in &queue {
            called_by[at] = Some((at, program.fns[at].span));
        }
        while let Some(at) = queue.pop_front() {
            if let Some(why) = omitted(&program.fns[at]) {
                needs.push((at, None, why, program.fns[at].span));
                continue;
            }
            let mut call = |name: &str, given: Option<usize>, span: Span| {
                if name.starts_with("builtin_") {
                    if let Some(why) = refusal(name) {
                        needs.push((at, Some(name.to_string()), why, span));
                    }
                }
                let Some(group) = named.get(name) else { return };
                let takes = |i: &usize| given == Some(program.fns[*i].params.len());
                // A name held as a value, or called with a count no arm takes,
                // may be any of its arms.
                let some = group.iter().any(takes);
                for &i in group.iter().filter(|i| !some || takes(i)) {
                    if called_by[i].is_none() {
                        called_by[i] = Some((at, span));
                        queue.push_back(i);
                    }
                }
            };
            body_calls(&program.fns[at], &mut call);
        }
        Reach { program, called_by, needs }
    }

    fn missing(&self) -> Vec<Diagnostic> {
        let mut told: Vec<(usize, Span)> = Vec::new();
        let mut diags = Vec::new();
        for (at, asked, why, span) in &self.needs {
            let (at, span) = (*at, *span);
            // From the entry to the declaration that asks, each with its call.
            let mut route = vec![at];
            while let Some((from, _)) =
                self.called_by[route[0]].filter(|(from, _)| *from != route[0])
            {
                route.insert(0, from);
            }
            let decl = |i: usize| &self.program.fns[i];
            let library = |i: usize| crate::library::is_library_file(&decl(i).file);
            // The program's own last word on the way, which is what its author
            // can change. A library function that only names its builtin was
            // written into its caller before this, and the call there is it.
            // A function left out is itself the last thing called.
            let last = asked.is_none().then_some(at);
            let door = route.iter().copied().find(|i| library(*i)).or(last);
            let Some(site) = door.map_or(Some((at, span)), |i| self.called_by[i]) else { continue };
            if told.contains(&site) {
                continue;
            }
            told.push(site);
            let written_in =
                asked.as_ref().filter(|_| door.is_none()).and_then(|a| self.wrapper_of(a));
            route.extend(written_in);
            let spoken: Vec<String> = route
                .iter()
                .copied()
                .filter(|i| decl(*i).name != ENTRY && (decl(*i).written_pub || !library(*i)))
                .map(|i| format!("`{}`", crate::ast::frame_name(&decl(i).name)))
                .collect();
            let Some(asked) = spoken.last() else { continue };
            let way = match spoken.len() {
                1 => String::new(),
                _ => format!(", and the program reaches it by {}", spoken.join(" → ")),
            };
            let message = format!("{asked} {why}{way}");
            diags.push(Diagnostic::new("target", message, site.1).about(&decl(site.0).file));
        }
        diags.sort_by(|a, b| {
            (&a.file, a.span.line, a.span.col).cmp(&(&b.file, b.span.line, b.span.col))
        });
        diags
    }

    /// The library's public function over a builtin.
    fn wrapper_of(&self, builtin: &str) -> Option<usize> {
        self.program.fns.iter().position(|d| {
            d.written_pub
                && !d.synthetic
                && crate::library::is_library_file(&d.file)
                && names(d, builtin)
        })
    }
}

/// Whether `d` calls `name`.
fn names(d: &FnDecl, name: &str) -> bool {
    let mut found = false;
    body_calls(d, &mut |called, _, _| found |= called == name);
    found
}

/// What hears of each name a body calls or holds, with how many arguments it
/// is given where it is called.
type Call<'a, 'f> = &'f mut dyn FnMut(&'a str, Option<usize>, Span);

/// Each of the program's names `d` calls or holds.
fn body_calls<'a>(d: &'a FnDecl, call: Call<'a, '_>) {
    let mut bound = Vec::new();
    d.params.iter().for_each(|p| for_each_param_name(p, &mut |name| bound.push(name)));
    stmts_call(&d.body, &mut bound, call);
}

/// A name the body binds is no function of the program's, whatever shares its
/// spelling, so `bound` holds the ones in reach. A binding is in reach of the
/// lines under it.
fn stmts_call<'a>(stmts: &'a [Stmt], bound: &mut Vec<&'a str>, call: Call<'a, '_>) {
    let outside = bound.len();
    for stmt in stmts {
        let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = stmt;
        calls(expr, bound, call);
        if let Stmt::Bind { pattern, .. } = stmt {
            for_each_param_name(pattern, &mut |name| bound.push(name));
        }
    }
    bound.truncate(outside);
}

fn calls<'a>(e: &'a Expr, bound: &mut Vec<&'a str>, call: Call<'a, '_>) {
    let declared = |name: &str, bound: &[&str]| !bound.contains(&name);
    match e {
        Expr::App { head, args, .. } => {
            match &**head {
                Expr::Ident(name, span, _) if declared(name, bound) => {
                    call(name, Some(args.len()), *span)
                }
                Expr::Ident(..) => {}
                other => calls(other, bound, call),
            }
            args.iter().for_each(|a| calls(a, bound, call));
        }
        Expr::Ident(name, span, _) | Expr::Partial(name, span) if declared(name, bound) => {
            call(name, None, *span)
        }
        Expr::Lambda { params, body, .. } => {
            let outside = bound.len();
            bound.extend(params.iter().map(|(name, _)| name.as_str()));
            calls(body, bound, call);
            bound.truncate(outside);
        }
        Expr::Block(stmts, _) => stmts_call(stmts, bound, call),
        Expr::Guard { cond, early, rest, .. } => {
            calls(cond, bound, call);
            calls(early, bound, call);
            stmts_call(rest, bound, call);
        }
        _ => crate::for_each_child(e, |child| calls(child, bound, call)),
    }
}
