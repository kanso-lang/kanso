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
use crate::hash::{Map, Set};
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
    matches!(bare(name), "print") || crate::infer::is_effect_builtin(name)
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
            Expr::Seq { lhs, rhs, .. } => {
                let left = self.look(lhs, env);
                let right = self.look(rhs, env);
                Does { io: left.io | right.io, answers: right.answers }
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
    let mut w = Writer {
        learned: &learned,
        here: None,
        next: 0,
        diags: Vec::new(),
        idle: Vec::new(),
        pending_deps: Vec::new(),
        outer_binds: Vec::new(),
        body_depth: 0,
        ancestor_deps: Vec::new(),
    };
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
    let written = |s: &Stmt| s.expr().span().line;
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
enum StepKind {
    Pure(Stmt),
    /// `written` is where the program names the answer, when it does.
    /// `bare` is true for an unnamed bare line (`_`), false for explicit `_ =` or `>>`.
    Run {
        name: Name,
        written: Option<Span>,
        what: Expr,
        bare: bool,
    },
}

struct StepNode {
    kind: StepKind,
    binds: Vec<Name>,
    reads: Set<Name>,
    explicit_deps: Vec<usize>,
}

impl StepNode {
    fn pure(stmt: Stmt, explicit_deps: Vec<usize>) -> Self {
        let mut binds = Vec::new();
        let mut reads = Set::default();
        match &stmt {
            Stmt::Bind { pattern, expr } => {
                pattern_names(pattern, &mut binds);
                free_vars_expr(expr, &mut Vec::new(), &mut reads);
            }
            Stmt::Expr(expr) => {
                free_vars_expr(expr, &mut Vec::new(), &mut reads);
            }
        }
        Self { kind: StepKind::Pure(stmt), binds, reads, explicit_deps }
    }

    fn run(
        name: Name,
        written: Option<Span>,
        what: Expr,
        bare: bool,
        explicit_deps: Vec<usize>,
    ) -> Self {
        let mut reads = Set::default();
        free_vars_expr(&what, &mut Vec::new(), &mut reads);
        let binds = if name.as_str() == "_" { Vec::new() } else { vec![name.clone()] };
        Self { kind: StepKind::Run { name, written, what, bare }, binds, reads, explicit_deps }
    }
}

fn pattern_names(p: &Pattern, out: &mut Vec<Name>) {
    match p {
        Pattern::Var(n, _) => out.push(n.clone()),
        Pattern::Annotated { name, .. } => out.push(name.clone()),
        Pattern::Ctor { fields, whole, .. } => {
            if let Some(w) = whole {
                out.push(w.0.clone());
            }
            for f in fields {
                pattern_names(f, out);
            }
        }
        Pattern::Keyed { entries, .. } => {
            for e in entries {
                out.push(Name::new(&e.bind_name));
            }
        }
        _ => {}
    }
}

fn free_vars_expr(e: &Expr, bound: &mut Vec<Name>, out: &mut Set<Name>) {
    match e {
        Expr::Ident(n, ..) | Expr::Partial(n, _) => {
            if !bound.iter().any(|b| b == n) {
                out.insert(n.clone());
            }
        }
        Expr::Lambda { params, body, .. } => {
            let floor = bound.len();
            for (p, _) in params {
                bound.push(Name::new(p));
            }
            free_vars_expr(body, bound, out);
            bound.truncate(floor);
        }
        Expr::Block(stmts, _) => free_vars_stmts(stmts, bound, out),
        Expr::Guard { cond, early, rest, .. } => {
            free_vars_expr(cond, bound, out);
            free_vars_expr(early, bound, out);
            free_vars_stmts(rest, bound, out);
        }
        _ => {
            crate::for_each_child(e, |child| free_vars_expr(child, bound, out));
        }
    }
}

fn free_vars_stmts(stmts: &[Stmt], bound: &mut Vec<Name>, out: &mut Set<Name>) {
    let floor = bound.len();
    for s in stmts {
        match s {
            Stmt::Bind { pattern, expr } => {
                free_vars_expr(expr, bound, out);
                pattern_names(pattern, bound);
            }
            Stmt::Expr(e) => free_vars_expr(e, bound, out),
        }
    }
    bound.truncate(floor);
}

fn prepend_to_expr(stmt: Stmt, target: &mut Expr) {
    match target {
        Expr::Block(stmts, _) => stmts.insert(0, stmt),
        other => {
            let at = other.span();
            let old = std::mem::replace(other, Expr::Block(Vec::new(), at));
            *other = Expr::Block(vec![stmt, Stmt::Expr(old)], at);
        }
    }
}

/// Pushes named bindings that are only referenced inside a single branch of a
/// subsequent `if` or `Guard` down into that branch so untaken branches never
/// trigger I/O.
fn push_lazy_branches(stmts: &mut Vec<Stmt>) {
    let mut j = 0;
    while j < stmts.len() {
        let is_branch = match &stmts[j] {
            Stmt::Expr(Expr::Guard { .. }) => true,
            Stmt::Expr(Expr::App { head, args, .. })
            | Stmt::Bind { expr: Expr::App { head, args, .. }, .. } => {
                is_if(head) && args.len() == 3
            }
            _ => false,
        };
        if !is_branch {
            j += 1;
            continue;
        }
        let mut i = j;
        while i > 0 {
            i -= 1;
            let (names, expr_free) = match &stmts[i] {
                Stmt::Bind { pattern, expr } if !matches!(pattern, Pattern::Wildcard(_)) => {
                    let mut names = Vec::new();
                    pattern_names(pattern, &mut names);
                    if names.is_empty() {
                        continue;
                    }
                    let mut ef = Set::default();
                    free_vars_expr(expr, &mut Vec::new(), &mut ef);
                    (names, ef)
                }
                _ => continue,
            };
            // Ensure no statement between i and j rebinds a free variable of expr.
            let mut mid_binds = Vec::new();
            for s in &stmts[i + 1..j] {
                if let Stmt::Bind { pattern, .. } = s {
                    pattern_names(pattern, &mut mid_binds);
                }
            }
            if mid_binds.iter().any(|b| expr_free.contains(b)) {
                continue;
            }
            // Check if any statement in i+1..j or after j references `names`.
            let mut mid_free = Set::default();
            free_vars_stmts(&stmts[i + 1..j], &mut Vec::new(), &mut mid_free);
            if names.iter().any(|n| mid_free.contains(n)) {
                continue;
            }
            // If rebound in i+1..=j, later statements refer to the new binding, not i.
            let mut up_to_j_binds = mid_binds;
            if let Stmt::Bind { pattern, .. } = &stmts[j] {
                pattern_names(pattern, &mut up_to_j_binds);
            }
            let mut after_free = Set::default();
            free_vars_stmts(&stmts[j + 1..], &mut up_to_j_binds, &mut after_free);
            if names.iter().any(|n| after_free.contains(n)) {
                continue;
            }
            // If any of `names` is rebound in mid_binds, it is shadowed before j.
            let mut mid_only = Vec::new();
            for s in &stmts[i + 1..j] {
                if let Stmt::Bind { pattern, .. } = s {
                    pattern_names(pattern, &mut mid_only);
                }
            }
            let mut cond_free = Set::default();
            let mut b1_free = Set::default();
            let mut b2_free = Set::default();
            match &stmts[j] {
                Stmt::Expr(Expr::Guard { cond, early, rest, .. }) => {
                    free_vars_expr(cond, &mut mid_only.clone(), &mut cond_free);
                    free_vars_expr(early, &mut mid_only.clone(), &mut b1_free);
                    free_vars_stmts(rest, &mut mid_only, &mut b2_free);
                }
                Stmt::Expr(Expr::App { args, .. })
                | Stmt::Bind { expr: Expr::App { args, .. }, .. } => {
                    free_vars_expr(&args[0], &mut mid_only.clone(), &mut cond_free);
                    free_vars_expr(&args[1], &mut mid_only.clone(), &mut b1_free);
                    free_vars_expr(&args[2], &mut mid_only, &mut b2_free);
                }
                _ => continue,
            }
            if names.iter().any(|n| cond_free.contains(n)) {
                continue;
            }
            let in_b1 = names.iter().any(|n| b1_free.contains(n));
            let in_b2 = names.iter().any(|n| b2_free.contains(n));
            if in_b1 == in_b2 {
                continue;
            }
            let moved = stmts.remove(i);
            j -= 1;
            match &mut stmts[j] {
                Stmt::Expr(Expr::Guard { early, rest, .. }) => {
                    if in_b1 {
                        prepend_to_expr(moved, early);
                    } else {
                        let mut v = rest.to_vec();
                        v.insert(0, moved);
                        *rest = Rest::new(v);
                    }
                }
                Stmt::Expr(Expr::App { args, .. })
                | Stmt::Bind { expr: Expr::App { args, .. }, .. } => {
                    if in_b1 {
                        prepend_to_expr(moved, &mut args[1]);
                    } else {
                        prepend_to_expr(moved, &mut args[2]);
                    }
                }
                _ => unreachable!(),
            }
        }
        j += 1;
    }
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
    /// Explicit ordering edges collected while lowering the current expression
    /// (from `foo >> expr` where `foo` was bound earlier in the same block).
    pending_deps: Vec<usize>,
    /// Bindings produced by earlier steps in enclosing blocks, mapping
    /// `(name, body_depth, step_idx)`.
    outer_binds: Vec<(Name, usize, usize)>,
    /// Nesting depth of the `body` currently being lowered.
    body_depth: usize,
    /// Ordering edges targeting enclosing bodies (`(body_depth, step_idx)`)
    /// discovered inside nested bodies (`Guard`, `if`, `Block`).
    ancestor_deps: Vec<(usize, usize)>,
}

type Names = Vec<(Name, Acts)>;

/// A node the pass writes stands where the call it serves does. The analyses
/// after this one tell nodes apart by place, so each kind carries a mark in
/// the high byte of its column, which a diagnostic takes off.
const ON_LAMBDA: u32 = 1;

fn marked(at: Span, mark: u32) -> Span {
    Span { line: at.line, col: at.col & crate::diag::COLUMN | mark << 24 }
}

fn next_mark(at: Span) -> Span {
    let mark = ((at.col >> 24) + 1).min(255);
    marked(at, mark)
}

fn ident(name: Name, at: Span) -> Expr {
    Expr::Ident(name, at, Resolution::default())
}

/// `what .> (name -> then)`, where `at` is the effect whose answer `name` is
/// and `written` is where the program gave that answer a name.
fn bound(what: Expr, name: Name, written: Option<Span>, then: Expr, at: Span) -> Expr {
    let at = next_mark(at);
    let step = Expr::Lambda {
        params: vec![(name.as_str().to_string(), written.unwrap_or(at))],
        body: Box::new(then),
        span: at,
    };
    Expr::App { head: Box::new(step), args: vec![what], span: at, piped: true }
}

/// Builds a curried chain of lambdas (at most 4 params each) wrapping `body`.
fn curried_lambda(params: &[(String, Span)], body: Expr, at: Span) -> Expr {
    let mut at = next_mark(at);
    let mut cur = body;
    for chunk in params.chunks(4).rev() {
        cur = Expr::Lambda { params: chunk.to_vec(), body: Box::new(cur), span: at };
        at = next_mark(at);
    }
    cur
}

/// `builtin_concur [items...] cont`
fn concur_call(items: Vec<Expr>, cont: Expr, at: Span) -> Expr {
    let at = next_mark(at);
    Expr::App {
        head: Box::new(ident(Name::new("builtin_concur"), at)),
        args: vec![Expr::List(items, at), cont],
        span: at,
        piped: false,
    }
}

/// Defers a concurrent branch in a `builtin_concur` list via `Join(done, () -> expr)`
/// so recursive concurrent loops stay O(1) stack.
fn deferred_item(expr: Expr) -> Expr {
    let at = expr.span();
    let rhs = Expr::Lambda { params: Vec::new(), body: Box::new(expr), span: next_mark(at) };
    Expr::Join {
        lhs: Box::new(ident(Name::new("done"), at)),
        rhs: Box::new(rhs),
        silenced: true,
        span: at,
    }
}

/// The effect and what runs after it, where `e` is a line that does IO with the
/// lines below it. Nothing holds the step but the line it waits for, so it runs
/// once for each time the body does, as a line of the body would.
pub(crate) fn line(e: &Expr) -> Option<(&Expr, &Expr)> {
    match e {
        Expr::App { head, args, piped: true, .. } => match (head.as_ref(), args.as_slice()) {
            (Expr::Lambda { body, span, .. }, [what]) if span.col >> 24 >= ON_LAMBDA => {
                Some((what, body))
            }
            _ => None,
        },
        Expr::Join { lhs, rhs, .. } => match rhs.as_ref() {
            Expr::Lambda { params, body, span }
                if params.is_empty() && span.col >> 24 >= ON_LAMBDA =>
            {
                Some((lhs, body))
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

/// Schedules steps and `tail` into topological waves. Independent I/O steps
/// run concurrently via `builtin_concur`; dataflow edges and `>>` edges
/// sequence waves; size-1 waves stay plain `bound` chains.
fn schedule_waves(
    mut steps: Vec<StepNode>,
    tail: Expr,
    tail_io: bool,
    tail_deps: Vec<usize>,
    at: Span,
    fresh: &mut impl FnMut() -> Name,
) -> Vec<Stmt> {
    let n = steps.len();
    if n == 0 {
        return vec![Stmt::Expr(tail)];
    }
    let mut deps: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut last_def: Map<Name, usize> = Map::default();
    for j in 0..n {
        for &d in &steps[j].explicit_deps {
            if d < j && !deps[j].contains(&d) {
                deps[j].push(d);
            }
        }
        // Dataflow (RAW): reading a name bound by an earlier step.
        for v in &steps[j].reads {
            if let Some(&p) = last_def.get(v) {
                if !deps[j].contains(&p) {
                    deps[j].push(p);
                }
            }
        }
        // Output (WAW) & Anti-dependency (WAR): rebinding a name.
        for b in &steps[j].binds {
            let prev_def = last_def.get(b).copied();
            if let Some(p) = prev_def {
                if !deps[j].contains(&p) {
                    deps[j].push(p);
                }
            }
            let start = prev_def.map_or(0, |p| p + 1);
            for i in start..j {
                if steps[i].reads.contains(b) && !deps[j].contains(&i) {
                    deps[j].push(i);
                }
            }
        }
        for b in &steps[j].binds {
            last_def.insert(b.clone(), j);
        }
    }
    let mut tail_free = Set::default();
    free_vars_expr(&tail, &mut Vec::new(), &mut tail_free);
    let mut tail_deps_all = tail_deps;
    for v in &tail_free {
        if let Some(&p) = last_def.get(v) {
            if !tail_deps_all.contains(&p) {
                tail_deps_all.push(p);
            }
        }
    }

    let mut slots: Vec<Option<StepKind>> = steps.drain(..).map(|s| Some(s.kind)).collect();
    let mut done = vec![false; n];
    emit_wave(&mut slots, &deps, &mut done, tail, tail_io, &tail_deps_all, at, fresh)
}

#[allow(clippy::too_many_arguments)]
fn emit_wave(
    slots: &mut [Option<StepKind>],
    deps: &[Vec<usize>],
    done: &mut [bool],
    tail: Expr,
    tail_io: bool,
    tail_deps: &[usize],
    at: Span,
    fresh: &mut impl FnMut() -> Name,
) -> Vec<Stmt> {
    let n = slots.len();
    let mut prefix: Vec<Stmt> = Vec::new();
    // Emit all ready Pure steps first, repeating until fixed point.
    loop {
        let mut progressed = false;
        for i in 0..n {
            if done[i] {
                continue;
            }
            if !matches!(slots[i], Some(StepKind::Pure(_))) {
                continue;
            }
            if deps[i].iter().all(|&d| done[d]) {
                let Some(StepKind::Pure(stmt)) = slots[i].take() else { unreachable!() };
                prefix.push(stmt);
                done[i] = true;
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }

    // Collect all ready Run steps.
    let mut wave: Vec<usize> = Vec::new();
    let mut remaining = 0usize;
    for i in 0..n {
        if done[i] {
            continue;
        }
        remaining += 1;
        if matches!(slots[i], Some(StepKind::Run { .. })) && deps[i].iter().all(|&d| done[d]) {
            wave.push(i);
        }
    }

    if remaining == 0 {
        prefix.push(Stmt::Expr(tail));
        return prefix;
    }

    let tail_ready = tail_deps.iter().all(|&d| done[d]);
    if wave.len() == remaining && tail_ready && tail_io {
        // Final wave: all remaining Run steps and `tail` are independent I/O!
        if wave.len() == 1 {
            let i = wave[0];
            done[i] = true;
            let Some(StepKind::Run { what, bare, .. }) = slots[i].take() else {
                unreachable!()
            };
            let tail_span = tail.span();
            let rhs = Expr::Lambda {
                params: Vec::new(),
                body: Box::new(tail),
                span: next_mark(tail_span),
            };
            prefix.push(Stmt::Expr(Expr::Join {
                lhs: Box::new(what),
                rhs: Box::new(rhs),
                silenced: !bare,
                span: at,
            }));
            return prefix;
        }
        let mut all_bare = true;
        let mut none_bare = true;
        let mut items = Vec::with_capacity(wave.len() + 1);
        let mut params = Vec::with_capacity(wave.len() + 1);
        for (pos, &i) in wave.iter().enumerate() {
            done[i] = true;
            let Some(StepKind::Run { name, written, what, bare }) = slots[i].take() else {
                unreachable!()
            };
            if bare {
                none_bare = false;
            } else {
                all_bare = false;
            }
            let span = written.unwrap_or_else(|| what.span());
            let item = if pos == 0 { what } else { deferred_item(what) };
            items.push(item);
            params.push((name.as_str().to_string(), span));
        }
        let tail_span = tail.span();
        items.push(deferred_item(tail));
        let expr = if all_bare {
            concur_call(items, ident(Name::new("none"), next_mark(at)), at)
        } else if none_bare {
            concur_call(items, ident(Name::new("done"), next_mark(at)), at)
        } else {
            let tail_name = fresh();
            params.push((tail_name.as_str().to_string(), tail_span));
            let body = ident(tail_name, tail_span);
            let k = curried_lambda(&params, body, at);
            concur_call(items, k, at)
        };
        prefix.push(Stmt::Expr(expr));
        return prefix;
    }

    if wave.len() == 1 {
        let idx = wave[0];
        done[idx] = true;
        let Some(StepKind::Run { name, written, what, .. }) = slots[idx].take() else {
            unreachable!()
        };
        let rest = emit_wave(slots, deps, done, tail, tail_io, tail_deps, at, fresh);
        let same = match rest.as_slice() {
            [Stmt::Expr(Expr::Ident(n, ..))] => *n == name,
            _ => false,
        };
        let last = what.span();
        let expr = match same {
            true => what,
            false => {
                let rest = single(rest, marked(at, ON_LAMBDA));
                bound(what, name, written, rest, last)
            }
        };
        prefix.push(Stmt::Expr(expr));
        return prefix;
    }

    // Multi-step concurrent wave with continuation.
    let mut items = Vec::with_capacity(wave.len());
    let mut params = Vec::with_capacity(wave.len());
    for (pos, &i) in wave.iter().enumerate() {
        done[i] = true;
        let Some(StepKind::Run { name, written, what, .. }) = slots[i].take() else {
            unreachable!()
        };
        let span = written.unwrap_or_else(|| what.span());
        let item = if pos == 0 { what } else { deferred_item(what) };
        items.push(item);
        params.push((name.as_str().to_string(), span));
    }
    let rest = emit_wave(slots, deps, done, tail, tail_io, tail_deps, at, fresh);
    let body = single(rest, marked(at, ON_LAMBDA));
    let k = curried_lambda(&params, body, at);
    prefix.push(Stmt::Expr(concur_call(items, k, at)));
    prefix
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
        self.pending_deps.clear();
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

    fn push_step(&mut self, steps: &mut Vec<StepNode>, step: StepNode) {
        let idx = steps.len();
        for b in &step.binds {
            self.outer_binds.push((b.clone(), self.body_depth, idx));
        }
        steps.push(step);
    }

    fn drain_ancestor_deps(&mut self, depth: usize, deps: &mut Vec<usize>) {
        let mut keep = Vec::new();
        for (d, idx) in std::mem::take(&mut self.ancestor_deps) {
            if d == depth {
                if !deps.contains(&idx) {
                    deps.push(idx);
                }
            } else {
                keep.push((d, idx));
            }
        }
        self.ancestor_deps = keep;
    }

    /// Lowers a single statement's expression using a local `sub_steps` buffer
    /// so sub-expression I/O (like `told (fiber/contain worked)` or concurrent
    /// arguments `f (a ()) (b ())`) schedules within this statement's own fiber
    /// rather than synchronizing against unrelated sibling statements.
    fn stmt_expr(&mut self, expr: Expr, env: &mut Names) -> (Expr, Does, Vec<usize>) {
        self.pending_deps.clear();
        let at = expr.span();
        let mut sub_steps: Vec<StepNode> = Vec::new();
        let (e, d) = self.raw(expr, env, &mut sub_steps);
        let mut deps = std::mem::take(&mut self.pending_deps);
        self.drain_ancestor_deps(self.body_depth, &mut deps);
        if sub_steps.is_empty() {
            return (e, d, deps);
        }
        let sub_ran = sub_steps.iter().any(|s| matches!(s.kind, StepKind::Run { .. }));
        let mut next = self.next;
        let mut mk_fresh = || {
            next += 1;
            Name::new(&format!("{RAN}{next}"))
        };
        let stmts = schedule_waves(sub_steps, e, d.io, Vec::new(), at, &mut mk_fresh);
        self.next = next;
        let whole = single(stmts, at);
        (whole, Does { io: d.io | sub_ran, answers: d.answers }, deps)
    }

    /// A body with its effects scheduled concurrently where independent and
    /// ordered by dataflow and `>>`. Named bindings used only in one branch of
    /// `if`/`Guard` are pushed into that branch lazily.
    fn body(&mut self, mut stmts: Vec<Stmt>, env: &mut Names, at: Span) -> (Vec<Stmt>, Does) {
        let floor = env.len();
        let outer_floor = self.outer_binds.len();
        let saved_deps = std::mem::take(&mut self.pending_deps);
        self.body_depth += 1;
        let my_depth = self.body_depth;
        push_lazy_branches(&mut stmts);
        let mut steps: Vec<StepNode> = Vec::new();
        let last = stmts.len().saturating_sub(1);
        let unread = told_unread(&stmts);
        let mut tail = None;
        for (i, s) in stmts.into_iter().enumerate() {
            match s {
                Stmt::Bind { pattern, expr } => {
                    let (e, d, deps) = self.stmt_expr(expr, env);
                    self.bind(&pattern, d.answers, env);
                    // `_ = f x` runs `f x` and says that its answer is not read
                    match (d.io, pattern) {
                        (false, Pattern::Wildcard(at)) => {
                            if deps.is_empty() {
                                self.idle(unread(at), &e, env);
                            }
                            let name = self.fresh();
                            self.push_step(&mut steps, StepNode::pure(unasked(name, e), deps));
                        }
                        (false, pattern) => {
                            self.push_step(
                                &mut steps,
                                StepNode::pure(Stmt::Bind { pattern, expr: e }, deps),
                            );
                        }
                        (true, Pattern::Wildcard(_)) => {
                            let name = self.fresh();
                            self.push_step(
                                &mut steps,
                                StepNode::run(name, None, e, false, deps),
                            );
                        }
                        (true, Pattern::Var(name, at)) => {
                            self.push_step(
                                &mut steps,
                                StepNode::run(name, Some(at), e, false, deps),
                            );
                        }
                        (true, pattern) => {
                            let name = self.fresh();
                            let expr = ident(name.clone(), e.span());
                            self.push_step(
                                &mut steps,
                                StepNode::run(name, None, e, false, deps),
                            );
                            self.push_step(
                                &mut steps,
                                StepNode::pure(Stmt::Bind { pattern, expr }, Vec::new()),
                            );
                        }
                    }
                }
                Stmt::Expr(e) if i < last => {
                    let at = e.span();
                    let (e, d, deps) = self.stmt_expr(e, env);
                    match d.io {
                        true => {
                            self.push_step(
                                &mut steps,
                                StepNode::run(Name::new("_"), None, e, true, deps),
                            );
                        }
                        false => {
                            if deps.is_empty() {
                                self.idle(unread(at), &e, env);
                            }
                            let name = self.fresh();
                            self.push_step(&mut steps, StepNode::pure(unasked(name, e), deps));
                        }
                    }
                }
                Stmt::Expr(Expr::Guard { cond, early, rest, span }) => {
                    let cond_span = cond.span();
                    let (cond_e, cond_d, cond_deps) = self.stmt_expr(*cond, env);
                    let (cond, mut deps) = if cond_d.io {
                        let name = self.fresh();
                        self.push_step(
                            &mut steps,
                            StepNode::run(name.clone(), None, cond_e, false, cond_deps),
                        );
                        (ident(name, cond_span), Vec::new())
                    } else {
                        (cond_e, cond_deps)
                    };
                    let soon_at = early.span();
                    let soon = self.body(vec![Stmt::Expr(*early)], env, soon_at);
                    let late = self.body(rest.to_vec(), env, span);
                    self.drain_ancestor_deps(my_depth, &mut deps);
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
                    tail = Some((guard, does, deps));
                }
                Stmt::Expr(e) => {
                    let (e, d, deps) = self.stmt_expr(e, env);
                    tail = Some((e, d, deps));
                }
            }
        }
        env.truncate(floor);
        self.body_depth -= 1;
        self.outer_binds.truncate(outer_floor);
        self.pending_deps = saved_deps;
        let ran = steps.iter().any(|s| matches!(s.kind, StepKind::Run { .. }));
        let Some((tail, does, tail_deps)) = tail else {
            // a body that ends in a binding has no answer, which the check
            // says; what is written here only has to reach it
            let stmts = steps
                .into_iter()
                .map(|s| match s.kind {
                    StepKind::Pure(s) => s,
                    StepKind::Run { name, what, .. } => {
                        Stmt::Bind { pattern: Pattern::Var(name, what.span()), expr: what }
                    }
                })
                .collect();
            return (stmts, Does { io: ran, answers: PURE });
        };
        let mut next = self.next;
        let mut mk_fresh = || {
            next += 1;
            Name::new(&format!("{RAN}{next}"))
        };
        let out = schedule_waves(steps, tail, does.io, tail_deps, at, &mut mk_fresh);
        self.next = next;
        (out, Does { io: ran | does.io, ..does })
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
            let expr = s.expr();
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
            let expr = s.expr_mut();
            self.name_unread_within(expr);
            let named =
                matches!(s, Stmt::Bind { pattern, .. } if !matches!(pattern, Pattern::Wildcard(_)));
            if named || i == last {
                continue;
            }
            let expr = s.expr_mut();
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
    fn value(&mut self, e: Expr, env: &mut Names, steps: &mut Vec<StepNode>) -> (Expr, Acts) {
        let (e, d) = self.raw(e, env, steps);
        if !d.io {
            return (e, d.answers);
        }
        let name = self.fresh();
        let at = e.span();
        steps.push(StepNode::run(name.clone(), None, e, false, Vec::new()));
        (ident(name, at), d.answers)
    }

    /// Flattens a left-nested chain `a >> b >> c` into `[a, b, c]`.
    fn flatten_seq(e: Expr, out: &mut Vec<Expr>) {
        match e {
            Expr::Seq { lhs, rhs, .. } => {
                Self::flatten_seq(*lhs, out);
                Self::flatten_seq(*rhs, out);
            }
            other => out.push(other),
        }
    }

    /// Attaches `prev >>` ahead of `tail`. When `tail` is already a synthetic
    /// bind chain `inner_what .> (x -> inner_rest)`, prepending onto
    /// `inner_what` keeps the whole sequence in one flat left-associative bind
    /// chain rather than nesting continuations.
    fn prepend_seq(&mut self, prev: Expr, prev_at: Span, tail: Expr) -> Expr {
        if let Expr::App { head, mut args, span, piped: true } = tail {
            if let Expr::Lambda { span: lspan, .. } = head.as_ref() {
                if lspan.col >> 24 >= ON_LAMBDA && args.len() == 1 {
                    let what = args.pop().unwrap();
                    let chained = self.prepend_seq(prev, prev_at, what);
                    return Expr::App { head, args: vec![chained], span, piped: true };
                }
            }
            let drop = self.fresh();
            return bound(
                prev,
                drop,
                None,
                Expr::App { head, args, span, piped: true },
                prev_at,
            );
        }
        let drop = self.fresh();
        bound(prev, drop, None, tail, prev_at)
    }

    /// Lowers a `>>` chain. Any prefix element naming an earlier binding in
    /// the enclosing block adds a dependency edge without re-running it; inline
    /// expressions chain sequentially left-associatively via `bound` so
    /// independent parallel `>>` chains run concurrently as separate fibers
    /// while long `>>` chains stay flat.
    fn lower_seq(
        &mut self,
        lhs: Expr,
        rhs: Expr,
        env: &mut Names,
        steps: &mut Vec<StepNode>,
    ) -> (Expr, Does) {
        let mut chain = Vec::new();
        Self::flatten_seq(lhs, &mut chain);
        Self::flatten_seq(rhs, &mut chain);
        let mut deps: Vec<usize> = Vec::new();
        let mut inline_prefix: Vec<Expr> = Vec::new();
        let last_expr = chain.pop().expect("Seq has at least two sides");
        for part in chain {
            if let Expr::Ident(ref name, ..) = part {
                if let Some(&(_, depth, p)) =
                    self.outer_binds.iter().rev().find(|(n, _, _)| n == name)
                {
                    if depth == self.body_depth {
                        if !deps.contains(&p) {
                            deps.push(p);
                        }
                    } else if !self.ancestor_deps.contains(&(depth, p)) {
                        self.ancestor_deps.push((depth, p));
                    }
                    continue;
                }
            }
            inline_prefix.push(part);
        }

        let (cur, cur_does) = if inline_prefix.is_empty() {
            self.raw(last_expr, env, steps)
        } else {
            let mut acc: Option<(Expr, Span)> = None;
            for part in inline_prefix {
                let part_at = part.span();
                let (part_stmts, part_does) = self.body(vec![Stmt::Expr(part)], env, part_at);
                if part_does.io {
                    let part_expr = single(part_stmts, part_at);
                    acc = Some(match acc {
                        None => (part_expr, part_at),
                        Some((prev, prev_at)) => {
                            (self.prepend_seq(prev, prev_at, part_expr), part_at)
                        }
                    });
                }
            }
            let tail_at = last_expr.span();
            let (tail_stmts, tail_does) = self.body(vec![Stmt::Expr(last_expr)], env, tail_at);
            let tail_expr = single(tail_stmts, tail_at);
            match acc {
                None => (tail_expr, tail_does),
                Some((prev, prev_at)) => (
                    self.prepend_seq(prev, prev_at, tail_expr),
                    Does { io: true, answers: tail_does.answers },
                ),
            }
        };

        for d in deps {
            if !self.pending_deps.contains(&d) {
                self.pending_deps.push(d);
            }
        }
        (cur, cur_does)
    }

    /// An expression with every effect inside it run. One that does IO
    /// itself is answered as the effect, for the caller to run or to end on.
    fn raw(&mut self, e: Expr, env: &mut Names, steps: &mut Vec<StepNode>) -> (Expr, Does) {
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
            Expr::Seq { lhs, rhs, .. } => self.lower_seq(*lhs, *rhs, env, steps),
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
        steps: &mut Vec<StepNode>,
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
        steps: &mut Vec<StepNode>,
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
