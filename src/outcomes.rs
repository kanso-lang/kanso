//! Which of a program's types are outcomes, and what each arm takes of them.
//!
//! `os/read_file` answers a string or a `file_not_found`. A type some
//! declaration answers beside another kind of value is an outcome: whoever is
//! handed one has to say what it does with it. Inference has one bit for every
//! record, so a string that had been past a `file_not_found` arm still read as
//! a string or a record. Each outcome gets a bit of its own here, and the arm
//! that names it takes that bit away.
//!
//! A type nothing mixes needs no bit. Asked of every program in reach on
//! 2026-12-22, the largest mixed 47 of its 675 types, and there is room for
//! 103. A type past the last bit reads as a plain record, which refuses less.

use crate::ast::*;
use crate::hash::Map as HashMap;
use crate::infer::{Set, NAMED, NAMED_FROM, REC};

pub struct Outcomes {
    /// The type each bit names, by its index in the program.
    pub named: Vec<u32>,
    /// By type: the bit a value built by its constructor carries, `REC` where
    /// it has none.
    built: Vec<Set>,
    /// By type: the bits an arm naming it takes, which are its own and those
    /// of every type below it, or a typeset's members'.
    below: Vec<Set>,
}

/// Whether a pattern takes any value handed to it.
fn open(pat: &Pattern) -> bool {
    matches!(pat, Pattern::Var(..) | Pattern::Wildcard(_))
}

/// What a declaration's last expression, or a name's value, can be.
enum Tail {
    Type(u32),
    Group(u32),
    Other,
}

impl Outcomes {
    pub fn of(
        program: &Program,
        types: &HashMap<&str, usize>,
        groups: &HashMap<(&str, usize), (u32, u32, u32)>,
        members: &[usize],
    ) -> Outcomes {
        let count = program.types.len();
        let mut out =
            Outcomes { named: Vec::new(), built: vec![REC; count], below: vec![0; count] };
        for ty in mixed(program, types, groups, members) {
            let bit = NAMED_FROM + out.named.len() as u32;
            if bit < Set::BITS {
                out.built[ty] = 1 << bit;
                out.named.push(ty as u32);
            }
        }
        for (at, &ty) in out.named.iter().enumerate() {
            let bit: Set = 1 << (NAMED_FROM + at as u32);
            let mut up = Some(ty as usize);
            let mut steps = 0;
            while let Some(i) = up.filter(|_| steps < 32) {
                out.below[i] |= bit;
                up = program.types[i].parent.as_deref().and_then(|p| types.get(p)).copied();
                steps += 1;
            }
        }
        if !out.named.is_empty() {
            for (i, t) in program.types.iter().enumerate() {
                if !t.members.is_empty() {
                    out.below[i] = out.members(i, program, types, 0);
                }
            }
        }
        out
    }

    fn members(
        &self,
        at: usize,
        program: &Program,
        types: &HashMap<&str, usize>,
        depth: u8,
    ) -> Set {
        let inner = |m: &String| match types.get(m.as_str()) {
            Some(&i) if program.types[i].members.is_empty() => self.below[i],
            Some(&i) if depth < 8 => self.members(i, program, types, depth + 1),
            _ => match m.as_str() {
                "some" | "any" => NAMED,
                _ => 0,
            },
        };
        program.types[at].members.iter().fold(0, |acc, m| acc | inner(m))
    }

    /// What a constructor of type `ty` answers.
    pub fn built(&self, ty: usize) -> Set {
        self.built[ty]
    }

    /// The bits of the outcomes an arm naming `ty` takes.
    pub fn below(&self, ty: usize) -> Set {
        self.below[ty]
    }

    /// The outcomes an arm takes away from the arms under it: the ones it
    /// names, when nothing else in the pattern can turn one down.
    pub fn caught(&self, pat: &Pattern, types: &HashMap<&str, usize>) -> Set {
        if self.named.is_empty() {
            return 0;
        }
        let of = |ty: &str| types.get(ty).map_or(0, |&i| self.below[i]);
        match pat {
            Pattern::Annotated { ty, .. } => of(ty),
            Pattern::Nullary(name, _) => of(name),
            Pattern::Ctor { ty, fields, .. } => match fields.iter().all(open) {
                true => of(ty),
                false => 0,
            },
            _ => 0,
        }
    }

    /// The outcomes a pattern takes at all. A bare name takes any of them:
    /// what its body does with one is asked there.
    pub fn taken(&self, pat: &Pattern, types: &HashMap<&str, usize>) -> Set {
        match pat {
            Pattern::Var(..) | Pattern::Wildcard(_) | Pattern::Keyed { .. } => NAMED,
            Pattern::IntLit(..) | Pattern::StrLit(..) => 0,
            Pattern::Annotated { ty, .. } | Pattern::Nullary(ty, _) | Pattern::Ctor { ty, .. } => {
                match (types.get(ty.as_str()), ty.as_str()) {
                    (Some(&i), _) => self.below[i],
                    (None, "some" | "any") => NAMED,
                    (None, _) => 0,
                }
            }
        }
    }
}

/// The types some expression answers beside another kind of value, in the
/// order they are declared.
fn mixed(
    program: &Program,
    types: &HashMap<&str, usize>,
    groups: &HashMap<(&str, usize), (u32, u32, u32)>,
    members: &[usize],
) -> Vec<usize> {
    if !program.types.iter().any(|t| t.members.is_empty() && !t.synthetic) {
        return Vec::new();
    }
    // a record, not a string or a number under a name
    let record = |at: usize| {
        let mut up = at;
        for _ in 0..32 {
            let t = &program.types[up];
            if !t.members.is_empty() {
                return false;
            }
            let Some(parent) = &t.parent else { return true };
            let Some(&i) = types.get(parent.as_str()) else { return false };
            up = i;
        }
        false
    };
    let eligible: Vec<bool> = (0..program.types.len()).map(record).collect();
    let words = program.types.len() / 64 + 1;
    // One row of bits per group, by the place its arms start: the types it can
    // answer, and in the last word's spare top bit whether it can answer
    // something else.
    let row = |start: u32| start as usize * words;
    let other = 1u64 << 63;
    let last = words - 1;
    let mut rows = vec![0u64; members.len() * words];
    let mut tails: Vec<(Option<u32>, Vec<Tail>)> = Vec::new();
    for (&(_, _), &(start, end, _)) in groups.iter() {
        let mut all = Vec::new();
        for &i in &members[start as usize..end as usize] {
            let body = &program.fns[i].body;
            let look = Look { types, groups, eligible: &eligible };
            for (at, stmt) in body.iter().enumerate() {
                if let Stmt::Bind { expr, .. } = stmt {
                    let mut held = Vec::new();
                    look.tails(expr, &body[..at], &mut held);
                    if held.len() > 1 {
                        tails.push((None, held));
                    }
                }
            }
            if let Some((Stmt::Expr(e), above)) = body.split_last() {
                look.tails(e, above, &mut all);
            }
        }
        tails.push((Some(start), all));
    }
    let mut found = vec![0u64; words];
    let mut sum = vec![0u64; words];
    loop {
        let mut moved = false;
        for (group, held) in &tails {
            sum.fill(0);
            for tail in held {
                match tail {
                    Tail::Type(i) => sum[*i as usize / 64] |= 1 << (*i % 64),
                    Tail::Other => sum[last] |= other,
                    Tail::Group(at) => {
                        for (s, r) in sum.iter_mut().zip(&rows[row(*at)..row(*at) + words]) {
                            *s |= r;
                        }
                    }
                }
            }
            if sum.iter().map(|w| w.count_ones()).sum::<u32>() > 1 {
                for (f, s) in found.iter_mut().zip(&sum) {
                    *f |= s;
                }
            }
            if let Some(at) = group {
                for (r, s) in rows[row(*at)..row(*at) + words].iter_mut().zip(&sum) {
                    moved |= *s & !*r != 0;
                    *r |= s;
                }
            }
        }
        if !moved {
            break;
        }
    }
    found[last] &= !other;
    (0..program.types.len()).filter(|&i| found[i / 64] >> (i % 64) & 1 == 1).collect()
}

struct Look<'g, 'a> {
    types: &'g HashMap<&'a str, usize>,
    groups: &'g HashMap<(&'a str, usize), (u32, u32, u32)>,
    eligible: &'g [bool],
}

impl Look<'_, '_> {
    /// What `e` can be, read through its branches, the names bound `above` it
    /// and the declarations it calls.
    fn tails(&self, e: &Expr, above: &[Stmt], out: &mut Vec<Tail>) {
        // names bound to branches over names could double at each step
        if out.len() > 256 {
            return;
        }
        let last = |stmts: &[Stmt], out: &mut Vec<Tail>| match stmts.split_last() {
            Some((Stmt::Expr(e), above)) => self.tails(e, above, out),
            _ => out.push(Tail::Other),
        };
        match e {
            Expr::Guard { early, rest, .. } => {
                self.tails(early, above, out);
                last(rest, out);
            }
            Expr::Block(stmts, _) => last(stmts, out),
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Lambda { body, .. } => self.tails(body, &[], out),
                Expr::Ident(name, ..) => match (name.as_str(), args.as_slice()) {
                    ("if", [_, a, b]) => {
                        self.tails(a, above, out);
                        self.tails(b, above, out);
                    }
                    ("effect", [held]) => self.tails(held, above, out),
                    (name, _) => self.called(name, args.len(), out),
                },
                _ => out.push(Tail::Other),
            },
            Expr::Ident(name, ..) => {
                let bound = above.iter().rposition(
                    |s| matches!(s, Stmt::Bind { pattern: Pattern::Var(n, _), .. } if n == name),
                );
                match bound.map(|at| (&above[at], at)) {
                    Some((Stmt::Bind { expr, .. }, at)) => self.tails(expr, &above[..at], out),
                    _ => self.called(name, 0, out),
                }
            }
            _ => out.push(Tail::Other),
        }
    }

    fn called(&self, name: &str, arity: usize, out: &mut Vec<Tail>) {
        if let Some(&i) = self.types.get(name).filter(|&&i| self.eligible[i]) {
            out.push(Tail::Type(i as u32));
        } else if let Some(&(start, ..)) = self.groups.get(&(name, arity)) {
            out.push(Tail::Group(start));
        } else {
            out.push(Tail::Other);
        }
    }
}

/// Which outcomes each parameter's body turns down.
///
/// A bare name takes any value, and what its body does with one decides
/// whether an outcome was handled: `fn shout text` with `text ++ "!"` under it
/// takes no `file_not_found`. The bit is not carried into the body, because a
/// parameter's set joins every call and one caller's outcome would be read as
/// everybody's. So the body is asked once what it does with the name, and the
/// answer is held against each call.
pub struct Refusals<'g, 'a> {
    pub program: &'a Program,
    pub groups: &'g HashMap<(&'a str, usize), (u32, u32, u32)>,
    pub members: &'g [usize],
    /// Where each declaration's parameters begin in the flat rows.
    pub starts: &'g [u32],
    /// What the arms above took, by the same rows.
    pub shadow: &'g [Set],
    /// By group row: the outcomes some arm's pattern takes.
    pub taken: Vec<Set>,
    pub without_field: &'g dyn Fn(Set, &str) -> Set,
}

impl<'a> Refusals<'_, 'a> {
    /// By group row: the outcomes nothing in the group handles.
    pub fn solve(self) -> Vec<Set> {
        // A parameter's row, and the group row its value is handed on to.
        let mut edges: Vec<(u32, u32)> = Vec::new();
        let mut refused: Vec<Set> = vec![0; self.shadow.len()];
        for (i, d) in self.program.fns.iter().enumerate() {
            let mut held: Vec<(&str, u32)> = Vec::new();
            let mut asked = false;
            for (p, pat) in d.params.iter().enumerate() {
                match pat {
                    Pattern::Var(name, _) => {
                        asked = true;
                        held.push((name, self.starts[i] + p as u32));
                    }
                    _ => local_names(pat, &mut held),
                }
            }
            if asked {
                self.stmts(&d.body, &mut held, &mut edges, &mut refused);
            }
        }
        let mut rows: Vec<Set> = self.taken.iter().map(|t| NAMED & !t).collect();
        // The row each parameter answers into, where its arm can be reached.
        let mut into: Vec<u32> = vec![u32::MAX; refused.len()];
        for (&(_, arity), &(start, end, base)) in self.groups.iter() {
            for &i in &self.members[start as usize..end as usize] {
                for p in 0..arity as u32 {
                    let at = (self.starts[i] + p) as usize;
                    into[at] = base + p;
                    rows[(base + p) as usize] |= refused[at] & !self.shadow[at];
                }
                // nothing under an arm that takes everything is run
                if self.program.fns[i].params.iter().all(open) {
                    break;
                }
            }
        }
        edges.retain(|&(from, _)| into[from as usize] != u32::MAX);
        // A caller is as likely written above what it calls as below it, so
        // the passes go each way in turn.
        let mut hand_on = |&(from, to): &(u32, u32)| {
            let more = rows[to as usize] & !self.shadow[from as usize];
            let row = &mut rows[into[from as usize] as usize];
            let moved = more & !*row != 0;
            *row |= more;
            moved
        };
        while edges.iter().rev().fold(false, |moved, edge| hand_on(edge) | moved)
            && edges.iter().fold(false, |moved, edge| hand_on(edge) | moved)
        {}
        rows
    }

    fn stmts(
        &self,
        body: &'a [Stmt],
        held: &mut Vec<(&'a str, u32)>,
        edges: &mut Vec<(u32, u32)>,
        refused: &mut [Set],
    ) {
        let mark = held.len();
        for stmt in body {
            match stmt {
                Stmt::Bind { pattern: Pattern::Var(name, _), expr: Expr::Ident(of, ..) } => {
                    held.push((name, row(held, of).unwrap_or(LOCAL)));
                }
                Stmt::Bind { pattern, expr } => {
                    self.walk(expr, held, edges, refused);
                    local_names(pattern, held);
                }
                Stmt::Expr(expr) => self.walk(expr, held, edges, refused),
            }
        }
        held.truncate(mark);
    }

    fn walk(
        &self,
        e: &'a Expr,
        held: &mut Vec<(&'a str, u32)>,
        edges: &mut Vec<(u32, u32)>,
        refused: &mut [Set],
    ) {
        match e {
            Expr::Block(body, _) => return self.stmts(body, held, edges, refused),
            Expr::Guard { cond, early, rest, .. } => {
                self.walk(cond, held, edges, refused);
                self.walk(early, held, edges, refused);
                return self.stmts(rest, held, edges, refused);
            }
            Expr::Lambda { params, body, .. } => {
                let mut inner = held.clone();
                inner.extend(params.iter().map(|(p, _)| (p.as_str(), LOCAL)));
                return self.walk(body, &mut inner, edges, refused);
            }
            Expr::BinOp { op, lhs, rhs, .. } if !matches!(*op, "==" | "!=") => {
                let arms = self.groups.get(&(*op, 2));
                for (pos, side) in [lhs, rhs].into_iter().enumerate() {
                    if let Some(at) = named_row(held, side) {
                        match arms {
                            Some(&(.., base)) => edges.push((at, base + pos as u32)),
                            None => refused[at as usize] |= NAMED,
                        }
                    }
                }
            }
            Expr::Field { base, name, .. } => {
                if let Some(at) = named_row(held, base) {
                    refused[at as usize] |= (self.without_field)(NAMED, name);
                }
            }
            Expr::Index { base, .. } => {
                if let Some(at) = named_row(held, base) {
                    refused[at as usize] |= NAMED;
                }
            }
            Expr::App { head, args, .. } => {
                if let Expr::Ident(name, ..) = head.as_ref() {
                    for (pos, arg) in args.iter().enumerate() {
                        let Some(at) = named_row(held, arg) else { continue };
                        if let Some(field) = getter_field(name) {
                            refused[at as usize] |= (self.without_field)(NAMED, field);
                        } else if is_local(held, name) {
                            // a parameter called as a function is not the
                            // group an import gave the same name
                        } else if let Some(&(.., base)) = self.groups.get(&(&**name, args.len())) {
                            edges.push((at, base + pos as u32));
                        } else if crate::infer::builtin_checked(name, pos)
                            .is_some_and(|takes| takes & REC == 0)
                        {
                            refused[at as usize] |= NAMED;
                        }
                    }
                }
            }
            _ => {}
        }
        crate::for_each_child(e, |c| self.walk(c, held, edges, refused));
    }
}

/// The row of a name a body binds that is no parameter's value.
const LOCAL: u32 = u32::MAX;

fn row(held: &[(&str, u32)], name: &str) -> Option<u32> {
    held.iter().rev().find(|(n, _)| *n == name).map(|&(_, at)| at).filter(|&at| at != LOCAL)
}

/// Whether the body binds `name`, so that it is no declaration's.
fn is_local(held: &[(&str, u32)], name: &str) -> bool {
    held.iter().any(|(n, _)| *n == name)
}

/// Puts the names `pat` binds among those a body holds.
fn local_names<'a>(pat: &'a Pattern, held: &mut Vec<(&'a str, u32)>) {
    crate::check::for_each_param_name(pat, &mut |name| held.push((name, LOCAL)));
}

fn named_row(held: &[(&str, u32)], e: &Expr) -> Option<u32> {
    match e {
        Expr::Ident(name, ..) => row(held, name),
        _ => None,
    }
}

/// Which outcomes each parameter hands back to its caller.
///
/// A parameter's set joins every call, so an outcome is not carried into the
/// body and the answer does not hold it either. A declaration whose tail is
/// one of its own parameters answers what that call was handed, and this says
/// for each parameter which outcomes those can be: all a bare name takes,
/// less what the arms above took.
#[derive(Default)]
pub struct Returned {
    /// By parameter, in the flat rows: handed back as the answer.
    pub answered: Vec<Set>,
    /// Handed back as what an effect hands over, by `effect r`.
    pub yielded: Vec<Set>,
    /// By declaration, the parameter that is the whole of its body: `r`, or
    /// `effect r` where the second word is true.
    pub whole: Vec<Option<(u32, bool)>>,
}

/// The parameter a body is, when it is nothing else.
fn whole(d: &FnDecl) -> Option<(u32, bool)> {
    let [Stmt::Expr(e)] = d.body.as_slice() else { return None };
    let (name, inside) = match e {
        Expr::Ident(name, ..) => (name, false),
        Expr::App { head, args, piped: false, .. } => match (head.as_ref(), args.as_slice()) {
            (Expr::Ident(f, ..), [Expr::Ident(name, ..)]) if f == "effect" => (name, true),
            _ => return None,
        },
        _ => return None,
    };
    let at = d.params.iter().position(|p| match p {
        Pattern::Var(n, _) => n == name,
        // an effect around one is left to the effect's own yield
        Pattern::Annotated { name: n, .. } => n == name && !inside,
        _ => false,
    })?;
    Some((at as u32, inside))
}

/// A parameter in a tail: itself, or handed to a group's position there.
struct Back {
    param: u32,
    inside: bool,
    group: Option<(u32, u32, u32)>,
}

impl Returned {
    pub fn of(refusals: &Refusals, types: &HashMap<&str, usize>, outcomes: &Outcomes) -> Returned {
        let mut found: Vec<Back> = Vec::new();
        let count = refusals.shadow.len();
        let mut may: Vec<Set> = vec![0; count];
        for (i, d) in refusals.program.fns.iter().enumerate() {
            let mut held: Vec<(&str, u32)> = Vec::new();
            for (p, pat) in d.params.iter().enumerate() {
                if let Pattern::Var(name, _) | Pattern::Annotated { name, .. } = pat {
                    let at = refusals.starts[i] + p as u32;
                    may[at as usize] = outcomes.taken(pat, types) & !refusals.shadow[at as usize];
                    held.push((name, at));
                } else {
                    local_names(pat, &mut held);
                }
            }
            if held.iter().any(|&(_, at)| at != LOCAL) {
                refusals.back(&d.body, &mut held, false, &mut found);
            }
        }
        let mut out = Returned {
            answered: vec![0; count],
            yielded: vec![0; count],
            whole: refusals.program.fns.iter().map(whole).collect(),
        };
        loop {
            let mut moved = false;
            for b in &found {
                let (answered, yielded) = match b.group {
                    None => (NAMED, 0),
                    Some((start, end, pos)) => refusals.members[start as usize..end as usize]
                        .iter()
                        .map(|&k| (refusals.starts[k] + pos) as usize)
                        .fold((0, 0), |(a, y), at| (a | out.answered[at], y | out.yielded[at])),
                };
                let at = b.param as usize;
                let (answered, yielded) = match b.inside {
                    true => (0, answered | yielded),
                    false => (answered, yielded),
                };
                for (row, more) in [(&mut out.answered, answered), (&mut out.yielded, yielded)] {
                    let more = more & may[at] & !row[at];
                    moved |= more != 0;
                    row[at] |= more;
                }
            }
            if !moved {
                return out;
            }
        }
    }
}

impl<'a> Refusals<'_, 'a> {
    /// The parameters among `held` that the end of a body hands back.
    fn back(
        &self,
        body: &'a [Stmt],
        held: &mut Vec<(&'a str, u32)>,
        inside: bool,
        out: &mut Vec<Back>,
    ) {
        let mark = held.len();
        for stmt in body {
            match stmt {
                Stmt::Bind { pattern: Pattern::Var(name, _), expr: Expr::Ident(of, ..) } => {
                    held.push((name, row(held, of).unwrap_or(LOCAL)));
                }
                Stmt::Bind { pattern, .. } => local_names(pattern, held),
                Stmt::Expr(e) => self.tail_back(e, held, inside, out),
            }
        }
        held.truncate(mark);
    }

    fn tail_back(
        &self,
        e: &'a Expr,
        held: &mut Vec<(&'a str, u32)>,
        inside: bool,
        out: &mut Vec<Back>,
    ) {
        match e {
            Expr::Ident(name, ..) => {
                if let Some(param) = row(held, name) {
                    out.push(Back { param, inside, group: None });
                }
            }
            Expr::Block(body, _) => self.back(body, held, inside, out),
            Expr::Guard { early, rest, .. } => {
                self.tail_back(early, held, inside, out);
                self.back(rest, held, inside, out);
            }
            Expr::App { head, args, piped, .. } => match head.as_ref() {
                // what a step's lambda ends in is what the chain hands over
                Expr::Lambda { params, body, .. } => {
                    let mut inner = held.clone();
                    inner.extend(params.iter().map(|(p, _)| (p.as_str(), LOCAL)));
                    self.tail_back(body, &mut inner, inside || *piped, out);
                }
                Expr::Ident(..) if *piped => {}
                Expr::Ident(name, ..) => match (name.as_str(), args.as_slice()) {
                    ("if", [_, a, b]) => {
                        self.tail_back(a, held, inside, out);
                        self.tail_back(b, held, inside, out);
                    }
                    ("effect" | "builtin_effect", [of]) => self.tail_back(of, held, true, out),
                    // an argument written out picks among the arms, and what
                    // the others hand back is not this call's
                    _ if args.iter().any(|a| matches!(a, Expr::Int(..) | Expr::Str(..))) => {}
                    (name, _) if is_local(held, name) => {}
                    (name, _) => {
                        let Some(&(start, end, _)) = self.groups.get(&(name, args.len())) else {
                            return;
                        };
                        for (pos, arg) in args.iter().enumerate() {
                            if let Some(param) = named_row(held, arg) {
                                let group = Some((start, end, pos as u32));
                                out.push(Back { param, inside, group });
                            }
                        }
                    }
                },
                _ => {}
            },
            _ => {}
        }
    }
}
