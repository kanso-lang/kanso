//! Lines that do IO run in the order they are written.
//!
//! A program calls `os/read_file path` as it calls anything else and gets the
//! file. The engines below know an effect as a description that something runs
//! later, and a bind as the step that waits for it. This pass stands between
//! the two: it finds the calls that do IO and writes the bind after each, so
//!
//! ```text
//! fn copied from to
//!   text = os/read_file from
//!   os/write_file to text
//! ```
//!
//! is handed on as `os/read_file from .> (text -> os/write_file to text)`.
//! A pure line keeps its place among the bindings and stays lazy.
//!
//! WHICH CALLS DO IO is asked of the whole program. A function does IO when
//! its body calls one that does, and the builtins that act are where it
//! starts. A function handed a function is the hard case: `list/fold xs 0 f`
//! does IO when `f` does and not otherwise. Every function value carries one
//! bit, whether calling it may do IO, and a group handed a value with the bit
//! is compiled apart for those arguments. A program that folds with `print`
//! once still folds everything else with the loop it had.
//!
//! The bit covers what a value holds as well as what it is: a list of
//! functions has it when one of them does. A record's is kept on the field,
//! since a program reads the field by name.

use crate::ast::{Expr, FnDecl, Pattern, Program, Resolution, Rest, Stmt, TemplatePart};
use crate::diag::{Diagnostic, Span};
use crate::hash::{Map, Set};
use crate::name::Name;

/// The bound value of an IO call the program did not name. Source names are
/// lowercase, so it collides with nothing.
const RAN: &str = "Ran_";

/// Handed a function that does IO, each of these would run it when somebody
/// read an item, at a moment nobody wrote.
const LAZY: [&str; 6] =
    ["list/iterate", "list/map", "list/reject", "list/select", "list/tie", "list/sort_by"];

/// Whether a value may do IO when it is called, or holds one that may.
type Acts = bool;

/// One group compiled for one choice of the arguments that act: bit `k` of
/// `mask` is set when argument `k` does.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Variant<'a> {
    name: &'a str,
    arity: usize,
    mask: u64,
}

/// What calling a variant does: whether it does IO, and whether what it
/// answers acts.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Does {
    io: bool,
    answers: Acts,
}

struct Tables<'a> {
    program: &'a Program,
    /// Every declaration of a name, by index.
    groups: Map<&'a str, Vec<u32>>,
    /// The declarations worth reading: those that reach an effect or a field
    /// that holds one. The rest are pure whatever this pass learns.
    active: Vec<bool>,
    does: Map<Variant<'a>, Does>,
    /// The variants in the order they were met, which numbers the copies.
    met: Vec<Variant<'a>>,
    /// A record's fields that hold a value which acts, by type and position,
    /// and the same fields by name.
    slots: Set<(&'a str, usize)>,
    fields: Set<&'a str>,
    /// The arguments a call of an unknown function has handed a value that
    /// acts, by the call's count and the argument's place.
    loose: Set<(usize, usize)>,
    types: Map<&'a str, usize>,
    changed: bool,
    /// A copy's mask, and the wider one it is compiled under instead.
    wider: Map<Variant<'a>, u64>,
    /// The copy being read, where it is one.
    here: Option<Variant<'a>>,
}

/// The names in scope and whether each one's value acts.
type Env<'a> = Vec<(&'a str, Acts)>;

fn bare(name: &str) -> &str {
    name.strip_prefix("builtin_").unwrap_or(name)
}

/// A builtin read as a mention rather than called: naming it is asking.
fn acts_when_named(name: &str) -> bool {
    matches!(name, "builtin_args" | "builtin_now" | "builtin_read_line" | "builtin_stdin")
}

fn effect(name: &str) -> bool {
    matches!(bare(name), "print")
        || name == "builtin_beside"
        || crate::infer::is_effect_builtin(name)
}

/// The constants a verb runs: the entry, a file's `play`, and a test.
fn runs(name: &str) -> bool {
    let bare = crate::ast::bare_name(name);
    name == crate::ast::ENTRY || bare == "play" || bare.starts_with("test")
}

fn local(env: &Env<'_>, name: &str) -> Option<Acts> {
    env.iter().rev().find(|(n, _)| *n == name).map(|(_, a)| *a)
}

/// The mentions index: for each name, field or type, the declarations that
/// write it. Reaching an effect spreads backwards along it.
struct Mentions<'a> {
    names: Map<&'a str, Vec<u32>>,
    fields: Map<&'a str, Vec<u32>>,
}

fn mentions(program: &Program) -> Mentions<'_> {
    let mut out = Mentions { names: Map::default(), fields: Map::default() };
    fn note<'a>(map: &mut Map<&'a str, Vec<u32>>, name: &'a str, at: u32) {
        let held = map.entry(name).or_default();
        if held.last() != Some(&at) {
            held.push(at);
        }
    }
    fn pattern<'a>(p: &'a Pattern, at: u32, out: &mut Mentions<'a>) {
        if let Pattern::Ctor { ty, fields, .. } = p {
            note(&mut out.fields, ty.as_str(), at);
            for f in fields {
                pattern(f, at, out);
            }
        }
    }
    fn expr<'a>(e: &'a Expr, at: u32, out: &mut Mentions<'a>) {
        match e {
            Expr::Ident(name, ..) | Expr::Partial(name, _) => {
                note(&mut out.names, name.as_str(), at)
            }
            Expr::Field { name, .. } => note(&mut out.fields, name, at),
            Expr::Block(stmts, _) => patterns_of(stmts, at, out),
            Expr::Guard { rest, .. } => patterns_of(rest, at, out),
            _ => {}
        }
        crate::any_child(e, |child| {
            expr(child, at, out);
            false
        });
    }
    fn patterns_of<'a>(stmts: &'a [Stmt], at: u32, out: &mut Mentions<'a>) {
        for s in stmts {
            if let Stmt::Bind { pattern: p, .. } = s {
                pattern(p, at, out);
            }
        }
    }
    for (at, decl) in program.fns.iter().enumerate() {
        let at = at as u32;
        for p in &decl.params {
            pattern(p, at, &mut out);
        }
        patterns_of(&decl.body, at, &mut out);
        for s in &decl.body {
            let (Stmt::Bind { expr: e, .. } | Stmt::Expr(e)) = s;
            expr(e, at, &mut out);
        }
    }
    out
}

impl<'a> Tables<'a> {
    /// Marks what mentions `decl`'s name, and what mentions those, as worth
    /// reading.
    fn wake(&mut self, seen: &Mentions<'a>, mut queue: Vec<u32>) {
        while let Some(at) = queue.pop() {
            if std::mem::replace(&mut self.active[at as usize], true) {
                continue;
            }
            self.changed = true;
            let name = self.program.fns[at as usize].name.as_str();
            queue.extend(seen.names.get(name).into_iter().flatten());
        }
    }

    /// The mask a copy is compiled under. A loop that hands itself a value
    /// which acts, where its caller handed one that does not, is one copy and
    /// not two, so that what the later passes learn of a loop's own counter
    /// stays true of it.
    fn settled_on(&self, name: &'a str, arity: usize, mut mask: u64) -> u64 {
        while let Some(&wider) = self.wider.get(&Variant { name, arity, mask }) {
            mask = wider;
        }
        mask
    }

    fn variant(&mut self, name: &'a str, arity: usize, mut mask: u64) -> Does {
        if let Some(here) = self.here.filter(|h| h.name == name && h.arity == arity) {
            let own = self.settled_on(name, arity, here.mask);
            if mask & !own != 0 {
                self.wider.insert(Variant { mask: own, ..here }, own | mask);
                self.changed = true;
            }
            mask |= own;
        }
        let v = Variant { name, arity, mask: self.settled_on(name, arity, mask) };
        let mask = v.mask;
        if let Some(d) = self.does.get(&v) {
            return *d;
        }
        if mask == 0 {
            // a group nothing woke is pure, and needs no entry
            let woken = self.groups[name].iter().any(|&i| self.active[i as usize]);
            if !woken {
                return Does::default();
            }
        }
        self.does.insert(v, Does::default());
        self.met.push(v);
        self.changed = true;
        Does::default()
    }

    fn holds(&mut self, ty: &'a str, at: usize) {
        if self.slots.insert((ty, at)) {
            if let Some(&i) = self.types.get(ty) {
                if let Some((field, ..)) = self.program.types[i].fields.get(at) {
                    self.fields.insert(field.as_str());
                }
            }
            self.changed = true;
        }
    }

    /// The names a pattern binds, `acts` being the value it takes apart.
    fn bind(&self, p: &'a Pattern, acts: Acts, env: &mut Env<'a>) {
        match p {
            Pattern::Var(n, _) => env.push((n.as_str(), acts)),
            Pattern::Annotated { name, .. } => env.push((name.as_str(), acts)),
            Pattern::Ctor { ty, fields, whole } => {
                if let Some(w) = whole {
                    env.push((w.0.as_str(), acts));
                }
                let known = self.types.contains_key(ty.as_str());
                for (k, f) in fields.iter().enumerate() {
                    let held = match known {
                        true => self.slots.contains(&(ty.as_str(), k)),
                        false => acts,
                    };
                    self.bind(f, held, env);
                }
            }
            Pattern::Keyed { entries, .. } => {
                for e in entries {
                    let held = acts || self.fields.contains(e.field.as_str());
                    env.push((e.bind_name.as_str(), held));
                }
            }
            _ => {}
        }
    }

    /// Reads one variant again and says whether what it does has grown.
    fn read(&mut self, v: Variant<'a>) {
        if self.wider.contains_key(&v) {
            return;
        }
        self.here = Some(v).filter(|v| v.mask != 0);
        let mut found = Does::default();
        let mut env: Env<'a> = Vec::new();
        for at in self.groups[v.name].clone() {
            let decl = &self.program.fns[at as usize];
            if decl.params.len() != v.arity || (v.mask == 0 && !self.active[at as usize]) {
                continue;
            }
            env.clear();
            for (k, p) in decl.params.iter().enumerate() {
                self.bind(p, k < 64 && v.mask >> k & 1 == 1, &mut env);
            }
            let does = self.body(&decl.body, &mut env);
            found.io |= does.io;
            found.answers |= does.answers;
        }
        if self.does[&v] != found {
            self.does.insert(v, found);
            self.changed = true;
        }
    }

    fn body(&mut self, stmts: &'a [Stmt], env: &mut Env<'a>) -> Does {
        let floor = env.len();
        let mut out = Does::default();
        for s in stmts {
            match s {
                Stmt::Bind { pattern, expr } => {
                    let d = self.look(expr, env);
                    out.io |= d.io;
                    self.bind(pattern, d.answers, env);
                }
                Stmt::Expr(e) => {
                    let d = self.look(e, env);
                    out = Does { io: out.io | d.io, answers: d.answers };
                }
            }
        }
        env.truncate(floor);
        out
    }

    /// What evaluating an expression does, and whether its value acts.
    fn look(&mut self, e: &'a Expr, env: &mut Env<'a>) -> Does {
        match e {
            Expr::Int(..) | Expr::Float(..) | Expr::Bytes(..) => Does::default(),
            Expr::Str(parts, _) => {
                let mut io = false;
                for p in parts {
                    if let TemplatePart::Interp(inner) = p {
                        io |= self.look(inner, env).io;
                    }
                }
                Does { io, answers: false }
            }
            Expr::Ident(name, ..) => self.named(name.as_str(), env),
            Expr::Partial(name, _) => {
                Does { io: false, answers: self.named(name.as_str(), env).answers }
            }
            Expr::Lambda { params, body, .. } => {
                let floor = env.len();
                for (k, (name, _)) in params.iter().enumerate() {
                    env.push((name.as_str(), self.loose.contains(&(params.len(), k))));
                }
                let d = self.look(body, env);
                env.truncate(floor);
                Does { io: false, answers: d.io | d.answers }
            }
            Expr::Block(stmts, _) => self.body(stmts, env),
            Expr::Guard { cond, early, rest, .. } => {
                let asked = self.look(cond, env);
                let soon = self.look(early, env);
                let late = self.body(rest, env);
                Does { io: asked.io | soon.io | late.io, answers: soon.answers | late.answers }
            }
            Expr::App { head, args, .. } => self.call(head, args, env),
            Expr::Field { base, name, .. } => {
                let d = self.look(base, env);
                Does { io: d.io, answers: self.fields.contains(name.as_str()) }
            }
            _ => {
                let mut out = Does::default();
                crate::any_child(e, |child| {
                    let d = self.look(child, env);
                    out.io |= d.io;
                    out.answers |= d.answers;
                    false
                });
                out
            }
        }
    }

    /// A name read as a value.
    fn named(&mut self, name: &'a str, env: &Env<'a>) -> Does {
        if let Some(answers) = local(env, name) {
            return Does { io: false, answers };
        }
        if let Some(group) = self.groups.get(name).cloned() {
            let mut out = Does::default();
            for at in group {
                let arity = self.program.fns[at as usize].params.len();
                let d = self.variant(name, arity, self.loose_mask(arity));
                match arity {
                    0 => out = d,
                    _ => out.answers |= d.io | d.answers,
                }
            }
            return out;
        }
        match acts_when_named(name) {
            true => Does { io: true, answers: false },
            false => Does { io: false, answers: effect(name) },
        }
    }

    /// The arguments an unknown caller may hand a function of `arity`.
    fn loose_mask(&self, arity: usize) -> u64 {
        match self.loose.is_empty() {
            true => 0,
            false => (0..arity.min(64))
                .filter(|k| self.loose.contains(&(arity, *k)))
                .fold(0, |m, k| m | 1 << k),
        }
    }

    fn call(&mut self, head: &'a Expr, args: &'a [Expr], env: &mut Env<'a>) -> Does {
        let mut io = false;
        let mut mask = 0u64;
        for (k, a) in args.iter().enumerate() {
            let d = self.look(a, env);
            io |= d.io;
            if d.answers && k < 64 {
                mask |= 1 << k;
            }
        }
        let (name, partial) = match head {
            Expr::Ident(name, ..) if local(env, name.as_str()).is_none() => (name.as_str(), false),
            Expr::Partial(name, _) if local(env, name.as_str()).is_none() => (name.as_str(), true),
            _ => {
                let held = self.look(head, env);
                for k in 0..args.len().min(64) {
                    if mask >> k & 1 == 1 && self.loose.insert((args.len(), k)) {
                        self.changed = true;
                    }
                }
                let kept = matches!(head, Expr::Partial(..));
                return Does {
                    io: io | held.io | (held.answers && !kept),
                    answers: held.answers | (mask != 0),
                };
            }
        };
        // a field read, which another module's compile wrote as a call
        if let Some(field) = crate::ast::getter_field(name) {
            return Does { io, answers: self.fields.contains(field) };
        }
        if let Some(group) = self.groups.get(name).cloned() {
            let mut out = Does { io, answers: false };
            let mut seen = 0u64;
            for at in group {
                let arity = self.program.fns[at as usize].params.len();
                // a partial is held for whichever count its call reaches
                let fits = match partial {
                    true => arity >= args.len(),
                    false => arity == args.len(),
                };
                let bit = 1u64 << arity.min(63);
                if !fits || seen & bit != 0 {
                    continue;
                }
                seen |= bit;
                let d = self.variant(name, arity, mask);
                match partial {
                    true => out.answers |= d.io | d.answers | (mask != 0),
                    false => out = Does { io: out.io | d.io, answers: out.answers | d.answers },
                }
            }
            return out;
        }
        if self.types.contains_key(name) {
            for k in 0..args.len().min(64) {
                if mask >> k & 1 == 1 {
                    self.holds(name, k);
                }
            }
            return Does { io, answers: false };
        }
        if name == "builtin_beside" && args.len() == 2 && !partial {
            return Does { io: true, answers: false };
        }
        match (name, args) {
            ("if" | "builtin_if", [_, _, _]) => Does { io, answers: mask >> 1 != 0 },
            _ if partial => Does { io, answers: effect(name) | (mask != 0) },
            _ => Does { io: io | effect(name), answers: mask != 0 },
        }
    }
}

/// One way a group is compiled, by the arguments that act.
struct Copy {
    arity: usize,
    mask: u64,
    name: Name,
    does: Does,
}

/// What the pass learned, in names of its own, so the program can be
/// rewritten under it.
struct Learned {
    /// Every declared name, with the counts it takes and its copies.
    groups: Map<String, (Vec<usize>, Vec<Copy>)>,
    /// A record type's fields that hold a value which acts, one bit each.
    slots: Map<String, u64>,
    fields: Set<String>,
    loose: Set<(usize, usize)>,
}

/// A declaration to write: where it stands, the acting arguments it is
/// written for and the name it takes.
struct Job {
    at: usize,
    mask: u64,
    name: Name,
}

/// Writes the binds a program's IO needs, and answers what it had to refuse.
pub fn put_in_order(program: &mut Program) -> Vec<Diagnostic> {
    let (learned, jobs) = {
        let mut t = Tables {
            program,
            groups: Map::default(),
            active: vec![false; program.fns.len()],
            does: Map::default(),
            met: Vec::new(),
            slots: Set::default(),
            fields: Set::default(),
            loose: Set::default(),
            types: Map::default(),
            changed: false,
            wider: Map::default(),
            here: None,
        };
        for (i, f) in program.fns.iter().enumerate() {
            t.groups.entry(f.name.as_str()).or_default().push(i as u32);
        }
        for (i, ty) in program.types.iter().enumerate() {
            if ty.members.is_empty() {
                t.types.insert(ty.name.as_str(), i);
            }
        }
        let seen = mentions(program);
        let first: Vec<u32> = seen
            .names
            .iter()
            .filter(|(n, _)| effect(n) && !t.groups.contains_key(*n))
            .flat_map(|(_, at)| at.iter().copied())
            .collect();
        t.wake(&seen, first);
        settle(&mut t, &seen);
        learn(&t)
    };
    let mut w = Writer { learned: &learned, here: None, next: 0, diags: Vec::new(), works: false };
    // A body with two bare lines and no IO has a line nobody reads, and only
    // the writer says so, so every declaration goes through it.
    let mut written = vec![false; program.fns.len()];
    let mut copies: Vec<FnDecl> = Vec::new();
    // the copies first, from bodies nobody has rewritten yet
    for job in jobs.iter().filter(|j| j.mask != 0) {
        let mut decl = program.fns[job.at].clone();
        w.here = Some((std::mem::take(&mut decl.name), decl.params.len(), job.mask));
        decl.name = job.name.as_str().to_string();
        w.decl(&mut decl, job);
        copies.push(decl);
    }
    w.here = None;
    for job in jobs.iter().filter(|j| j.mask == 0) {
        written[job.at] = true;
        w.decl(&mut program.fns[job.at], job);
    }
    for (at, done) in written.iter().enumerate() {
        let decl = &mut program.fns[at];
        if !done && decl.body.len() > 1 && !decl.synthetic {
            unread(decl, &mut w.diags);
        }
    }
    program.fns.extend(copies);
    w.diags
}

/// The bare lines above the last one in a body that does no IO.
fn unread(decl: &FnDecl, diags: &mut Vec<Diagnostic>) {
    let above = &decl.body[..decl.body.len() - 1];
    for s in above {
        if let Stmt::Expr(e) = s {
            diags.push(never_read(e.span()).about(&decl.file));
        }
    }
}

pub fn never_read(at: Span) -> Diagnostic {
    Diagnostic::new(
        "unused",
        "this value is never used: a line above the last one binds a name or does IO".to_string(),
        at,
    )
}

/// Reads every variant until none of them learns anything.
fn settle<'a>(t: &mut Tables<'a>, seen: &Mentions<'a>) {
    let mut asked = vec![false; t.program.fns.len()];
    loop {
        t.changed = false;
        for (i, done) in asked.iter_mut().enumerate() {
            if t.active[i] && !std::mem::replace(done, true) {
                let f = &t.program.fns[i];
                t.variant(f.name.as_str(), f.params.len(), 0);
            }
        }
        let mut k = 0;
        while k < t.met.len() {
            t.read(t.met[k]);
            k += 1;
        }
        let mut holding: Vec<u32> = Vec::new();
        for n in t.fields.iter().copied().chain(t.slots.iter().map(|(ty, _)| *ty)) {
            holding.extend(seen.fields.get(n).into_iter().flatten());
        }
        t.wake(seen, holding);
        if !t.changed {
            return;
        }
    }
}

fn learn(t: &Tables<'_>) -> (Learned, Vec<Job>) {
    let mut groups: Map<String, (Vec<usize>, Vec<Copy>)> = Map::default();
    for (name, at) in &t.groups {
        let mut counts: Vec<usize> =
            at.iter().map(|&i| t.program.fns[i as usize].params.len()).collect();
        counts.sort_unstable();
        counts.dedup();
        groups.insert(name.to_string(), (counts, Vec::new()));
    }
    let mut jobs = Vec::new();
    let widened = |v: &Variant<'_>| t.wider.contains_key(v);
    for (n, v) in t.met.iter().enumerate().filter(|(_, v)| !widened(v)) {
        let name = match v.mask {
            0 => Name::new(v.name),
            // the compiler's numbering of a second copy, which a reader is
            // never shown
            _ => Name::new(&crate::ast::numbered(v.name, n as u32 + 2)),
        };
        let does = t.does[v];
        for &at in &t.groups[v.name] {
            let at = at as usize;
            if t.program.fns[at].params.len() == v.arity {
                jobs.push(Job { at, mask: v.mask, name: name.clone() });
            }
        }
        let held = groups.get_mut(v.name).expect("a variant is of a group");
        held.1.push(Copy { arity: v.arity, mask: v.mask, name, does });
    }
    for v in t.wider.keys() {
        let mask = t.settled_on(v.name, v.arity, v.mask);
        let held = groups.get_mut(v.name).expect("a variant is of a group");
        if let Some(to) = held.1.iter().find(|c| c.arity == v.arity && c.mask == mask) {
            let (name, does) = (to.name.clone(), to.does);
            held.1.push(Copy { arity: v.arity, mask: v.mask, name, does });
        }
    }
    let mut slots: Map<String, u64> = Map::default();
    for ty in t.types.keys() {
        slots.insert(ty.to_string(), 0);
    }
    for (ty, k) in &t.slots {
        *slots.get_mut(*ty).expect("a slot is of a type") |= 1 << (*k).min(63);
    }
    let fields = t.fields.iter().map(|f| f.to_string()).collect();
    (Learned { groups, slots, fields, loose: t.loose.clone() }, jobs)
}

/// A step of a body on its way to being written: a pure statement, or an
/// effect to run and the name its answer takes.
enum Step {
    Pure(Stmt),
    Run { name: Name, what: Expr },
}

struct Writer<'l> {
    learned: &'l Learned,
    /// The group, count and mask of the copy being written, where it is one.
    here: Option<(String, usize, u64)>,
    next: usize,
    diags: Vec<Diagnostic>,
    /// Whether calling the last function written out does IO itself. One that
    /// only answers a function that does is no work to put off.
    works: bool,
}

type Names = Vec<(Name, Acts)>;

/// A node the pass writes stands where the call it serves does. The analyses
/// after this one tell nodes apart by place, so each kind carries a mark in
/// the high byte of its column, which a diagnostic takes off.
const ON_LAMBDA: u32 = 1;

fn marked(at: Span, mark: u32) -> Span {
    Span { line: at.line, col: at.col & crate::diag::COLUMN | mark << 24 }
}

fn ident(name: Name, at: Span) -> Expr {
    Expr::Ident(name, at, Resolution::default())
}

/// `what .> (name -> then)`, where `at` is the effect whose answer `name` is.
fn bound(what: Expr, name: Name, then: Expr, at: Span) -> Expr {
    let at = marked(at, ON_LAMBDA);
    let step = Expr::Lambda {
        params: vec![(name.as_str().to_string(), at)],
        body: Box::new(then),
        span: at,
    };
    Expr::App { head: Box::new(step), args: vec![what], span: at, piped: true }
}

/// A body as one expression.
fn single(mut stmts: Vec<Stmt>, at: Span) -> Expr {
    match stmts.as_slice() {
        [Stmt::Expr(_)] => match stmts.pop() {
            Some(Stmt::Expr(e)) => e,
            _ => unreachable!(),
        },
        _ => Expr::Block(stmts, at),
    }
}

fn is_if(head: &Expr) -> bool {
    matches!(head, Expr::Ident(n, ..) if matches!(n.as_str(), "if" | "builtin_if"))
}

/// Folds the steps of a body into statements: pure ones where they stand, and
/// each effect bound to the rest. Effects whose answers nobody named chain
/// one after another, so a hundred lines are a hundred links and not a
/// hundred nested functions.
fn assembled(steps: Vec<Step>, tail: Expr, at: Span) -> Vec<Stmt> {
    let mut after: Vec<Stmt> = vec![Stmt::Expr(tail)];
    let mut steps = steps.into_iter().rev().peekable();
    while let Some(step) = steps.next() {
        let (name, what) = match step {
            Step::Pure(s) => {
                after.insert(0, s);
                continue;
            }
            Step::Run { name, what } => (name, what),
        };
        let mut above = Vec::new();
        while matches!(steps.peek(), Some(Step::Run { name, .. }) if name.as_str() == "_") {
            let Some(Step::Run { what, .. }) = steps.next() else { unreachable!() };
            above.push(what);
        }
        let mut last = what.span();
        let chain = match above.pop() {
            None => what,
            Some(first) => {
                last = first.span();
                let mut chain = first;
                above.insert(0, what);
                while let Some(next) = above.pop() {
                    let at = next.span();
                    chain = bound(chain, Name::new("_"), next, last);
                    last = at;
                }
                chain
            }
        };
        // `x = f y` and then `x` is `f y`
        let same = match after.as_slice() {
            [Stmt::Expr(Expr::Ident(n, ..))] => *n == name,
            _ => false,
        };
        after = vec![Stmt::Expr(match same {
            true => chain,
            false => {
                let rest = single(std::mem::take(&mut after), marked(at, ON_LAMBDA));
                bound(chain, name, rest, last)
            }
        })];
    }
    after
}

impl Writer<'_> {
    fn local(env: &Names, name: &str) -> Option<Acts> {
        env.iter().rev().find(|(n, _)| n.as_str() == name).map(|(_, a)| *a)
    }

    fn fresh(&mut self) -> Name {
        self.next += 1;
        Name::new(&format!("{RAN}{}", self.next))
    }

    fn decl(&mut self, decl: &mut FnDecl, job: &Job) {
        let mut env: Names = Vec::new();
        for (k, p) in decl.params.iter().enumerate() {
            self.bind(p, k < 64 && job.mask >> k & 1 == 1, &mut env);
        }
        let before = self.diags.len();
        let stmts = std::mem::take(&mut decl.body);
        let (body, io) = self.body(stmts, &mut env, decl.span);
        decl.body = body;
        if decl.params.is_empty() && io && !runs(&decl.name) {
            let name = crate::ast::spoken(crate::ast::bare_name(&decl.name)).into_owned();
            self.diags.push(Diagnostic::new(
                "io",
                format!(
                    "`{name}` does IO, and a constant is worked out once: a function does it \
                     each time it is called, `fn {name} ()`"
                ),
                decl.span,
            ));
        }
        for d in &mut self.diags[before..] {
            d.file.get_or_insert_with(|| decl.file.clone());
        }
        // a copy of a declaration repeats what the declaration was told
        if job.mask != 0 && decl.synthetic {
            self.diags.truncate(before);
        }
    }

    fn bind(&self, p: &Pattern, acts: Acts, env: &mut Names) {
        match p {
            Pattern::Var(n, _) => env.push((n.clone(), acts)),
            Pattern::Annotated { name, .. } => env.push((name.clone(), acts)),
            Pattern::Ctor { ty, fields, whole } => {
                if let Some(w) = whole {
                    env.push((w.0.clone(), acts));
                }
                let slots = self.learned.slots.get(ty.as_str()).copied();
                for (k, f) in fields.iter().enumerate() {
                    let held = slots.map_or(acts, |s| s >> k.min(63) & 1 == 1);
                    self.bind(f, held, env);
                }
            }
            Pattern::Keyed { entries, .. } => {
                for e in entries {
                    let held = acts || self.learned.fields.contains(&e.field);
                    env.push((Name::new(&e.bind_name), held));
                }
            }
            _ => {}
        }
    }

    /// A body with its effects bound, and whether it does IO. A body answers a
    /// plain value as it is: a bind hands one on without running anything.
    fn body(&mut self, stmts: Vec<Stmt>, env: &mut Names, at: Span) -> (Vec<Stmt>, bool) {
        let floor = env.len();
        let mut steps = Vec::new();
        let last = stmts.len().saturating_sub(1);
        let mut tail = None;
        for (i, s) in stmts.into_iter().enumerate() {
            match s {
                Stmt::Bind { pattern, expr } => {
                    let (e, d) = self.raw(expr, env, &mut steps);
                    self.bind(&pattern, d.answers, env);
                    // `_ = f x` runs `f x` and says that its answer is not read
                    match (d.io, pattern) {
                        (false, Pattern::Wildcard(at)) => self.diags.push(never_read(at)),
                        (false, pattern) => steps.push(Step::Pure(Stmt::Bind { pattern, expr: e })),
                        (true, Pattern::Wildcard(_)) => {
                            steps.push(Step::Run { name: self.fresh(), what: e });
                        }
                        (true, Pattern::Var(name, _)) => steps.push(Step::Run { name, what: e }),
                        (true, pattern) => {
                            let name = self.fresh();
                            let expr = ident(name.clone(), e.span());
                            steps.push(Step::Run { name, what: e });
                            steps.push(Step::Pure(Stmt::Bind { pattern, expr }));
                        }
                    }
                }
                Stmt::Expr(e) if i < last => {
                    let (at, unknown) = (e.span(), Self::calls_a_local(&e, env));
                    let before = steps.len();
                    let (e, d) = self.raw(e, env, &mut steps);
                    match d.io {
                        true => steps.push(Step::Run { name: Name::new("_"), what: e }),
                        // a function handed to this one may do IO elsewhere
                        false if unknown || steps.len() > before => {}
                        false => self.diags.push(never_read(at)),
                    }
                }
                Stmt::Expr(Expr::Guard { cond, early, rest, span }) => {
                    let cond = self.value(*cond, env, &mut steps).0;
                    let soon_at = early.span();
                    let soon = self.body(vec![Stmt::Expr(*early)], env, soon_at);
                    let late = self.body(rest.to_vec(), env, span);
                    let io = soon.1 | late.1;
                    let guard = Expr::Guard {
                        cond: Box::new(cond),
                        early: Box::new(single(soon.0, soon_at)),
                        rest: Rest::new(late.0),
                        span,
                    };
                    tail = Some((guard, io));
                }
                Stmt::Expr(e) => {
                    let (e, d) = self.raw(e, env, &mut steps);
                    tail = Some((e, d.io));
                }
            }
        }
        env.truncate(floor);
        let ran = steps.iter().any(|s| matches!(s, Step::Run { .. }));
        let Some((tail, tail_io)) = tail else {
            // a body that ends in a binding has no answer, which the check
            // says; what is written here only has to reach it
            let stmts = steps
                .into_iter()
                .map(|s| match s {
                    Step::Pure(s) => s,
                    Step::Run { name, what } => {
                        Stmt::Bind { pattern: Pattern::Var(name, what.span()), expr: what }
                    }
                })
                .collect();
            return (stmts, ran);
        };
        (assembled(steps, tail, at), ran | tail_io)
    }

    fn calls_a_local(e: &Expr, env: &Names) -> bool {
        match e {
            Expr::App { head, .. } => match head.as_ref() {
                Expr::Ident(n, ..) => Self::local(env, n.as_str()).is_some(),
                _ => true,
            },
            _ => false,
        }
    }

    /// An expression as a value: an effect is run and its answer named.
    fn value(&mut self, e: Expr, env: &mut Names, steps: &mut Vec<Step>) -> (Expr, Acts) {
        let (e, d) = self.raw(e, env, steps);
        if !d.io {
            return (e, d.answers);
        }
        let name = self.fresh();
        let at = e.span();
        steps.push(Step::Run { name: name.clone(), what: e });
        (ident(name, at), d.answers)
    }

    /// An expression with every effect inside it run. One that does IO
    /// itself is answered as the effect, for the caller to run or to end on.
    fn raw(&mut self, e: Expr, env: &mut Names, steps: &mut Vec<Step>) -> (Expr, Does) {
        let pure = |answers| Does { io: false, answers };
        match e {
            Expr::Int(..) | Expr::Float(..) | Expr::Bytes(..) => (e, pure(false)),
            Expr::Str(parts, at) => {
                let mut out = Vec::with_capacity(parts.len());
                for p in parts {
                    out.push(match p {
                        TemplatePart::Interp(inner) => {
                            TemplatePart::Interp(self.value(inner, env, steps).0)
                        }
                        lit => lit,
                    });
                }
                (Expr::Str(out, at), pure(false))
            }
            Expr::Ident(name, at, r) => self.named(name, at, r, env),
            Expr::Partial(name, at) => {
                let (e, d) = self.named(name, at, Resolution::default(), env);
                let Expr::Ident(name, ..) = e else { unreachable!() };
                (Expr::Partial(name, at), pure(d.answers))
            }
            Expr::Lambda { params, body, span } => {
                let floor = env.len();
                for (k, (name, _)) in params.iter().enumerate() {
                    let acts = self.learned.loose.contains(&(params.len(), k));
                    env.push((Name::new(name), acts));
                }
                let at = body.span();
                let stmts = match *body {
                    Expr::Block(stmts, _) => stmts,
                    e => vec![Stmt::Expr(e)],
                };
                let answers = match stmts.last() {
                    Some(Stmt::Expr(e)) => self.holds(e, env),
                    _ => false,
                };
                let (stmts, io) = self.body(stmts, env, at);
                env.truncate(floor);
                self.works = io;
                (
                    Expr::Lambda { params, body: Box::new(single(stmts, at)), span },
                    pure(io | answers),
                )
            }
            Expr::Block(stmts, at) => {
                let answers = match stmts.last() {
                    Some(Stmt::Expr(e)) => self.holds(e, env),
                    _ => false,
                };
                let (stmts, io) = self.body(stmts, env, at);
                (Expr::Block(stmts, at), Does { io, answers })
            }
            Expr::App { head, args, span, piped } => {
                self.call(*head, args, span, piped, env, steps)
            }
            Expr::List(items, at) => {
                let mut acts = false;
                let mut out = Vec::with_capacity(items.len());
                for i in items {
                    let (i, a) = self.value(i, env, steps);
                    acts |= a;
                    out.push(i);
                }
                (Expr::List(out, at), pure(acts))
            }
            Expr::MapLit(pairs, at) => {
                let mut acts = false;
                let mut out = Vec::with_capacity(pairs.len());
                for (k, v) in pairs {
                    let (v, a) = self.value(v, env, steps);
                    acts |= a;
                    out.push((k, v));
                }
                (Expr::MapLit(out, at), pure(acts))
            }
            Expr::Field { base, name, span } => {
                let base = Box::new(self.value(*base, env, steps).0);
                let acts = self.learned.fields.contains(&name);
                (Expr::Field { base, name, span }, pure(acts))
            }
            Expr::Index { base, index, span } => {
                let (base, acts) = self.value(*base, env, steps);
                let index = Box::new(self.value(*index, env, steps).0);
                (Expr::Index { base: Box::new(base), index, span }, pure(acts))
            }
            Expr::BinOp { op, lhs, rhs, span } => {
                let lhs = Box::new(self.value(*lhs, env, steps).0);
                let rhs = Box::new(self.value(*rhs, env, steps).0);
                (Expr::BinOp { op, lhs, rhs, span }, pure(false))
            }
            Expr::Upcast { expr, ty, span } => {
                let (e, acts) = self.value(*expr, env, steps);
                (Expr::Upcast { expr: Box::new(e), ty, span }, pure(acts))
            }
            Expr::Join { .. } | Expr::Guard { .. } => (e, pure(false)),
        }
    }

    /// Whether the value of an expression not yet rewritten acts.
    fn holds(&self, e: &Expr, env: &Names) -> Acts {
        match e {
            Expr::Ident(name, ..) => Self::local(env, name.as_str()).unwrap_or(false),
            Expr::Lambda { .. } | Expr::Partial(..) => true,
            _ => false,
        }
    }

    fn loose_mask(&self, arity: usize) -> u64 {
        (0..arity.min(64))
            .filter(|k| self.learned.loose.contains(&(arity, *k)))
            .fold(0, |m, k| m | 1 << k)
    }

    /// The copy of a group for these arguments, and what it does. A group
    /// nobody woke is as it was declared, and pure.
    fn copy(&self, name: &str, arity: usize, mut mask: u64) -> Option<(&Name, Does)> {
        if let Some((_, _, held)) = self.here.as_ref().filter(|(n, a, _)| n == name && *a == arity)
        {
            mask |= held;
        }
        let (_, copies) = self.learned.groups.get(name)?;
        let found = copies.iter().find(|c| c.arity == arity && c.mask == mask)?;
        Some((&found.name, found.does))
    }

    fn named(&mut self, name: Name, at: Span, r: Resolution, env: &Names) -> (Expr, Does) {
        if let Some(answers) = Self::local(env, name.as_str()) {
            return (Expr::Ident(name, at, r), Does { io: false, answers });
        }
        let Some((counts, _)) = self.learned.groups.get(name.as_str()) else {
            let does = match acts_when_named(name.as_str()) {
                true => Does { io: true, answers: false },
                false => Does { io: false, answers: effect(name.as_str()) },
            };
            return (Expr::Ident(name, at, r), does);
        };
        let mut does = Does::default();
        let mut to = name.clone();
        let mut works = false;
        for &arity in counts {
            if let Some((copy, d)) = self.copy(name.as_str(), arity, self.loose_mask(arity)) {
                to = copy.clone();
                works |= d.io;
                match arity {
                    0 => does = d,
                    _ => does.answers |= d.io | d.answers,
                }
            }
        }
        self.works = works;
        (Expr::Ident(to, at, r), does)
    }

    fn call(
        &mut self,
        head: Expr,
        args: Vec<Expr>,
        span: Span,
        piped: bool,
        env: &mut Names,
        steps: &mut Vec<Step>,
    ) -> (Expr, Does) {
        if is_if(&head) && args.len() == 3 {
            return self.choice(head, args, span, env, steps);
        }
        let written = |name: &Name| Self::local(env, name.as_str()).is_none();
        let known = match &head {
            Expr::Ident(name, ..) if written(name) => Some((name.clone(), false)),
            Expr::Partial(name, _) if written(name) => Some((name.clone(), true)),
            _ => None,
        };
        let kept = matches!(head, Expr::Partial(..));
        let (head, head_acts) = match known {
            Some(_) => (head, false),
            None => self.value(head, env, steps),
        };
        let mut mask = 0u64;
        let mut out = Vec::with_capacity(args.len());
        let mut first = None;
        for (k, a) in args.into_iter().enumerate() {
            let at = a.span();
            self.works = true;
            let (a, acts) = self.value(a, env, steps);
            if acts && k < 64 {
                mask |= 1 << k;
                if self.works {
                    first.get_or_insert(at);
                }
            }
            out.push(a);
        }
        let with =
            |head: Expr, args: Vec<Expr>| Expr::App { head: Box::new(head), args, span, piped };
        let Some((name, partial)) = known else {
            let does = Does { io: head_acts && !kept, answers: head_acts | (mask != 0) };
            return (with(head, out), does);
        };
        let n = out.len();
        if let Some(field) = crate::ast::getter_field(name.as_str()) {
            let answers = self.learned.fields.contains(field);
            return (with(head, out), Does { io: false, answers });
        }
        if let Some((counts, _)) = self.learned.groups.get(name.as_str()) {
            if let Some(at) = first.filter(|_| LAZY.contains(&name.as_str())) {
                let name = name.as_str();
                self.diags.push(Diagnostic::new(
                    "io",
                    format!(
                        "`{name}` runs an item when somebody reads it, so IO in it would happen \
                         at a moment nobody wrote — `list/each` runs every item now, in order, \
                         and answers what each one gave"
                    ),
                    at,
                ));
            }
            let mut does = Does::default();
            let mut to = name.clone();
            let mut works = mask != 0;
            for &arity in counts {
                let fits = match partial {
                    true => arity >= n,
                    false => arity == n,
                };
                let Some((copy, d)) = self.copy(name.as_str(), arity, mask).filter(|_| fits) else {
                    continue;
                };
                to = copy.clone();
                works |= d.io;
                match partial {
                    true => does.answers |= d.io | d.answers | (mask != 0),
                    false => does = d,
                }
            }
            self.works = works;
            let head = match head {
                Expr::Ident(_, at, r) => Expr::Ident(to, at, r),
                Expr::Partial(_, at) => Expr::Partial(to, at),
                other => other,
            };
            return (with(head, out), does);
        }
        if self.learned.slots.contains_key(name.as_str()) {
            return (with(head, out), Does::default());
        }
        if name.as_str() == "builtin_beside" && n == 2 && !partial {
            // both run at once, each a function of `()`
            let mut sides = out.into_iter().map(|f| {
                let at = f.span();
                Expr::App {
                    head: Box::new(f),
                    args: vec![ident(Name::new("done"), at)],
                    span: at,
                    piped: false,
                }
            });
            let (lhs, rhs) = (sides.next().expect("two sides"), sides.next().expect("two sides"));
            let join = Expr::Join { lhs: Box::new(lhs), rhs: Box::new(rhs), span };
            return (join, Does { io: true, answers: false });
        }
        let acts = effect(name.as_str());
        match partial {
            true => (with(head, out), Does { io: false, answers: acts | (mask != 0) }),
            false => (with(head, out), Does { io: acts, answers: mask != 0 }),
        }
    }

    /// `if`: the condition is asked, and an arm runs only when it is chosen.
    fn choice(
        &mut self,
        head: Expr,
        args: Vec<Expr>,
        span: Span,
        env: &mut Names,
        steps: &mut Vec<Step>,
    ) -> (Expr, Does) {
        let mut args = args.into_iter();
        let cond = self.value(args.next().expect("a condition"), env, steps).0;
        let mut does = Does::default();
        let mut out = vec![cond];
        for arm in args {
            let at = arm.span();
            does.answers |= self.holds(&arm, env);
            let stmts = match arm {
                Expr::Block(stmts, _) => stmts,
                e => vec![Stmt::Expr(e)],
            };
            let (stmts, io) = self.body(stmts, env, at);
            does.io |= io;
            out.push(single(stmts, at));
        }
        (Expr::App { head: Box::new(head), args: out, span, piped: false }, does)
    }
}
