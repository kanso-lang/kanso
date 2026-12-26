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
//! does IO when `f` does and not otherwise. Every function value carries two
//! bits, whether calling it may do IO and whether what it answers may act in
//! its turn, and a group handed a value with either is compiled apart for
//! those arguments. A program that folds with `print` once still folds
//! everything else with the loop it had.
//!
//! The bits cover what a value holds as well as what it is: a list of
//! functions has them when one of them does. A record's are kept on the field,
//! since a program reads the field by name.

use crate::ast::{Expr, FnDecl, Pattern, Program, Resolution, Rest, Stmt, TemplatePart};
use crate::diag::{Diagnostic, Span};
use crate::hash::Map;
use crate::name::Name;

mod alike;
mod handed;

/// The bound value of an IO call the program did not name. Source names are
/// lowercase, so it collides with nothing.
pub(crate) const RAN: &str = "Ran_";

/// Handed a function that does IO, each of these would run it when somebody
/// read an item, at a moment nobody wrote. Each is with the count it calls the
/// function with, since a name of several counts may do IO at another.
const LAZY: [(&str, usize); 6] = [
    ("list/iterate", 1),
    ("list/map", 1),
    ("list/reject", 1),
    ("list/select", 1),
    ("list/sort_by", 1),
    ("list/tie", 2),
];

fn lazy(name: &str) -> Option<usize> {
    LAZY.iter().find(|(lazy, _)| *lazy == name).map(|(_, count)| *count)
}

/// What a value may do, joined with `|`: `RUNS` where calling it, or calling
/// something it holds, does IO, and `GIVES` where what that call answers acts
/// in its turn.
type Acts = u8;

const PURE: Acts = 0;
const RUNS: Acts = 1;
const GIVES: Acts = 2;
/// Nothing is known but that IO may come of it, however often it is called.
const ANYTHING: Acts = RUNS | GIVES;

/// The arguments that act, two bits each, for as many as a word holds.
type Mask = u64;
const MASKED: usize = 32;

fn at_place(k: usize, acts: Acts) -> Mask {
    match k < MASKED {
        true => Mask::from(acts) << (2 * k),
        false => 0,
    }
}

fn in_mask(mask: Mask, k: usize) -> Acts {
    match k < MASKED {
        true => (mask >> (2 * k)) as Acts & ANYTHING,
        false => PURE,
    }
}

/// What every argument in the mask may do, taken together.
fn all_of(mask: Mask) -> Acts {
    (0..MASKED).fold(PURE, |acts, k| acts | in_mask(mask, k))
}

/// One group compiled for one choice of the arguments that act.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Variant<'a> {
    name: &'a str,
    arity: usize,
    mask: Mask,
}

/// What calling a variant does: whether it does IO, and whether what it
/// answers acts.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Does {
    io: bool,
    answers: Acts,
}

impl Does {
    fn pure(answers: Acts) -> Does {
        Does { io: false, answers }
    }

    /// What a function whose body does this may do.
    fn as_function(self) -> Acts {
        let runs = if self.io { RUNS } else { PURE };
        runs | if self.answers != PURE { GIVES } else { PURE }
    }

    /// What calling a value that may do `acts` does.
    fn calling(acts: Acts) -> Does {
        let answers = if acts & GIVES != 0 { ANYTHING } else { PURE };
        Does { io: acts & RUNS != 0, answers }
    }
}

struct Tables<'a> {
    program: &'a Program,
    /// Every declaration of a name, by index.
    groups: &'a Map<&'a str, Vec<u32>>,
    /// The declarations worth reading: those that reach an effect or a field
    /// that holds one. The rest are pure whatever this pass learns.
    active: Vec<bool>,
    does: Map<Variant<'a>, Does>,
    /// The variants in the order they were met, which numbers the copies.
    met: Vec<Variant<'a>>,
    /// Each variant's place among them, and the ones to read again.
    places: Map<Variant<'a>, u32>,
    stale: Vec<bool>,
    again: Vec<u32>,
    /// The variants whose last reading stood on a fact, and the one being
    /// read now.
    stood_on: Map<Fact<'a>, Vec<u32>>,
    reading: Option<u32>,
    /// Whether a variant's last reading came on any IO, and the copies it
    /// calls. One that came on none reads as its declaration does, if what it
    /// calls does too.
    acted: Vec<bool>,
    calls: Vec<Vec<u32>>,
    /// A record's fields that hold a value which acts, by type and position,
    /// and the same fields by name.
    slots: Map<(&'a str, usize), Acts>,
    fields: Map<&'a str, Acts>,
    /// The arguments a call of an unknown function has handed a value that
    /// acts, by the call's count and the argument's place.
    loose: Map<(usize, usize), Acts>,
    types: Map<&'a str, usize>,
    changed: bool,
    /// A copy's mask, and the wider one it is compiled under instead.
    wider: Map<Variant<'a>, Mask>,
    /// The copy being read, where it is one.
    here: Option<Variant<'a>>,
}

/// Something learned that a reading stood on: what a variant does, what a
/// type's fields or a field of a name may hold, and what an unknown caller
/// hands a function of a count.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Fact<'a> {
    Does(Variant<'a>),
    Slots(&'a str),
    Field(&'a str),
    Loose(usize),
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

/// What a builtin's name may do as a value.
fn builtin_acts(name: &str) -> Acts {
    if effect(name) {
        RUNS
    } else {
        PURE
    }
}

/// What a builtin's answer may do, given what it was handed.
fn handed_on(name: &str, mask: Mask) -> Acts {
    match mask != 0 && crate::infer::may_hand_on(name) {
        true => all_of(mask),
        false => PURE,
    }
}

/// A lazy step handed a function that does IO is refused, and is read as though
/// it had been handed a pure one, so that the refusal is the only one.
fn refused_apart(name: &str, handed: usize, mask: Mask) -> Mask {
    match lazy(name) {
        Some(_) => mask & !at_place(handed.saturating_sub(1), RUNS),
        None => mask,
    }
}

/// Adds to what is known of a key, and says whether that was news.
fn widen<K: std::hash::Hash + Eq>(known: &mut Map<K, Acts>, key: K, acts: Acts) -> bool {
    let held = known.entry(key).or_insert(PURE);
    let before = *held;
    *held |= acts;
    *held != before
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
    /// The declared names: any other this pass does not know is a local.
    groups: &'a Map<&'a str, Vec<u32>>,
    names: Map<&'a str, Vec<u32>>,
    fields: Map<&'a str, Vec<u32>>,
    /// Where a name is read as a value, not called: whoever it reaches may
    /// hand it work.
    values: Map<&'a str, Vec<u32>>,
    /// Where a lambda of each count is written, which is as open.
    lambdas: Map<usize, Vec<u32>>,
    /// The declarations with a line, above the last of some body, that binds
    /// no name.
    bare: Vec<u32>,
}

/// Drops each declaration past the first `own` that nothing kept mentions.
pub(crate) fn keep_reached(program: &mut Program, own: usize) {
    if program.fns.len() == own {
        return;
    }
    let mut kept = vec![true; own];
    kept.resize(program.fns.len(), false);
    let groups = grouped(program);
    let written = mentions(program, &groups);
    while let Some(at) = (own..kept.len()).find(|&i| {
        let by = written.names.get(program.fns[i].name.as_str());
        !kept[i] && by.is_some_and(|by| by.iter().any(|&d| kept[d as usize]))
    }) {
        kept[at] = true;
    }
    let mut at = 0;
    program.fns.retain(|_| {
        at += 1;
        kept[at - 1]
    });
}

/// Every declaration of a name, by index.
fn grouped(program: &Program) -> Map<&str, Vec<u32>> {
    let mut groups: Map<&str, Vec<u32>> = Map::default();
    for (i, f) in program.fns.iter().enumerate() {
        groups.entry(f.name.as_str()).or_default().push(i as u32);
    }
    groups
}

fn mentions<'a>(program: &'a Program, groups: &'a Map<&'a str, Vec<u32>>) -> Mentions<'a> {
    let mut out = Mentions {
        groups,
        names: Map::default(),
        fields: Map::default(),
        values: Map::default(),
        lambdas: Map::default(),
        bare: Vec::new(),
    };
    fn note<K: std::hash::Hash + Eq>(map: &mut Map<K, Vec<u32>>, name: K, at: u32) {
        let held = map.entry(name).or_default();
        if held.last() != Some(&at) {
            held.push(at);
        }
    }
    fn name<'a>(name: &'a str, at: u32, called: bool, out: &mut Mentions<'a>) {
        let declared = out.groups.contains_key(name);
        if declared || effect(name) {
            note(&mut out.names, name, at);
        }
        if declared && !called {
            note(&mut out.values, name, at);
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
            Expr::Ident(n, ..) | Expr::Partial(n, _) => name(n.as_str(), at, false, out),
            Expr::App { head, args, .. } => {
                match head.as_ref() {
                    Expr::Ident(n, ..) => name(n.as_str(), at, true, out),
                    head => expr(head, at, out),
                }
                args.iter().for_each(|a| expr(a, at, out));
                return;
            }
            Expr::Lambda { params, .. } => note(&mut out.lambdas, params.len(), at),
            Expr::Field { name, .. } => note(&mut out.fields, name.as_str(), at),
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
        for (i, s) in stmts.iter().enumerate() {
            let bare = match s {
                Stmt::Bind { pattern: p, .. } => {
                    pattern(p, at, out);
                    matches!(p, Pattern::Wildcard(_))
                }
                Stmt::Expr(_) => i + 1 < stmts.len(),
            };
            if bare && out.bare.last() != Some(&at) {
                out.bare.push(at);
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
    /// Notes that the variant being read stands on this.
    fn stands_on(&mut self, fact: Fact<'a>) {
        let Some(k) = self.reading else { return };
        let on = self.stood_on.entry(fact).or_default();
        if on.last() != Some(&k) {
            on.push(k);
        }
    }

    /// Has each variant that stood on this read again.
    fn learned(&mut self, fact: Fact<'a>) {
        for k in self.stood_on.remove(&fact).unwrap_or_default() {
            self.read_again(k);
        }
    }

    fn read_again(&mut self, k: u32) {
        if !std::mem::replace(&mut self.stale[k as usize], true) {
            self.again.push(k);
        }
    }

    /// Marks what mentions `decl`'s name, and what mentions those, as worth
    /// reading.
    fn wake(&mut self, seen: &Mentions<'a>, mut queue: Vec<u32>) {
        while let Some(at) = queue.pop() {
            if std::mem::replace(&mut self.active[at as usize], true) {
                continue;
            }
            self.changed = true;
            let decl = &self.program.fns[at as usize];
            let name = decl.name.as_str();
            let v = Variant { name, arity: decl.params.len(), mask: 0 };
            self.learned(Fact::Does(v));
            if let Some(&k) = self.places.get(&v) {
                self.read_again(k);
            }
            queue.extend(seen.names.get(name).into_iter().flatten());
        }
    }

    /// The mask a copy is compiled under. A loop that hands itself a value
    /// which acts, where its caller handed one that does not, is one copy and
    /// not two, so that what the later passes learn of a loop's own counter
    /// stays true of it.
    fn settled_on(&self, name: &'a str, arity: usize, mut mask: Mask) -> Mask {
        while let Some(&wider) = self.wider.get(&Variant { name, arity, mask }) {
            mask = wider;
        }
        mask
    }

    fn variant(&mut self, name: &'a str, arity: usize, mut mask: Mask) -> Does {
        if let Some(here) = self.here.filter(|h| h.name == name && h.arity == arity) {
            let own = self.settled_on(name, arity, here.mask);
            if mask & !own != 0 {
                let narrow = Variant { mask: own, ..here };
                self.wider.insert(narrow, own | mask);
                self.learned(Fact::Does(narrow));
                self.changed = true;
            }
            mask |= own;
        }
        let v = Variant { name, arity, mask: self.settled_on(name, arity, mask) };
        let mask = v.mask;
        self.stands_on(Fact::Does(v));
        if let Some(d) = self.does.get(&v) {
            let d = *d;
            self.calls_copy(v);
            return d;
        }
        if mask == 0 {
            // a group nothing woke is pure, and needs no entry
            let woken = self.groups[name].iter().any(|&i| self.active[i as usize]);
            if !woken {
                return Does::default();
            }
        }
        self.does.insert(v, Does::default());
        let k = self.met.len() as u32;
        self.met.push(v);
        self.places.insert(v, k);
        self.stale.push(false);
        self.acted.push(false);
        self.calls.push(Vec::new());
        self.read_again(k);
        self.calls_copy(v);
        self.changed = true;
        Does::default()
    }

    fn calls_copy(&mut self, v: Variant<'a>) {
        if let Some(k) = self.reading.filter(|_| v.mask != 0) {
            let to = self.places[&v];
            self.calls[k as usize].push(to);
        }
    }

    fn holds(&mut self, ty: &'a str, at: usize, acts: Acts) {
        if widen(&mut self.slots, (ty, at), acts) {
            if let Some(&i) = self.types.get(ty) {
                if let Some((field, ..)) = self.program.types[i].fields.get(at) {
                    widen(&mut self.fields, field.as_str(), acts);
                    self.learned(Fact::Field(field.as_str()));
                }
            }
            self.learned(Fact::Slots(ty));
            self.changed = true;
        }
    }

    fn field(&mut self, name: &'a str) -> Acts {
        self.stands_on(Fact::Field(name));
        self.fields.get(name).copied().unwrap_or(PURE)
    }

    /// The names a pattern binds, `acts` being the value it takes apart.
    fn bind(&mut self, p: &'a Pattern, acts: Acts, env: &mut Env<'a>) {
        match p {
            Pattern::Var(n, _) => env.push((n.as_str(), acts)),
            Pattern::Annotated { name, .. } => env.push((name.as_str(), acts)),
            Pattern::Ctor { ty, fields, whole } => {
                if let Some(w) = whole {
                    env.push((w.0.as_str(), acts));
                }
                let known = self.types.contains_key(ty.as_str());
                if known {
                    self.stands_on(Fact::Slots(ty.as_str()));
                }
                for (k, f) in fields.iter().enumerate() {
                    let held = match known {
                        true => self.slots.get(&(ty.as_str(), k)).copied().unwrap_or(PURE),
                        false => acts,
                    };
                    self.bind(f, held, env);
                }
            }
            Pattern::Keyed { entries, .. } => {
                for e in entries {
                    let held = acts | self.field(e.field.as_str());
                    env.push((e.bind_name.as_str(), held));
                }
            }
            _ => {}
        }
    }

    /// Reads one variant again, and those that stood on what it did when it
    /// does more.
    fn read(&mut self, k: u32) {
        let v = self.met[k as usize];
        if self.wider.contains_key(&v) {
            return;
        }
        self.reading = Some(k);
        self.acted[k as usize] = false;
        self.calls[k as usize].clear();
        self.here = Some(v).filter(|v| v.mask != 0);
        let mut found = Does::default();
        let mut env: Env<'a> = Vec::new();
        for &at in &self.groups[v.name] {
            let decl = &self.program.fns[at as usize];
            if decl.params.len() != v.arity || (v.mask == 0 && !self.active[at as usize]) {
                continue;
            }
            env.clear();
            for (k, p) in decl.params.iter().enumerate() {
                self.bind(p, in_mask(v.mask, k), &mut env);
            }
            let does = self.body(&decl.body, &mut env);
            found.io |= does.io;
            found.answers |= does.answers;
        }
        if self.does[&v] != found {
            self.does.insert(v, found);
            self.learned(Fact::Does(v));
            self.changed = true;
        }
        self.reading = None;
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
        let does = self.look_at(e, env);
        if does.io {
            self.acts();
        }
        does
    }

    fn acts(&mut self) {
        if let Some(k) = self.reading {
            self.acted[k as usize] = true;
        }
    }

    fn look_at(&mut self, e: &'a Expr, env: &mut Env<'a>) -> Does {
        match e {
            Expr::Int(..) | Expr::Float(..) | Expr::Bytes(..) => Does::default(),
            Expr::Str(parts, _) => {
                let mut io = false;
                for p in parts {
                    if let TemplatePart::Interp(inner) = p {
                        io |= self.look(inner, env).io;
                    }
                }
                Does { io, answers: PURE }
            }
            Expr::Ident(name, ..) => self.named(name.as_str(), env),
            Expr::Partial(name, _) => {
                let named = self.named(name.as_str(), env);
                if named.io {
                    self.acts();
                }
                Does::pure(named.answers)
            }
            Expr::Lambda { params, body, .. } => {
                let floor = env.len();
                self.stands_on(Fact::Loose(params.len()));
                for (k, (name, _)) in params.iter().enumerate() {
                    let acts = self.loose.get(&(params.len(), k)).copied();
                    env.push((name.as_str(), acts.unwrap_or(PURE)));
                }
                let d = self.look(body, env);
                env.truncate(floor);
                Does::pure(d.as_function())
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
                Does { io: d.io, answers: self.field(name.as_str()) }
            }
            // an operator's answer is a number, a string or a bool
            Expr::BinOp { lhs, rhs, .. } => {
                let io = self.look(lhs, env).io | self.look(rhs, env).io;
                Does { io, answers: PURE }
            }
            Expr::Index { base, index, .. } => {
                let of = self.look(base, env);
                let io = of.io | self.look(index, env).io;
                Does { io, answers: of.answers }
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
            return Does::pure(answers);
        }
        if let Some(group) = self.groups.get(name) {
            let mut out = Does::default();
            let fns = &self.program.fns;
            // beside a function of its name, a constant is what the name means
            if group.iter().any(|&at| fns[at as usize].params.is_empty()) {
                return self.variant(name, 0, 0);
            }
            let mask = self.open_mask(group, 0);
            for &at in group {
                let arity = self.program.fns[at as usize].params.len();
                out.answers |= self.variant(name, arity, mask).as_function();
            }
            return out;
        }
        match acts_when_named(name) {
            true => Does { io: true, answers: PURE },
            false => Does::pure(builtin_acts(name)),
        }
    }

    /// What a group's name does as a value that is called with one count.
    fn called_with(&mut self, name: &'a str, count: usize) -> Option<Acts> {
        let group = self.groups.get(name)?;
        let program = self.program;
        if !group.iter().any(|&i| program.fns[i as usize].params.len() == count) {
            return None;
        }
        let mask = self.open_mask(group, 0);
        Some(self.variant(name, count, mask).as_function())
    }

    fn open_mask(&mut self, group: &[u32], held: usize) -> Mask {
        let program = self.program;
        let counts = group.iter().map(|&i| program.fns[i as usize].params.len());
        for arity in counts.clone().filter(|&arity| arity >= held) {
            self.stands_on(Fact::Loose(arity - held));
        }
        open_mask(&self.loose, counts, held)
    }

    /// A call of a value: whoever it turns out to be may be handed this work.
    fn unknown(&mut self, head: &Expr, held: Acts, count: usize, mask: Mask) -> Does {
        // a partial waits for a call that hands over the rest, however many
        let counts = match head {
            Expr::Partial(..) if mask != 0 => count + 1..=MASKED,
            _ => count..=count,
        };
        for count in counts {
            for k in 0..count.min(MASKED) {
                let acts = in_mask(mask, k);
                if acts != PURE && widen(&mut self.loose, (count, k), acts) {
                    self.learned(Fact::Loose(count));
                    self.changed = true;
                }
            }
        }
        unknown_call(head, held, mask)
    }

    fn call(&mut self, head: &'a Expr, args: &'a [Expr], env: &mut Env<'a>) -> Does {
        let mut io = false;
        let mut mask: Mask = 0;
        let step = match head {
            Expr::Ident(name, ..) if local(env, name.as_str()).is_none() => lazy(name.as_str()),
            _ => None,
        };
        for (k, a) in args.iter().enumerate() {
            let mut d = self.look(a, env);
            io |= d.io;
            if let (Some(count), Expr::Ident(name, ..)) = (step, a) {
                if k + 1 == args.len() && local(env, name.as_str()).is_none() {
                    d.answers = self.called_with(name.as_str(), count).unwrap_or(d.answers);
                }
            }
            mask |= at_place(k, d.answers);
        }
        let (name, partial) = match head {
            Expr::Ident(name, ..) if local(env, name.as_str()).is_none() => (name.as_str(), false),
            Expr::Partial(name, _) if local(env, name.as_str()).is_none() => (name.as_str(), true),
            _ => {
                let held = self.look(head, env);
                let of = self.unknown(head, held.answers, args.len(), mask);
                return Does { io: io | held.io | of.io, answers: of.answers };
            }
        };
        // a lazy step handed IO is refused where it is written
        if mask != refused_apart(name, args.len(), mask) {
            self.acts();
        }
        let mask = refused_apart(name, args.len(), mask);
        // a field read, which another module's compile wrote as a call
        if let Some(field) = crate::ast::getter_field(name) {
            return Does { io, answers: self.field(field) };
        }
        if let Some(group) = self.groups.get(name) {
            let counts = group.iter().map(|&at| self.program.fns[at as usize].params.len());
            if called_through(counts, args.len(), partial) {
                let held = self.variant(name, 0, 0).answers;
                let of = self.unknown(head, held, args.len(), mask);
                return Does { io: io | of.io, answers: of.answers };
            }
            let mut out = Does { io, answers: PURE };
            let mut seen = 0u64;
            let given = mask;
            let mask = match partial {
                true => mask | self.open_mask(group, args.len()),
                false => mask,
            };
            for &at in group {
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
                    true => out.answers |= d.as_function() | held_by_a_partial(given),
                    false => out = Does { io: out.io | d.io, answers: out.answers | d.answers },
                }
            }
            return out;
        }
        if self.types.contains_key(name) {
            for k in 0..args.len().min(MASKED) {
                let acts = in_mask(mask, k);
                if acts != PURE {
                    self.holds(name, k, acts);
                }
            }
            return Does { io, answers: PURE };
        }
        if name == "builtin_beside" && args.len() == 2 && !partial {
            return Does { io: true, answers: PURE };
        }
        match (name, args) {
            ("if" | "builtin_if", [_, _, _]) => Does { io, answers: all_of(mask >> 2) },
            _ if partial => Does { io, answers: builtin_acts(name) | held_by_a_partial(mask) },
            _ => Does { io: io | effect(name), answers: handed_on(name, mask) },
        }
    }
}

/// Whether a call by a declared name calls what a constant of the name holds,
/// since no function of the name takes what it was handed.
fn called_through(
    counts: impl Iterator<Item = usize> + Clone,
    handed: usize,
    partial: bool,
) -> bool {
    let fits = |count: usize| count == handed || partial && count > handed;
    counts.clone().any(|count| count == 0) && !counts.into_iter().any(fits)
}

/// What an unknown caller may hand a function held as a value, `held` of its
/// arguments already in it. A group of several counts is one value, so it is
/// one mask, and one copy, for all of them.
fn open_mask(
    loose: &Map<(usize, usize), Acts>,
    counts: impl Iterator<Item = usize>,
    held: usize,
) -> Mask {
    if loose.is_empty() {
        return 0;
    }
    let waiting = |arity: usize, k: usize| match loose.get(&(arity - held, k)) {
        Some(acts) if k + held < MASKED => at_place(k + held, *acts),
        _ => 0,
    };
    counts
        .filter(|&arity| arity >= held)
        .flat_map(|arity| (0..arity - held).map(move |k| waiting(arity, k)))
        .fold(0, |mask, place| mask | place)
}

/// A call of something the program does not name, a function in a local or one
/// written in place. It may run what it was handed, and may answer it.
fn unknown_call(head: &Expr, held: Acts, mask: Mask) -> Does {
    let through = held_by_a_partial(mask);
    match head {
        Expr::Partial(..) => Does::pure(held | through),
        _ => {
            let of = Does::calling(held);
            Does { io: of.io, answers: of.answers | through }
        }
    }
}

fn held_by_a_partial(mask: Mask) -> Acts {
    if mask == 0 {
        PURE
    } else {
        ANYTHING
    }
}

/// One way a group is compiled, by the arguments that act.
struct Copy {
    arity: usize,
    mask: Mask,
    name: Name,
    does: Does,
}

/// What the pass learned, in names of its own, so the program can be
/// rewritten under it.
struct Learned {
    /// Every declared name, with the counts it takes and its copies.
    groups: Map<Name, (Vec<usize>, Vec<Copy>)>,
    /// What each of a record type's fields may do.
    slots: Map<Name, Mask>,
    fields: Map<Name, Acts>,
    loose: Map<(usize, usize), Acts>,
}

/// A declaration to write: where it stands, the acting arguments it is
/// written for and the name it takes.
struct Job {
    at: usize,
    mask: Mask,
    name: Name,
}

/// Writes the binds a program's IO needs, and answers what it had to refuse.
pub fn put_in_order(program: &mut Program) -> Vec<Diagnostic> {
    ordered(program, |_, _| {})
}

/// Asks `check` about a program put in order, and hands the program back as it
/// was written. A module on its way into another program is ordered there, and
/// only the declarations this wrote are held in both forms meanwhile.
pub fn in_order_for<T>(
    program: &mut Program,
    check: impl FnOnce(&Program) -> T,
) -> (T, Vec<Diagnostic>) {
    let own = program.fns.len();
    let mut kept: Vec<(usize, FnDecl)> = Vec::new();
    let refused = ordered(program, |at, decl| kept.push((at, decl.clone())));
    let found = check(program);
    program.fns.truncate(own);
    for (at, decl) in kept {
        program.fns[at] = decl;
    }
    (found, refused)
}

/// `put_in_order`, showing `before` each declaration it is about to rewrite.
fn ordered(program: &mut Program, mut before: impl FnMut(usize, &FnDecl)) -> Vec<Diagnostic> {
    let (learned, jobs, bare) = {
        let groups = grouped(program);
        let mut t = Tables {
            program,
            groups: &groups,
            active: vec![false; program.fns.len()],
            does: Map::default(),
            met: Vec::new(),
            places: Map::default(),
            stale: Vec::new(),
            again: Vec::new(),
            stood_on: Map::default(),
            reading: None,
            acted: Vec::new(),
            calls: Vec::new(),
            slots: Map::default(),
            fields: Map::default(),
            loose: Map::default(),
            types: Map::default(),
            changed: false,
            wider: Map::default(),
            here: None,
        };
        for (i, ty) in program.types.iter().enumerate() {
            if ty.members.is_empty() {
                t.types.insert(ty.name.as_str(), i);
            }
        }
        let seen = mentions(program, &groups);
        let first: Vec<u32> = seen
            .names
            .iter()
            .filter(|(n, _)| effect(n) && !t.groups.contains_key(*n))
            .flat_map(|(_, at)| at.iter().copied())
            .collect();
        t.wake(&seen, first);
        settle(&mut t, &seen);
        let (learned, jobs) = learn(&t);
        (learned, jobs, seen.bare)
    };
    let mut w =
        Writer { learned: &learned, here: None, next: 0, diags: Vec::new(), idle: Vec::new() };
    // A body that does no IO keeps its lines as they are, and a bare one above
    // its last is a line nobody reads.
    let mut written = vec![false; program.fns.len()];
    let mut copies: Vec<FnDecl> = Vec::new();
    let mut from: Vec<usize> = Vec::new();
    // the copies first, from bodies nobody has rewritten yet
    for job in jobs.iter().filter(|j| j.mask != 0) {
        let mut decl = program.fns[job.at].clone();
        w.here = Some((std::mem::take(&mut decl.name), decl.params.len(), job.mask));
        decl.name = job.name.as_str().to_string();
        w.decl(&mut decl, job);
        copies.push(decl);
        from.push(job.at);
    }
    w.here = None;
    for job in jobs.iter().filter(|j| j.mask == 0) {
        written[job.at] = true;
        before(job.at, &program.fns[job.at]);
        w.decl(&mut program.fns[job.at], job);
    }
    let bare = bare.into_iter().map(|at| at as usize).filter(|&at| !written[at]);
    for at in bare.clone().filter(|&at| !program.fns[at].synthetic) {
        w.unread(&program.fns[at]);
    }
    w.let_off(&program.fns);
    for at in bare {
        before(at, &program.fns[at]);
        w.next = 0;
        w.name_unread(&mut program.fns[at].body);
    }
    alike::fold(&mut program.fns, &mut copies, &from, &written);
    program.fns.extend(copies);
    // a copy is told what its declaration was, and is written before it
    let place = |d: &Diagnostic| (d.file.clone(), d.span.line, d.span.col);
    w.diags.sort_by_key(place);
    w.diags.dedup_by_key(|d| (place(d), d.message.clone()));
    w.diags
}

pub fn never_read(at: Span) -> Diagnostic {
    Diagnostic::new(
        "unused",
        "this value is never used: a line above the last one binds a name or does IO".to_string(),
        at,
    )
}

/// A line that did no IO after all, as a name nobody asks for: the check still
/// reads it, and nothing works it out.
fn unasked(name: Name, e: Expr) -> Stmt {
    Stmt::Bind { pattern: Pattern::Var(name, e.span()), expr: e }
}

/// What a line above the last one is told. The parser ends an `if` that has no
/// `else` with a `()` at the place its first line starts, and a line under one
/// of those may be the answer somebody meant it to give.
fn told_unread(stmts: &[Stmt]) -> fn(Span) -> Diagnostic {
    let written = |s: &Stmt| match s {
        Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expr.span().line,
    };
    match stmts {
        [first, .., Stmt::Expr(Expr::Ident(n, at, _))]
            if n.as_str() == "done" && at.line <= written(first) =>
        {
            |at| {
                Diagnostic::new(
                    "unused",
                    "this value is never used: an `if` with no `else` answers `()`, so the lines \
                     under it do IO, and an `if` that answers a value has an `else`"
                        .to_string(),
                    at,
                )
            }
        }
        _ => never_read,
    }
}

/// Reads each variant, and again when something its reading stood on has
/// changed, until none of them learns anything.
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
        while !t.again.is_empty() {
            for k in std::mem::take(&mut t.again) {
                t.stale[k as usize] = false;
                t.read(k);
            }
        }
        let mut holding = open_to_work(t, seen);
        for n in t.fields.keys().copied().chain(t.slots.keys().map(|(ty, _)| *ty)) {
            holding.extend(seen.fields.get(n).into_iter().flatten());
        }
        t.wake(seen, holding);
        if !t.changed {
            return;
        }
    }
}

/// The declarations that keep a function an unknown caller may hand work.
/// None does until some call of an unknown function is handed any.
fn open_to_work<'a>(t: &Tables<'a>, seen: &Mentions<'a>) -> Vec<u32> {
    let mut out = Vec::new();
    if t.loose.is_empty() {
        return out;
    }
    for (count, _) in t.loose.keys() {
        out.extend(seen.lambdas.get(count).into_iter().flatten());
    }
    for (name, at) in &seen.values {
        let Some(group) = t.groups.get(name) else { continue };
        let counts = |&i: &u32| t.program.fns[i as usize].params.len();
        // a partial is left waiting for fewer than its group takes
        if group.iter().map(counts).any(|n| t.loose.keys().any(|(count, _)| *count <= n)) {
            out.extend(at);
        }
    }
    out
}

/// Whether each variant met would be written apart from its declaration: it
/// came on some IO, it calls a copy that did, or it is another count of one,
/// since a group's counts stay one name.
fn written_apart(t: &Tables<'_>) -> Vec<bool> {
    let mut callers: Vec<Vec<u32>> = vec![Vec::new(); t.met.len()];
    for (k, calls) in t.calls.iter().enumerate() {
        calls.iter().for_each(|&to| callers[to as usize].push(k as u32));
    }
    let mut counts: Map<(&str, Mask), u32> = Map::default();
    for (k, v) in t.met.iter().enumerate().filter(|(_, v)| v.mask != 0) {
        let k = k as u32;
        if let Some(other) = counts.insert((v.name, v.mask), k) {
            callers[k as usize].push(other);
            callers[other as usize].push(k);
        }
    }
    let mut out = t.acted.clone();
    let mut queue: Vec<u32> = (0..out.len() as u32).filter(|&k| out[k as usize]).collect();
    while let Some(k) = queue.pop() {
        for &by in &callers[k as usize] {
            if !std::mem::replace(&mut out[by as usize], true) {
                queue.push(by);
            }
        }
    }
    out
}

fn learn(t: &Tables<'_>) -> (Learned, Vec<Job>) {
    let mut groups: Map<Name, (Vec<usize>, Vec<Copy>)> = Map::default();
    for (name, at) in t.groups {
        let mut counts: Vec<usize> =
            at.iter().map(|&i| t.program.fns[i as usize].params.len()).collect();
        counts.sort_unstable();
        counts.dedup();
        groups.insert(Name::new(name), (counts, Vec::new()));
    }
    let mut jobs = Vec::new();
    let widened = |v: &Variant<'_>| t.wider.contains_key(v);
    // a copy is numbered by what it is for, so a group's counts stay one name
    let mut numbers: Map<(&str, Mask), u32> = Map::default();
    let apart = written_apart(t);
    for (v, apart) in t.met.iter().zip(apart).filter(|(v, _)| !widened(v)) {
        let name = match v.mask {
            0 => Name::new(v.name),
            _ if !apart => Name::new(v.name),
            // the compiler's numbering of a second copy, which a reader is
            // never shown
            mask => {
                let next = numbers.len() as u32 + 2;
                let number = *numbers.entry((v.name, mask)).or_insert(next);
                Name::new(&crate::ast::numbered(v.name, number))
            }
        };
        let does = t.does[v];
        for &at in &t.groups[v.name] {
            let at = at as usize;
            if t.program.fns[at].params.len() == v.arity && apart {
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
    let mut slots: Map<Name, Mask> = Map::default();
    for ty in t.types.keys() {
        slots.insert(Name::new(ty), 0);
    }
    for ((ty, k), acts) in &t.slots {
        *slots.get_mut(*ty).expect("a slot is of a type") |= at_place(*k, *acts);
    }
    let fields = t.fields.iter().map(|(f, acts)| (Name::new(f), *acts)).collect();
    (Learned { groups, slots, fields, loose: t.loose.clone() }, jobs)
}

/// A step of a body on its way to being written: a pure statement, or an
/// effect to run and the name its answer takes.
enum Step {
    Pure(Stmt),
    /// `written` is where the program names the answer, when it does.
    Run {
        name: Name,
        written: Option<Span>,
        what: Expr,
    },
}

struct Writer<'l> {
    learned: &'l Learned,
    /// The group, count and mask of the copy being written, where it is one.
    here: Option<(String, usize, Mask)>,
    next: usize,
    diags: Vec<Diagnostic>,
    /// The lines refused because nothing they do is IO, as places in `diags`,
    /// each with its expression and the names in scope there. One that may run
    /// something handed in from outside is let off once every body is written.
    idle: Vec<(usize, Expr, handed::Held)>,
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

/// `what .> (name -> then)`, where `at` is the effect whose answer `name` is
/// and `written` is where the program gave that answer a name.
fn bound(what: Expr, name: Name, written: Option<Span>, then: Expr, at: Span) -> Expr {
    let at = marked(at, ON_LAMBDA);
    let step = Expr::Lambda {
        params: vec![(name.as_str().to_string(), written.unwrap_or(at))],
        body: Box::new(then),
        span: at,
    };
    Expr::App { head: Box::new(step), args: vec![what], span: at, piped: true }
}

/// The effect and what runs after it, where `e` is a line that does IO with the
/// lines below it. Nothing holds the step but the line it waits for, so it runs
/// once for each time the body does, as a line of the body would.
pub(crate) fn line(e: &Expr) -> Option<(&Expr, &Expr)> {
    match e {
        Expr::App { head, args, piped: true, .. } => match (head.as_ref(), args.as_slice()) {
            (Expr::Lambda { body, span, .. }, [what]) if span.col >> 24 == ON_LAMBDA => {
                Some((what, body))
            }
            _ => None,
        },
        _ => None,
    }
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
        let (name, written, what) = match step {
            Step::Pure(s) => {
                after.insert(0, s);
                continue;
            }
            Step::Run { name, written, what } => (name, written, what),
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
                    chain = bound(chain, Name::new("_"), None, next, last);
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
                bound(chain, name, written, rest, last)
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
            self.bind(p, in_mask(job.mask, k), &mut env);
        }
        let before = self.diags.len();
        self.next = 0;
        let stmts = std::mem::take(&mut decl.body);
        let (body, does) = self.body(stmts, &mut env, decl.span);
        decl.body = body;
        if decl.params.is_empty() && does.io && !runs(&decl.name) {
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
            self.idle.retain(|(at, ..)| *at < before);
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
                    let held = slots.map_or(acts, |s| in_mask(s, k));
                    self.bind(f, held, env);
                }
            }
            Pattern::Keyed { entries, .. } => {
                for e in entries {
                    let held = acts | self.field(&e.field);
                    env.push((Name::new(&e.bind_name), held));
                }
            }
            _ => {}
        }
    }

    fn field(&self, name: &str) -> Acts {
        self.learned.fields.get(name).copied().unwrap_or(PURE)
    }

    /// A body with its effects bound, and what it does. A body answers a plain
    /// value as it is: a bind hands one on without running anything.
    fn body(&mut self, stmts: Vec<Stmt>, env: &mut Names, at: Span) -> (Vec<Stmt>, Does) {
        let floor = env.len();
        let mut steps = Vec::new();
        let last = stmts.len().saturating_sub(1);
        let unread = told_unread(&stmts);
        let mut tail = None;
        for (i, s) in stmts.into_iter().enumerate() {
            match s {
                Stmt::Bind { pattern, expr } => {
                    let before = steps.len();
                    let (e, d) = self.raw(expr, env, &mut steps);
                    self.bind(&pattern, d.answers, env);
                    // `_ = f x` runs `f x` and says that its answer is not read
                    match (d.io, pattern) {
                        (false, Pattern::Wildcard(at)) => {
                            if steps.len() == before {
                                self.idle(unread(at), &e, env);
                            }
                            steps.push(Step::Pure(unasked(self.fresh(), e)));
                        }
                        (false, pattern) => steps.push(Step::Pure(Stmt::Bind { pattern, expr: e })),
                        (true, Pattern::Wildcard(_)) => {
                            steps.push(Step::Run { name: self.fresh(), written: None, what: e });
                        }
                        (true, Pattern::Var(name, at)) => {
                            steps.push(Step::Run { name, written: Some(at), what: e });
                        }
                        (true, pattern) => {
                            let name = self.fresh();
                            let expr = ident(name.clone(), e.span());
                            steps.push(Step::Run { name, written: None, what: e });
                            steps.push(Step::Pure(Stmt::Bind { pattern, expr }));
                        }
                    }
                }
                Stmt::Expr(e) if i < last => {
                    let at = e.span();
                    let before = steps.len();
                    let (e, d) = self.raw(e, env, &mut steps);
                    match d.io {
                        true => {
                            steps.push(Step::Run { name: Name::new("_"), written: None, what: e });
                        }
                        false => {
                            if steps.len() == before {
                                self.idle(unread(at), &e, env);
                            }
                            steps.push(Step::Pure(unasked(self.fresh(), e)));
                        }
                    }
                }
                Stmt::Expr(Expr::Guard { cond, early, rest, span }) => {
                    let cond = self.value(*cond, env, &mut steps).0;
                    let soon_at = early.span();
                    let soon = self.body(vec![Stmt::Expr(*early)], env, soon_at);
                    let late = self.body(rest.to_vec(), env, span);
                    let does = Does {
                        io: soon.1.io | late.1.io,
                        answers: soon.1.answers | late.1.answers,
                    };
                    let guard = Expr::Guard {
                        cond: Box::new(cond),
                        early: Box::new(single(soon.0, soon_at)),
                        rest: Rest::new(late.0),
                        span,
                    };
                    tail = Some((guard, does));
                }
                Stmt::Expr(e) => {
                    let (e, d) = self.raw(e, env, &mut steps);
                    tail = Some((e, d));
                }
            }
        }
        env.truncate(floor);
        let ran = steps.iter().any(|s| matches!(s, Step::Run { .. }));
        let Some((tail, does)) = tail else {
            // a body that ends in a binding has no answer, which the check
            // says; what is written here only has to reach it
            let stmts = steps
                .into_iter()
                .map(|s| match s {
                    Step::Pure(s) => s,
                    Step::Run { name, what, .. } => {
                        Stmt::Bind { pattern: Pattern::Var(name, what.span()), expr: what }
                    }
                })
                .collect();
            return (stmts, Does { io: ran, answers: PURE });
        };
        (assembled(steps, tail, at), Does { io: ran | does.io, ..does })
    }

    /// The bare lines above the last one in a body that does no IO.
    fn unread(&mut self, decl: &FnDecl) {
        let mut env: Names = Vec::new();
        decl.params.iter().for_each(|p| self.bind(p, PURE, &mut env));
        let before = self.diags.len();
        self.unread_lines(&decl.body, &mut env);
        self.diags[before..].iter_mut().for_each(|d| d.file = Some(decl.file.clone()));
    }

    fn unread_lines(&mut self, stmts: &[Stmt], env: &mut Names) {
        let floor = env.len();
        let unread = told_unread(stmts);
        for (i, s) in stmts.iter().enumerate() {
            let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = s;
            self.unread_within(expr, env);
            let at = match s {
                Stmt::Bind { pattern: Pattern::Wildcard(at), .. } => *at,
                Stmt::Bind { pattern, .. } => {
                    self.bind(pattern, PURE, env);
                    continue;
                }
                Stmt::Expr(_) if i + 1 == stmts.len() => continue,
                Stmt::Expr(e) => e.span(),
            };
            self.idle(unread(at), expr, env);
        }
        env.truncate(floor);
    }

    /// The same lines, each given a name nobody asks for.
    fn name_unread(&mut self, stmts: &mut [Stmt]) {
        let last = stmts.len().saturating_sub(1);
        for (i, s) in stmts.iter_mut().enumerate() {
            let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = &mut *s;
            self.name_unread_within(expr);
            let named =
                matches!(s, Stmt::Bind { pattern, .. } if !matches!(pattern, Pattern::Wildcard(_)));
            if named || i == last {
                continue;
            }
            let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = &mut *s;
            let e = std::mem::replace(expr, Expr::Block(Vec::new(), Span::at(0, 0)));
            *s = unasked(self.fresh(), e);
        }
    }

    fn name_unread_within(&mut self, e: &mut Expr) {
        if let Expr::Block(stmts, _) = e {
            return self.name_unread(stmts);
        }
        if let Expr::Guard { cond, early, rest, .. } = e {
            self.name_unread_within(cond);
            self.name_unread_within(early);
            return self.name_unread(rest);
        }
        crate::for_each_child_mut(e, &mut |child| self.name_unread_within(child));
    }

    fn unread_within(&mut self, e: &Expr, env: &mut Names) {
        let floor = env.len();
        match e {
            Expr::Block(stmts, _) => return self.unread_lines(stmts, env),
            Expr::Lambda { params, .. } => {
                env.extend(params.iter().map(|(name, _)| (Name::new(name), PURE)));
            }
            _ => {}
        }
        crate::for_each_child(e, |child| self.unread_within(child, env));
        env.truncate(floor);
    }

    /// A line above the last that does no IO.
    fn idle(&mut self, told: Diagnostic, e: &Expr, env: &Names) {
        let held = env.iter().map(|(name, _)| name.as_str().to_string()).collect();
        self.idle.push((self.diags.len(), e.clone(), held));
        self.diags.push(told);
    }

    fn let_off(&mut self, fns: &[FnDecl]) {
        if self.idle.is_empty() {
            return;
        }
        let mut reach = handed::Reach::of(fns);
        for (at, e, mut held) in std::mem::take(&mut self.idle).into_iter().rev() {
            if reach.line(&e, &mut held) {
                self.diags.remove(at);
            }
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
        steps.push(Step::Run { name: name.clone(), written: None, what: e });
        (ident(name, at), d.answers)
    }

    /// An expression with every effect inside it run. One that does IO
    /// itself is answered as the effect, for the caller to run or to end on.
    fn raw(&mut self, e: Expr, env: &mut Names, steps: &mut Vec<Step>) -> (Expr, Does) {
        match e {
            Expr::Int(..) | Expr::Float(..) | Expr::Bytes(..) => (e, Does::pure(PURE)),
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
                (Expr::Str(out, at), Does::pure(PURE))
            }
            Expr::Ident(name, at, r) => self.named(name, at, r, env),
            Expr::Partial(name, at) => {
                let (e, d) = self.named(name, at, Resolution::default(), env);
                let Expr::Ident(name, ..) = e else { unreachable!() };
                (Expr::Partial(name, at), Does::pure(d.answers))
            }
            Expr::Lambda { params, body, span } => {
                let floor = env.len();
                for (k, (name, _)) in params.iter().enumerate() {
                    let acts = self.learned.loose.get(&(params.len(), k)).copied();
                    env.push((Name::new(name), acts.unwrap_or(PURE)));
                }
                let at = body.span();
                let stmts = match *body {
                    Expr::Block(stmts, _) => stmts,
                    e => vec![Stmt::Expr(e)],
                };
                let (stmts, does) = self.body(stmts, env, at);
                env.truncate(floor);
                let body = Box::new(single(stmts, at));
                (Expr::Lambda { params, body, span }, Does::pure(does.as_function()))
            }
            Expr::Block(stmts, at) => {
                let (stmts, does) = self.body(stmts, env, at);
                (Expr::Block(stmts, at), does)
            }
            Expr::App { head, args, span, piped } => {
                self.call(*head, args, span, piped, env, steps)
            }
            Expr::List(items, at) => {
                let mut acts = PURE;
                let mut out = Vec::with_capacity(items.len());
                for i in items {
                    let (i, a) = self.value(i, env, steps);
                    acts |= a;
                    out.push(i);
                }
                (Expr::List(out, at), Does::pure(acts))
            }
            Expr::MapLit(pairs, at) => {
                let mut acts = PURE;
                let mut out = Vec::with_capacity(pairs.len());
                for (k, v) in pairs {
                    let (v, a) = self.value(v, env, steps);
                    acts |= a;
                    out.push((k, v));
                }
                (Expr::MapLit(out, at), Does::pure(acts))
            }
            Expr::Field { base, name, span } => {
                let base = Box::new(self.value(*base, env, steps).0);
                let acts = self.field(&name);
                (Expr::Field { base, name, span }, Does::pure(acts))
            }
            Expr::Index { base, index, span } => {
                let (base, acts) = self.value(*base, env, steps);
                let index = Box::new(self.value(*index, env, steps).0);
                (Expr::Index { base: Box::new(base), index, span }, Does::pure(acts))
            }
            Expr::BinOp { op, lhs, rhs, span } => {
                let lhs = Box::new(self.value(*lhs, env, steps).0);
                let rhs = Box::new(self.value(*rhs, env, steps).0);
                (Expr::BinOp { op, lhs, rhs, span }, Does::pure(PURE))
            }
            Expr::Upcast { expr, ty, span } => {
                let (e, acts) = self.value(*expr, env, steps);
                (Expr::Upcast { expr: Box::new(e), ty, span }, Does::pure(acts))
            }
            Expr::Join { .. } | Expr::Guard { .. } => (e, Does::pure(PURE)),
        }
    }

    /// What a group's name does as a value that is called with one count.
    fn called_with(&self, name: &str, count: usize, env: &Names) -> Option<Acts> {
        if Self::local(env, name).is_some() {
            return None;
        }
        let (counts, _) = self.learned.groups.get(name)?;
        let mask = self.open_mask(counts, 0);
        let does = self.copy(name, count, mask).map(|(_, does)| does);
        counts.contains(&count).then(|| does.unwrap_or_default().as_function())
    }

    fn open_mask(&self, counts: &[usize], held: usize) -> Mask {
        open_mask(&self.learned.loose, counts.iter().copied(), held)
    }

    /// The copy of a group for these arguments, and what it does. A group
    /// nobody woke is as it was declared, and pure.
    fn copy(&self, name: &str, arity: usize, mut mask: Mask) -> Option<(&Name, Does)> {
        if let Some((_, _, held)) = self.here.as_ref().filter(|(n, a, _)| n == name && *a == arity)
        {
            mask |= held;
        }
        let (_, copies) = self.learned.groups.get(name)?;
        let found = copies.iter().find(|c| c.arity == arity && c.mask == mask);
        debug_assert!(found.is_some() || mask == 0, "no copy of {name} for {mask:b}");
        let found = found?;
        Some((&found.name, found.does))
    }

    fn named(&self, name: Name, at: Span, r: Resolution, env: &Names) -> (Expr, Does) {
        if let Some(answers) = Self::local(env, name.as_str()) {
            return (Expr::Ident(name, at, r), Does::pure(answers));
        }
        let Some((counts, _)) = self.learned.groups.get(name.as_str()) else {
            let does = match acts_when_named(name.as_str()) {
                true => Does { io: true, answers: PURE },
                false => Does::pure(builtin_acts(name.as_str())),
            };
            return (Expr::Ident(name, at, r), does);
        };
        if counts.contains(&0) {
            let does = self.copy(name.as_str(), 0, 0).map(|(_, does)| does);
            return (Expr::Ident(name, at, r), does.unwrap_or_default());
        }
        let mut does = Does::default();
        let mut to = name.clone();
        let mask = self.open_mask(counts, 0);
        for &arity in counts {
            if let Some((copy, d)) = self.copy(name.as_str(), arity, mask) {
                to = copy.clone();
                does.answers |= d.as_function();
            }
        }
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
        let (head, head_acts) = match known {
            Some(_) => (head, PURE),
            None => self.value(head, env, steps),
        };
        let mut mask: Mask = 0;
        let mut out = Vec::with_capacity(args.len());
        // the last argument, where calling it does IO: the function each of
        // the lazy steps takes
        let mut handed = None;
        let step = known.as_ref().and_then(|(name, _)| lazy(name.as_str()));
        let last = args.len();
        for (k, a) in args.into_iter().enumerate() {
            let at = a.span();
            let named = match (step, &a) {
                (Some(count), Expr::Ident(n, ..)) if k + 1 == last => {
                    self.called_with(n.as_str(), count, env)
                }
                _ => None,
            };
            let (a, acts) = self.value(a, env, steps);
            let acts = named.unwrap_or(acts);
            mask |= at_place(k, acts);
            handed = (acts & RUNS != 0).then_some(at);
            out.push(a);
        }
        let with =
            |head: Expr, args: Vec<Expr>| Expr::App { head: Box::new(head), args, span, piped };
        let Some((name, partial)) = known else {
            let does = unknown_call(&head, head_acts, mask);
            return (with(head, out), does);
        };
        let n = out.len();
        let mask = refused_apart(name.as_str(), n, mask);
        if let Some(field) = crate::ast::getter_field(name.as_str()) {
            let answers = self.field(field);
            return (with(head, out), Does::pure(answers));
        }
        if let Some((counts, _)) = self.learned.groups.get(name.as_str()) {
            if called_through(counts.iter().copied(), n, partial) {
                let held = self.copy(name.as_str(), 0, 0).map_or(PURE, |(_, does)| does.answers);
                let does = unknown_call(&head, held, mask);
                return (with(head, out), does);
            }
            if let Some(at) = handed.filter(|_| lazy(name.as_str()).is_some()) {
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
            let given = mask;
            let mask = match partial {
                true => mask | self.open_mask(counts, n),
                false => mask,
            };
            for &arity in counts {
                let fits = match partial {
                    true => arity >= n,
                    false => arity == n,
                };
                if !fits {
                    continue;
                }
                let Some((copy, d)) = self.copy(name.as_str(), arity, mask) else {
                    continue;
                };
                to = copy.clone();
                match partial {
                    true => does.answers |= d.as_function() | held_by_a_partial(given),
                    false => does = d,
                }
            }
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
            return (join, Does { io: true, answers: PURE });
        }
        let does = match partial {
            true => Does::pure(builtin_acts(name.as_str()) | held_by_a_partial(mask)),
            false => Does { io: effect(name.as_str()), answers: handed_on(name.as_str(), mask) },
        };
        (with(head, out), does)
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
            let stmts = match arm {
                Expr::Block(stmts, _) => stmts,
                e => vec![Stmt::Expr(e)],
            };
            let (stmts, of) = self.body(stmts, env, at);
            does.io |= of.io;
            does.answers |= of.answers;
            out.push(single(stmts, at));
        }
        (Expr::App { head: Box::new(head), args: out, span, piped: false }, does)
    }
}
