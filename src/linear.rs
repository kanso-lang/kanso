//! Which `push` call sites operate on a uniquely-owned list, so the runtime can
//! extend it in place instead of allocating a fresh header per element. This is
//! the uniqueness layer of Perceus: the accumulator threaded through the JSON
//! scanner is created once as `[]` and moved from `push` to `push`, never
//! duplicated, so its header refcount is always one and the copy is pure waste.
//!
//! Unsoundness here is memory corruption — mutating a list another reference
//! still sees — so the analysis is conservative. A push is marked in place only
//! when its list argument is provably unique: it traces back to a fresh `[]`
//! through a chain in which every step is *moved* (used exactly once) and never
//! aliased. Anything the analysis can't follow leaves the push allocating.

use crate::ast::{Expr, FnDecl, Pattern, Program, Stmt, TemplatePart};
use crate::hash::{Map as HashMap, Set as HashSet};
use std::borrow::Cow;

mod builders;
mod records;
mod uses;

pub use builders::string_builders;
use builders::{joins_onto, only_rendered, string_builders_with};
pub use records::reusable_records;
use records::reusable_records_with;
use uses::{
    count_in_expr, count_uses, effective_uses, effective_uses_at, effective_uses_in,
    effective_uses_of_field, held_by_condition, held_in_body, uses_around_a_join, writes_into,
};

/// Push call sites, keyed `(file, line, col)`, whose list argument is uniquely
/// owned and may be extended in place.
/// What the emitter asks the linearity analysis for, in one answer.
pub type EmitterFacts = (
    HashSet<(std::sync::Arc<str>, usize, usize)>,
    HashMap<(std::sync::Arc<str>, usize, usize), String>,
    (Sites, Slots, Sites),
    FieldHomes,
);

/// The fields a loop joins onto, by the group and position of each parameter
/// whose record holds one.
pub type FieldHomes = HashMap<(String, usize), Vec<(usize, String)>>;

/// The three linearity answers the emitter needs, from ONE `Analysis`.
///
/// `in_place_pushes`, `reusable_records` and `string_builders` each built their
/// own, and `codegen::emit_ir` calls all three on consecutive lines. So the
/// same whole-program analysis was built three times from the same program:
/// 25,468,138, 25,468,351 and 25,482,737 instructions in a `kanso build
/// bench/runbench`, one call each, **76.4 million of a 657.7 million build**.
///
/// The three wrappers stay, because the corpus and a dozen specs call them one
/// at a time and building an `Analysis` for one question is the right cost when
/// only one is asked.
pub fn for_the_emitter(program: &Program) -> EmitterFacts {
    let analysis = Analysis::new(program);
    let builders = string_builders_with(&analysis, program);
    let fields = builders::joined_fields(&analysis, &builders.1);
    (in_place_pushes_with(&analysis), reusable_records_with(&analysis, program), builders, fields)
}

/// Both of the interpreter's questions from one `Analysis`: where a push
/// writes in place, and where a template joins onto a string. Building one per
/// question cost a run that asked both about 35 million instructions twice
/// over on the interpreted corpus, and keeping the analysis for the run's
/// second question held it in memory for the whole run.
pub fn for_the_interpreter(
    program: &Program,
) -> (HashSet<(std::sync::Arc<str>, usize, usize)>, Sites) {
    let analysis = Analysis::new(program);
    (in_place_pushes_with(&analysis), string_builders_with(&analysis, program).0)
}

pub fn in_place_pushes(program: &Program) -> HashSet<(std::sync::Arc<str>, usize, usize)> {
    in_place_pushes_with(&Analysis::new(program))
}

/// The body of `in_place_pushes`, reading an `Analysis` it was handed.
fn in_place_pushes_with(analysis: &Analysis) -> HashSet<(std::sync::Arc<str>, usize, usize)> {
    let mut out = HashSet::default();
    for decl in &analysis.real {
        collect_pushes(analysis, decl, &decl.body, &mut out);
    }
    analysis.only_agreed(&mut out, |d, out| collect_pushes(analysis, d, &d.body, out));
    out
}

/// Write sites whose container argument is a name read once, on every path,
/// in the declaration that holds it: a parameter or a local that the write
/// moves. `in_place_pushes` proves more, that every caller hands that name a
/// value nobody else holds; this proves only the half a frame can see.
///
/// The interpreter asks it where the stronger proof failed. Its values count
/// their holders, and a moved name's binding is one of them, so a count of two
/// at the write (the argument and that binding) says nobody else can read the
/// value. A loop whose seed is also read by its caller then copies once, on
/// its first lap, where it used to copy on every lap: 40,000 pushes onto a
/// shared seed took 8.4 seconds interpreted and 5 milliseconds compiled.
///
/// No `Analysis` is built: the question is local, and building one is the
/// fixpoint over the whole program the interpreter otherwise avoids.
pub fn moved_writes(program: &Program) -> HashSet<(std::sync::Arc<str>, usize, usize)> {
    let mut out = HashSet::default();
    for decl in real_fns(program) {
        for stmt in &decl.body {
            let e = stmt.expr();
            walk_for_moved(decl, e, &mut out);
        }
    }
    out
}

/// The builtins that append onto a byte builder, each `name acc x`, and write
/// into `acc` where nobody else holds it, as a pattern over the name. A
/// pattern rather than a function, so a site that adds names of its own still
/// tells them all apart in one match.
macro_rules! appends_bytes {
    () => {
        "append"
            | "builtin_append"
            | "builtin_append_escaped"
            | "builtin_append_key"
            | "builtin_append_string"
    };
}
pub(crate) use appends_bytes;

/// The two-argument builtins that write into their first argument where
/// nobody else holds it: `push` onto a list, `delete` from a map, and the
/// byte appends.
macro_rules! grows_first {
    () => {
        "push" | "delete" | appends_bytes!()
    };
}
pub(crate) use grows_first;

fn walk_for_moved(decl: &FnDecl, e: &Expr, out: &mut HashSet<(std::sync::Arc<str>, usize, usize)>) {
    // A lambda may run after the frame that mentions the name once has read it
    // again, or more than once, so no write inside one is moved.
    if matches!(e, Expr::Lambda { .. }) {
        return;
    }
    if let Expr::App { head, args, span, .. } = e {
        let writes = match head.as_ref() {
            Expr::Ident(n, _, _) => match n.as_str() {
                grows_first!() => args.len() == 2,
                "put" => args.len() == 3,
                _ => false,
            },
            _ => false,
        };
        if writes {
            if let Some(Expr::Ident(var, _, _)) = args.first() {
                let named = decl.params.iter().any(|p| p.bound() == Some(var))
                    || bound_in(&decl.body, var).is_some();
                if named && effective_uses(var, &decl.body) <= 1 {
                    out.insert((decl.file.clone(), span.line as usize, span.col as usize));
                }
            }
        }
    }
    for child in child_exprs(e) {
        walk_for_moved(decl, child, out);
    }
}

/// The declarations as they were written, each once.
///
/// Importing a name enrolls a bare-named clone of the declaration so both
/// spellings dispatch, and a module that declares a name its import exports
/// holds a clone of its own arms beside the import's. A question about one
/// body has one answer for the clone and the original.
fn real_fns(program: &Program) -> impl Iterator<Item = &FnDecl> {
    program.fns.iter().filter(|d| !d.synthetic)
}

/// Every spelling the module graph gives std/list's `fold`: bare in its own
/// module, qualified once per import hop, and the enrolled clones of each.
/// The accumulator dispensation keys on this set because a fixed spelling
/// list cannot know how deeply an importer's importer qualified the name.
pub fn fold_spellings(program: &Program) -> HashSet<String> {
    program
        .fns
        .iter()
        .filter(|d| d.file.starts_with("std/list") && d.params.len() == 3)
        .filter(|d| crate::ast::split_qual(&d.name).map(|(_, s)| s).unwrap_or(&d.name) == "fold")
        .map(|d| d.name.clone())
        .collect()
}

/// A function some fold is given, `list/fold xs (state "" 0) (st x -> ...)`.
/// The fold calls it once an element with the last answer, so what reaches its
/// first parameter is a seed or an answer of its own.
struct Folder<'a> {
    /// What each fold starts from, and the declaration that writes the fold.
    seeds: Vec<(&'a FnDecl, &'a Expr)>,
    /// A lambda, as a declaration of its own. A folder with a name is the
    /// group of that name.
    lambda: Option<FnDecl>,
}

/// A parameter: its function's name and arity, and its position.
type Slot<'a> = (&'a str, usize, usize);

/// What `Analysis::wanted` finds asked of a parameter.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Want {
    /// Whether every caller hands it over.
    Whole,
    /// That, and whether nothing else holds each of its fields.
    Fields,
}

type Wanted<'a> = (Slot<'a>, Want);

/// The name a fold's lambda is kept under. No source name holds a space.
fn folder_name(ctx: &FnDecl, span: crate::diag::Span) -> String {
    format!("{} {}:{}", ctx.file, span.line, span.col)
}

struct Analysis<'a> {
    program: &'a Program,
    /// The declarations the analysis reasons from: each as it was written, and
    /// each clone some call names. A clone nothing names is left out, because
    /// it answers every question about its call sites yes for free.
    real: Vec<&'a FnDecl>,
    /// The declarations in `real` that are one piece of source under several
    /// names. What the analysis grants is keyed by source position, so a write
    /// is in place only where every one of them proves it: a call to the clone
    /// runs the lines the original was asked about.
    copies: Vec<Vec<&'a FnDecl>>,
    /// Declared type names, so a constructor call can be recognised.
    types: HashSet<String>,
    /// (function name, arity, param index) positions that receive a uniquely
    /// owned list at every call site and are moved (used at most once) in body.
    linear_params: Slots,
    /// (function name, arity) groups whose result is a freshly-built unique list.
    returns_unique: HashSet<(String, usize)>,
    /// The spellings that resolve to std/list's `fold` in this program.
    folds: HashSet<String>,
    /// Every declaration of a group, by name and arity, collected in one walk.
    ///
    /// `group` used to answer this by scanning `program.fns` end to end and
    /// collecting the matches into a fresh `Vec`, and the fixpoint asks it once
    /// per parameter and once per group on every round. That is a question
    /// about the whole program asked once per name, the shape kanso#1464,
    /// kanso#1468 and kanso#1473 each removed from somewhere else, and it was
    /// the largest single item left in `kanso build bench/runbench`: 151.8
    /// million instructions, 17.6% of the build, almost all of it in the
    /// collect.
    groups: crate::hash::Map<&'a str, Vec<&'a FnDecl>>,
    /// Every name the program mentions as a VALUE rather than calls, read off
    /// the program in one walk instead of once per question.
    mentions: Mentions<'a>,
    /// (function, arity, parameter, field): every call hands in, at that
    /// parameter, a record whose field holds a value nothing else holds.
    /// Seeded only with the fields some push, put or concat writes through.
    field_params: HashSet<(String, usize, usize, String)>,
    /// (function, arity, field): every arm returns a record whose field
    /// holds a value nothing else holds.
    returns_field: HashSet<(String, usize, String)>,
    /// The record parameters every caller hands over, read before the field
    /// sets are filled, so asking it never reaches a field read.
    records_handed: HashSet<(String, usize, usize)>,
    /// `returns_unique` for the groups that answer a record parameter
    /// `records_handed` names, filled with it: a step that hands its record
    /// back whole on some laps and rebuilds it from its fields on the others.
    records_answered: HashSet<(String, usize)>,
    /// The functions folds are given, by the name `field_fixpoint` asks for
    /// each under.
    folders: crate::hash::Map<String, Folder<'a>>,
    /// Each record type's fields in the order its constructor takes them.
    type_fields: crate::hash::Map<String, Vec<String>>,
    /// (function, arity, parameter): every call hands in, at that parameter,
    /// a map whose values nothing but the map holds, and no arm keeps one.
    /// Seeded only with the parameters some arm takes an element out of.
    elems_params: HashSet<(String, usize, usize)>,
    /// (function, arity): every arm answers a map whose values nothing but
    /// the map holds, so a helper that takes an element out and puts it back
    /// hands its loop the same promise.
    returns_elems: HashSet<(String, usize)>,
    /// By function, the (arity, parameter) pairs where every arm answers
    /// that parameter, mentioned nowhere else, or a fresh literal, so the
    /// result is unique wherever the argument is. `fn or_map none` answers
    /// `{}` and `fn or_map m` answers `m`. Asked per call, so one caller
    /// handing in a shared value costs only that call.
    passes: crate::hash::Map<String, Vec<(usize, usize)>>,
}

/// Where a name occurs, gathered once, so `escapes_as_value` stops re-walking
/// the whole program for every (name, arity) it is asked about.
///
/// `mentioned_as_value(e, name, arity)` was true exactly when some occurrence
/// of `Ident(name)` was not the head of an application of `arity` arguments.
/// So the question needs two facts per name and nothing else: whether it ever
/// occurs OUTSIDE an application head, and which argument counts it heads an
/// application with. Both are properties of the program alone, so neither
/// moves while the fixpoint runs and both can be read before it starts.
///
/// It was 8.77% of a `kanso build` on a forty-line program, with its share of
/// `child_exprs` on top, because the fixpoint asked it once per parameter per
/// round and each ask walked every expression in the program.
#[derive(Default)]
struct Mentions<'a> {
    /// Names that occur somewhere other than as an application head.
    bare: HashSet<&'a str>,
    /// For each name, the argument counts it heads an application with.
    heads: HashMap<&'a str, Vec<usize>>,
    /// For each name, the arities the program declares a group at.
    declared: HashMap<&'a str, Vec<usize>>,
    /// For each name, the declarations whose body mentions it at all, as
    /// indices into `program.fns`. A declaration that never names a group
    /// cannot hold a call to it, so `callers_hand_over` has nothing to find
    /// there and walking it is the whole of the cost.
    in_decl: HashMap<&'a str, Vec<usize>>,
}

impl<'a> Mentions<'a> {
    fn of(program: &'a Program) -> Self {
        let mut m = Mentions::default();
        for decl in &program.fns {
            let at = m.declared.entry(decl.name.as_str()).or_default();
            if !at.contains(&decl.params.len()) {
                at.push(decl.params.len());
            }
        }
        for (d, decl) in program.fns.iter().enumerate() {
            for stmt in &decl.body {
                let e = stmt.expr();
                m.walk(e, d);
            }
        }
        m
    }

    fn walk(&mut self, e: &'a Expr, d: usize) {
        match e {
            // `&name` hands the group on to be called with arguments no call
            // site here spells out, which is a mention as a value. It has no
            // children, so the walk below would pass it by unrecorded.
            Expr::Ident(n, _, _) | Expr::Partial(n, _) => {
                self.bare.insert(n.as_str());
                self.saw(n.as_str(), d);
            }
            Expr::App { head, args, .. } => {
                match head.as_ref() {
                    Expr::Ident(n, _, _) => {
                        let seen = self.heads.entry(n.as_str()).or_default();
                        if !seen.contains(&args.len()) {
                            seen.push(args.len());
                        }
                        self.saw(n.as_str(), d);
                    }
                    other => self.walk(other, d),
                }
                for a in args {
                    self.walk(a, d);
                }
            }
            _ => {
                for c in child_exprs(e) {
                    self.walk(c, d);
                }
            }
        }
    }

    /// Declarations are walked in order, so the last index recorded for a name
    /// is the only one that can repeat.
    fn saw(&mut self, name: &'a str, d: usize) {
        let seen = self.in_decl.entry(name).or_default();
        if seen.last() != Some(&d) {
            seen.push(d);
        }
    }

    /// Whether some application in the program calls `name` with `arity`
    /// arguments, read off the heads already gathered.
    fn called_at(&self, name: &str, arity: usize) -> bool {
        self.heads.get(name).is_some_and(|ks| ks.contains(&arity))
    }

    /// The declarations that could hold a call to `name`, and no others.
    fn mentioning(&self, name: &str) -> &[usize] {
        self.in_decl.get(name).map_or(&[], |v| v.as_slice())
    }

    /// The same answer `mentioned_as_value` gave, read off the two sets: a bare
    /// occurrence escapes at every arity, and an application head escapes at
    /// every arity but its own. A head whose count is another group's arity
    /// calls that group, so it says nothing about this one: regexp's
    /// `swapped c` turned off the builder in its seven-argument `swapped`, and
    /// `replace_all` copied its whole answer once per match.
    fn escapes(&self, name: &str, arity: usize) -> bool {
        let declared = self.declared.get(name).map_or(&[][..], |v| v.as_slice());
        self.bare.contains(name)
            || self
                .heads
                .get(name)
                .is_some_and(|ks| ks.iter().any(|k| *k != arity && !declared.contains(k)))
    }
}

/// The groups of declarations that share a source position, where a clone is
/// one of them.
fn copies_of<'a>(real: &[&'a FnDecl]) -> Vec<Vec<&'a FnDecl>> {
    fn at(d: &FnDecl) -> (&str, u32, u32, usize) {
        (&d.file, d.span.line, d.span.col, d.params.len())
    }
    let mut by_site: crate::hash::Map<_, Vec<&'a FnDecl>> =
        real.iter().filter(|d| d.synthetic).map(|d| (at(d), Vec::new())).collect();
    if by_site.is_empty() {
        return Vec::new();
    }
    for d in real {
        if let Some(copies) = by_site.get_mut(&at(d)) {
            copies.push(d);
        }
    }
    by_site.into_values().filter(|copies| copies.len() > 1).collect()
}

impl<'a> Analysis<'a> {
    /// Drops from `sites` each one that some copies of a declaration prove and
    /// others do not. `prove` adds what one declaration proves.
    fn only_agreed(&self, sites: &mut Sites, prove: impl Fn(&FnDecl, &mut Sites)) {
        for copies in &self.copies {
            let proved: Vec<Sites> = copies
                .iter()
                .map(|d| {
                    let mut out = Sites::default();
                    prove(d, &mut out);
                    out
                })
                .collect();
            for site in proved.iter().flatten() {
                if !proved.iter().all(|p| p.contains(site)) {
                    sites.remove(site);
                }
            }
        }
    }

    /// Whether `decl` is one of `real`.
    fn reasons_from(&self, decl: &FnDecl) -> bool {
        !decl.synthetic || self.mentions.in_decl.contains_key(decl.name.as_str())
    }

    fn is_copied(&self, decl: &FnDecl) -> bool {
        self.copies.iter().flatten().any(|d| std::ptr::eq(*d, decl))
    }

    fn new(program: &'a Program) -> Self {
        // Linearity is cyclically self-supporting (the accumulator's uniqueness
        // rests on the next hop's, which rests back on it), so this is a
        // *greatest* fixpoint: assume every parameter is linear and every group
        // returns a unique list, then remove any the code disproves. Removal is
        // monotone, so it converges, and a value stays "unique" only if nothing
        // ever aliases it — the sound direction for an in-place mutation.
        let types: HashSet<String> = program.types.iter().map(|t| t.name.clone()).collect();
        let folds = fold_spellings(program);
        let mentions = Mentions::of(program);
        // Keyed by NAME alone, not by (name, arity). A tuple key would have to
        // be built from a `&'a str` at every lookup, and the names the fixpoint
        // holds are borrowed from its own sets rather than from the program;
        // a `&str` key borrows as `str` and takes them as they are. Arity is
        // filtered off the result, which is one to three declarations.
        let mut groups: crate::hash::Map<&'a str, Vec<&'a FnDecl>> = crate::hash::Map::default();
        for decl in program.fns.iter() {
            groups.entry(decl.name.as_str()).or_default().push(decl);
        }
        let real: Vec<&FnDecl> = program
            .fns
            .iter()
            .filter(|d| !d.synthetic || mentions.in_decl.contains_key(d.name.as_str()))
            .collect();
        let passes = passes_through(&real);
        let mut a = Analysis {
            program,
            copies: copies_of(&real),
            real,
            types,
            groups,
            linear_params: Slots::default(),
            returns_unique: HashSet::default(),
            folds,
            mentions,
            field_params: HashSet::default(),
            returns_field: HashSet::default(),
            records_handed: HashSet::default(),
            records_answered: HashSet::default(),
            folders: crate::hash::Map::default(),
            elems_params: HashSet::default(),
            returns_elems: HashSet::default(),
            passes,
            type_fields: program
                .types
                .iter()
                .map(|t| (t.name.clone(), t.fields.iter().map(|(f, _, _)| f.clone()).collect()))
                .collect(),
        };
        // A parameter enters the set only if the half of its linearity
        // that no removal can change already holds: every arm moves it, and
        // the group is called by name where a call can be seen. Asked once
        // here, those were asked again on every fixpoint round for every
        // parameter still standing, and the arm half's use count was 10.0M of
        // the 204.5M the tab spends compiling `bench/interp_corpus`. The
        // fixpoint then asks only the call sites, which are what removal
        // changes. A greatest fixpoint has one answer whichever order the
        // removals come in, so the set it ends on is the same set.
        let mut seeds = Vec::new();
        for decl in &a.real {
            a.returns_unique.insert((decl.name.clone(), decl.params.len()));
            for i in 0..decl.params.len() {
                seeds.push((decl.name.clone(), decl.params.len(), i));
            }
        }
        for (name, arity, i) in seeds {
            if a.arms_move(&name, arity, i) && a.called_by_name(&name, arity) {
                a.linear_params.insert((name, arity, i));
            }
        }
        a.seed_elems();
        a.fixpoint();
        // a dropped map parameter can take back a take the fixpoint granted,
        // and a dropped list parameter a call site the map one relied on
        while a.drop_elems() {
            a.fixpoint();
        }
        a.field_fixpoint();
        a
    }

    /// Which written fields hold a value nothing else holds.
    ///
    /// `bag (b.count + 1) (push b.items i)` copies the list on every call
    /// unless the push may write into it, and a record handed over whole
    /// says nothing about its fields: `bag 0 xs` twice shares `xs`. The field
    /// is alone when every record that reaches the parameter was built with
    /// a unique value there, or passed through from a parameter or a group
    /// whose records were. That is cyclic in the same way linearity is, so
    /// it is a greatest fixpoint of its own, run after the first so that
    /// nothing in the first reads a field fact.
    fn field_fixpoint(&mut self) {
        let written = written_fields(&self.real);
        if written.is_empty() {
            return;
        }
        for decl in &self.real {
            let group = (decl.name.clone(), decl.params.len());
            for f in &written {
                self.returns_field.insert((group.0.clone(), group.1, f.clone()));
            }
            if !self.returns_unique.contains(&group) {
                self.records_answered.insert(group);
            }
        }
        // Every call site hands the record over is a greatest fixpoint too: a
        // loop that hands its record back whole from one arm of an `if`, and a
        // rebuilt one from the other, hands it over exactly when its own
        // callers do. It starts from every parameter called by name that
        // something asks about, and loses those whose call sites refuse under
        // what is left.
        self.folders = self.gather_folders();
        let wanted = self.wanted(&written);
        let called =
            wanted.into_iter().filter(|((name, arity, _), _)| self.called_by_name(name, *arity));
        let named = called.map(|((name, arity, i), want)| (name.to_string(), arity, i, want));
        let folded = self.folders.keys().map(|name| (name.clone(), 2, 0, Want::Fields));
        for (name, arity, i, want) in named.chain(folded).collect::<Vec<_>>() {
            if want == Want::Fields {
                let fields = written.iter().map(|f| (name.clone(), arity, i, f.clone()));
                self.field_params.extend(fields);
            }
            self.records_handed.insert((name, arity, i));
        }
        // An entry goes the moment its check fails, rather than at the end of
        // the lap, so a refusal that cascades through a chain of calls is
        // seen by the next entry asked rather than the next lap. Each check
        // only turns from yes to no as the sets lose entries, so a no read
        // against a larger set is a no against the fixpoint, and the order
        // the entries are asked in cannot change what is left.
        loop {
            let mut changed = false;
            let handed: Vec<_> = self.records_handed.iter().cloned().collect();
            for k in handed {
                let folded = |ctx: &FnDecl, e: &Expr| self.unique_in(e, ctx, None);
                // Every caller of a linear parameter hands it over by the facts
                // the first fixpoint left, and these only add to them.
                let handed = self.linear_params.contains(&k.0, k.1, k.2)
                    || self.call_sites_hand_over(&k.0, k.1, k.2);
                if !handed || !self.folds_hand(&k.0, k.1, folded) {
                    self.records_handed.remove(&k);
                    changed = true;
                }
            }
            let answered: Vec<_> = self.records_answered.iter().cloned().collect();
            for k in answered {
                if !self.answers_alone(&k.0, k.1) {
                    self.records_answered.remove(&k);
                    changed = true;
                }
            }
            let params: Vec<_> = self.field_params.iter().cloned().collect();
            for k in params {
                let folded = |ctx: &FnDecl, e: &Expr| self.holds_field_alone(e, &k.3, ctx);
                if !self.fields_handed_over(&k.0, k.1, k.2, &k.3)
                    || !self.folds_hand(&k.0, k.1, folded)
                {
                    self.field_params.remove(&k);
                    changed = true;
                }
            }
            let returns: Vec<_> = self.returns_field.iter().cloned().collect();
            for k in returns {
                let (name, arity, f) = &k;
                let held = self.group(name, *arity).all(|d| {
                    matches!(d.body.last(), Some(Stmt::Expr(e)) if self.holds_field_alone(e, f, d))
                });
                if !held {
                    self.returns_field.remove(&k);
                    changed = true;
                }
            }
            if !changed {
                return;
            }
        }
    }

    /// What something asks of each parameter. A written field read off it, an
    /// answer, a binding or a fold's seed asks about its fields. A write into
    /// it, a join onto it and a constructor holding it or reading any field of
    /// it, which may build into its storage, ask only whether every caller
    /// hands it over. One handed to another parameter is asked what that one
    /// is. Every other parameter would be checked against each of
    /// its callers for an answer nobody reads.
    fn wanted(&self, written: &HashSet<String>) -> HashSet<Wanted<'a>> {
        struct Walk<'w, 'e> {
            a: &'w Analysis<'e>,
            written: &'w HashSet<String>,
            ctx: &'e FnDecl,
            wanted: HashSet<Wanted<'e>>,
            /// A parameter, and the one it is handed to.
            handed: Vec<(Slot<'e>, Slot<'e>)>,
            /// Inside a constructor's arguments.
            building: bool,
        }
        impl<'e> Walk<'_, 'e> {
            fn slot(&self, e: &Expr) -> Option<Slot<'e>> {
                let Expr::Ident(p, _, _) = e else { return None };
                let params = &self.ctx.params;
                let i = params.iter().position(|q| q.bound() == Some(p) && !q.is_number())?;
                Some((self.ctx.name.as_str(), params.len(), i))
            }
            fn want(&mut self, e: &Expr, want: Want) {
                self.wanted.extend(self.slot(e).map(|slot| (slot, want)));
            }
            fn see(&mut self, e: &'e Expr) {
                if let Some((_, f)) = field_read(e) {
                    let want = match self.written.contains(f) {
                        true => Want::Fields,
                        false if self.building => Want::Whole,
                        false => return,
                    };
                    return child_exprs(e).for_each(|p| self.want(p, want));
                }
                match e {
                    Expr::Ident(..) => self.want(e, Want::Fields),
                    Expr::App { head, args, .. } if !uses::is_if(e) => {
                        let Expr::Ident(callee, _, _) = head.as_ref() else {
                            return child_exprs(e).for_each(|c| self.see(c));
                        };
                        let folds = self.a.folds.contains(callee.as_str());
                        let builds = self.a.type_fields.contains_key(callee.as_str());
                        let outside = self.building;
                        self.building |= builds;
                        for (i, arg) in args.iter().enumerate() {
                            if folds || !matches!(arg, Expr::Ident(..)) {
                                self.see(arg);
                            } else if builds || self.a.group(callee, args.len()).next().is_none() {
                                self.want(arg, Want::Whole);
                            } else {
                                let to = (callee.as_str(), args.len(), i);
                                self.handed.extend(self.slot(arg).map(|from| (from, to)));
                            }
                        }
                        self.building = outside;
                    }
                    // an operand and an element's container are read and let
                    // go, and so is a piece of a template but the first
                    Expr::BinOp { .. } | Expr::Index { .. } | Expr::Str(..) => {
                        for (i, c) in child_exprs(e).enumerate() {
                            match c {
                                Expr::Ident(..) if i == 0 && matches!(e, Expr::Str(..)) => {
                                    self.want(c, Want::Whole)
                                }
                                Expr::Ident(..) => {}
                                _ => self.see(c),
                            }
                        }
                    }
                    _ => child_exprs(e).for_each(|c| self.see(c)),
                }
            }
        }
        let mut wanted = HashSet::default();
        let mut handed = Vec::new();
        for ctx in &self.real {
            let mut walk = Walk { a: self, written, ctx, wanted, handed, building: false };
            ctx.body.iter().for_each(|s| walk.see(s.expr()));
            (wanted, handed) = (walk.wanted, walk.handed);
        }
        loop {
            let before = wanted.len();
            for (from, to) in &handed {
                for want in [Want::Fields, Want::Whole] {
                    if wanted.contains(&(*to, want)) {
                        wanted.insert((*from, want));
                    }
                }
            }
            if wanted.len() == before {
                return wanted;
            }
        }
    }

    /// Every fold given this function as its folder hands it, seed and answers
    /// alike, a value `ok` takes. A function no fold is given has nothing to
    /// refuse.
    fn folds_hand(&self, name: &str, arity: usize, ok: impl Fn(&FnDecl, &Expr) -> bool) -> bool {
        let Some(folder) = self.folders.get(name).filter(|_| arity == 2) else { return true };
        let answers = |d: &FnDecl| matches!(d.body.last(), Some(Stmt::Expr(e)) if ok(d, e));
        folder.seeds.iter().all(|(ctx, seed)| ok(ctx, seed))
            && match &folder.lambda {
                Some(d) => answers(d),
                None => self.group(name, 2).all(answers),
            }
    }

    /// The folders of every fold written outside a lambda. A function named as
    /// a value anywhere else is called by somebody this cannot see, so it is
    /// left out.
    fn gather_folders(&self) -> crate::hash::Map<String, Folder<'a>> {
        fn walk<'a>(
            a: &Analysis<'a>,
            ctx: &'a FnDecl,
            e: &'a Expr,
            out: &mut crate::hash::Map<String, Folder<'a>>,
        ) {
            if matches!(e, Expr::Lambda { .. }) {
                return;
            }
            if let Expr::App { head, args, .. } = e {
                let folds =
                    matches!(head.as_ref(), Expr::Ident(n, _, _) if a.folds.contains(n.as_str()));
                match args.as_slice() {
                    [_, seed, Expr::Lambda { params, body, span }]
                        if folds && params.len() == 2 && !a.is_copied(ctx) =>
                    {
                        let name = folder_name(ctx, *span);
                        let lambda = FnDecl {
                            name: name.clone(),
                            is_pub: false,
                            written_pub: false,
                            span: *span,
                            params: params
                                .iter()
                                .map(|(n, at)| match n.as_str() {
                                    "_" => Pattern::Wildcard(*at),
                                    _ => Pattern::Var(crate::name::Name::new(n), *at),
                                })
                                .collect(),
                            body: vec![Stmt::Expr(body.as_ref().clone())],
                            file: ctx.file.clone(),
                            synthetic: false,
                            shades: None,
                        };
                        out.insert(name, Folder { seeds: vec![(ctx, seed)], lambda: Some(lambda) });
                    }
                    [_, seed, Expr::Ident(n, _, _)]
                        if folds
                            && a.group(n, 2).next().is_some()
                            && builders::only_folded(a, a.program, n) =>
                    {
                        out.entry(n.to_string())
                            .or_insert_with(|| Folder { seeds: Vec::new(), lambda: None })
                            .seeds
                            .push((ctx, seed));
                    }
                    _ => {}
                }
            }
            for c in child_exprs(e) {
                walk(a, ctx, c, out);
            }
        }
        let mut out = crate::hash::Map::default();
        for decl in &self.real {
            for stmt in &decl.body {
                walk(self, decl, stmt.expr(), &mut out);
            }
        }
        out
    }

    /// Every call to the group hands in, at `i`, a record whose field `f` is
    /// alone. A call under a lambda runs when somebody else decides, so it
    /// answers no.
    fn fields_handed_over(&self, name: &str, arity: usize, i: usize, f: &str) -> bool {
        self.mentions.mentioning(name).iter().all(|&d| {
            let caller = &self.program.fns[d];
            caller.body.iter().all(|stmt| {
                let e = stmt.expr();
                self.field_sites_alone(caller, e, (name, arity, i, f), false)
            })
        })
    }

    fn field_sites_alone(
        &self,
        ctx: &FnDecl,
        e: &Expr,
        q: (&str, usize, usize, &str),
        under_lambda: bool,
    ) -> bool {
        let (name, arity, i, f) = q;
        if let Expr::App { head, args, .. } = e {
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == name)
                && args.len() == arity
                && (under_lambda || !self.holds_field_alone(&args[i], f, ctx))
            {
                return false;
            }
        }
        let inner = under_lambda || matches!(e, Expr::Lambda { .. });
        child_exprs(e).all(|c| self.field_sites_alone(ctx, c, q, inner))
    }

    /// The record `e` evaluates to holds, in field `f`, a value nothing else
    /// holds.
    ///
    /// `f` may be a path, `box.out`: then the record in `box` is alone, and
    /// holds `out` alone.
    fn holds_field_alone(&self, e: &Expr, f: &str, ctx: &FnDecl) -> bool {
        if let Some((p, held)) = field_path(e) {
            let slot = ctx.params.iter().position(|q| q.bound() == Some(p));
            return slot.is_some_and(|j| {
                let path = format!("{held}{PATH}{f}");
                self.field_params.contains(&(ctx.name.clone(), ctx.params.len(), j, path))
            });
        }
        match e {
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                    self.holds_field_alone(&args[1], f, ctx)
                        && self.holds_field_alone(&args[2], f, ctx)
                }
                Expr::Ident(n, _, _) => match self.type_fields.get(n.as_str()) {
                    Some(fields) => {
                        let (first, rest) = match f.split_once(PATH) {
                            Some((first, rest)) => (first, Some(rest)),
                            None => (f, None),
                        };
                        fields.len() == args.len()
                            && fields.iter().position(|x| x == first).is_some_and(|k| {
                                self.unique_in(&args[k], ctx, None)
                                    && rest.is_none_or(|r| self.holds_field_alone(&args[k], r, ctx))
                            })
                    }
                    None => {
                        self.returns_field.contains(&(n.to_string(), args.len(), f.to_string()))
                    }
                },
                _ => false,
            },
            Expr::Guard { early, rest, .. } => {
                self.holds_field_alone(early, f, ctx)
                    && matches!(rest.last(), Some(Stmt::Expr(t)) if self.holds_field_alone(t, f, ctx))
            }
            Expr::Ident(n, _, _) => {
                let arity = ctx.params.len();
                match ctx.params.iter().position(|p| p.bound() == Some(n.as_str())) {
                    Some(j) => {
                        self.field_params.contains(&(ctx.name.clone(), arity, j, f.to_string()))
                    }
                    None => {
                        bound_in(&ctx.body, n).is_some_and(|b| self.holds_field_alone(b, f, ctx))
                    }
                }
            }
            _ => false,
        }
    }

    /// A read of field `f` of parameter `p` that takes the value away: the
    /// field is alone, every caller hands the record over, and in this arm
    /// the record is read only through its fields and none of them under a
    /// lambda. `f` is then counted as a name would be: one use may hold the
    /// value, and a read that is finished before the write is no use. Writing
    /// into the field is then the same as writing into a list nobody else
    /// holds.
    fn field_moves(&self, p: &str, f: &str, ctx: &FnDecl) -> bool {
        let arity = ctx.params.len();
        let Some(j) = ctx.params.iter().position(|q| q.bound() == Some(p)) else {
            return false;
        };
        if !self.field_params.contains(&(ctx.name.clone(), arity, j, f.to_string()))
            || !self.records_handed.contains(&(ctx.name.clone(), arity, j))
        {
            return false;
        }
        let mut tally = FieldTally::default();
        for stmt in &ctx.body {
            let e = stmt.expr();
            tally.walk(p, f, e, false);
        }
        if tally.refused || tally.mentions != tally.field_reads {
            return false;
        }
        // a read of the record that holds `f` holds `f` with it, and only the
        // reads of `f` itself are counted by path
        tally.reads_of_f == 1
            || (tally.reads_above == 0 && effective_uses_of_field(p, f, &ctx.body) == 1)
    }

    /// The candidates for `elems_params` and `returns_elems`, and none in a
    /// program where no arm takes an element out of a parameter, `v = m[k]`:
    /// there the facts could license nothing. Otherwise every parameter used
    /// as a map is one, read, written or handed on, so that a loop that hands
    /// its map to a helper doing the take can carry the promise, and every
    /// group that answers a map is one too.
    fn seed_elems(&mut self) {
        let takes = self.real.iter().any(|d| takes_an_element(d));
        if !takes {
            return;
        }
        for decl in &self.real {
            let arity = decl.params.len();
            if !self.called_by_name(&decl.name, arity) {
                continue;
            }
            self.returns_elems.insert((decl.name.clone(), arity));
            for (j, param) in decl.params.iter().enumerate() {
                let Some(p) = param.bound() else { continue };
                if used_as_map(p, &decl.body) {
                    self.elems_params.insert((decl.name.clone(), arity, j));
                }
            }
        }
    }

    /// One round of the map parameters' greatest fixpoint: drop each whose
    /// callers or arms no longer prove it. True when something was dropped.
    fn drop_elems(&mut self) -> bool {
        // Each entry goes as soon as its check fails, as in `field_fixpoint`.
        let mut changed = false;
        let params: Vec<_> = self.elems_params.iter().cloned().collect();
        for k in params {
            let (name, arity, j) = &k;
            let stays = self.group(name, *arity).all(|d| match d.params[*j].bound() {
                Some(p) => self.elems_stay_below(p, &d.body, d, Kept::Answer),
                None => true,
            }) && self.elems_handed_over(name, *arity, *j);
            if !stays {
                self.elems_params.remove(&k);
                changed = true;
            }
        }
        let returns: Vec<_> = self.returns_elems.iter().cloned().collect();
        for k in returns {
            let (name, arity) = &k;
            let alone = self
                .group(name, *arity)
                .all(|d| matches!(d.body.last(), Some(Stmt::Expr(e)) if self.elems_alone(e, d)));
            if !alone {
                self.returns_elems.remove(&k);
                changed = true;
            }
        }
        changed
    }

    /// Every call to the group hands in, at `j`, a map whose values only the
    /// map holds. A call under a lambda runs when somebody else decides.
    fn elems_handed_over(&self, name: &str, arity: usize, j: usize) -> bool {
        fn sites(a: &Analysis, ctx: &FnDecl, e: &Expr, q: (&str, usize, usize), lam: bool) -> bool {
            let (name, arity, j) = q;
            if let Expr::App { head, args, .. } = e {
                if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == name)
                    && args.len() == arity
                    && (lam || !a.elems_alone(&args[j], ctx))
                {
                    return false;
                }
            }
            let inner = lam || matches!(e, Expr::Lambda { .. });
            child_exprs(e).all(|c| sites(a, ctx, c, q, inner))
        }
        self.mentions.mentioning(name).iter().all(|&d| {
            let caller = &self.program.fns[d];
            caller.body.iter().all(|stmt| {
                let e = stmt.expr();
                sites(self, caller, e, (name, arity, j), false)
            })
        })
    }

    /// The map `e` evaluates to holds values nothing else holds: a literal
    /// of unique values, a write into such a map that nobody else holds of a
    /// value nobody else holds, or a parameter or binding that is one.
    fn elems_alone(&self, e: &Expr, ctx: &FnDecl) -> bool {
        match e {
            Expr::MapLit(entries, _) => entries.iter().all(|(_, v)| self.unique_in(v, ctx, None)),
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                    self.elems_alone(&args[1], ctx) && self.elems_alone(&args[2], ctx)
                }
                Expr::Ident(n, _, _) if n == "put" && args.len() == 3 => {
                    self.elems_alone(&args[0], ctx)
                        && self.unique_in(&args[0], ctx, None)
                        && self.unique_in(&args[2], ctx, None)
                }
                Expr::Ident(n, _, _) if n == "delete" && args.len() == 2 => {
                    self.elems_alone(&args[0], ctx) && self.unique_in(&args[0], ctx, None)
                }
                Expr::Ident(n, _, _) => self.returns_elems.contains(&(n.to_string(), args.len())),
                _ => false,
            },
            Expr::Guard { early, rest, .. } => {
                self.elems_alone(early, ctx)
                    && matches!(rest.last(), Some(Stmt::Expr(t)) if self.elems_alone(t, ctx))
            }
            Expr::Ident(n, _, _) => {
                let arity = ctx.params.len();
                match ctx.params.iter().position(|p| p.bound() == Some(n.as_str())) {
                    Some(j) => self.elems_params.contains(&(ctx.name.clone(), arity, j)),
                    None => bound_in(&ctx.body, n).is_some_and(|b| self.elems_alone(b, ctx)),
                }
            }
            _ => false,
        }
    }

    /// No value of map `p` is kept by `e` beyond the map: `p` is written
    /// into, counted, handed to a parameter that keeps the same promise or
    /// answered whole, and an element is read only to be compared, read
    /// further or interpolated, or taken out to go back in at its key.
    fn elems_stay(&self, p: &str, e: &Expr, ctx: &FnDecl, kept: Kept) -> bool {
        if let Some((what, below)) = crate::order::line(e) {
            return self.elems_stay(p, what, ctx, Kept::Held)
                && self.elems_stay(p, below, ctx, kept);
        }
        let named = |x: &Expr| matches!(x, Expr::Ident(n, _, _) if n == p);
        match e {
            Expr::Ident(n, _, _) if n == p => kept == Kept::Answer,
            Expr::Index { base, index, .. } if named(base) => {
                (kept == Kept::Read || goes_back(p, e, &ctx.body))
                    && self.elems_stay(p, index, ctx, Kept::Read)
            }
            Expr::Index { base, index, .. } => {
                self.elems_stay(p, base, ctx, Kept::Read)
                    && self.elems_stay(p, index, ctx, Kept::Read)
            }
            Expr::BinOp { op, lhs, rhs, .. } => {
                let k = match matches!(*op, "<" | "<=" | ">" | ">=" | "==" | "!=") {
                    true => Kept::Read,
                    false => Kept::Held,
                };
                self.elems_stay(p, lhs, ctx, k) && self.elems_stay(p, rhs, ctx, k)
            }
            Expr::Str(parts, _) => parts.iter().all(|part| match part {
                TemplatePart::Lit(_) => true,
                TemplatePart::Interp(x) => self.elems_stay(p, x, ctx, Kept::Read),
            }),
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                    self.elems_stay(p, &args[0], ctx, Kept::Read)
                        && self.elems_stay(p, &args[1], ctx, kept)
                        && self.elems_stay(p, &args[2], ctx, kept)
                }
                Expr::Ident(n, _, _)
                    if matches!(n.as_str(), "put" | "delete")
                        && args.first().is_some_and(named) =>
                {
                    args[1..].iter().all(|a| self.elems_stay(p, a, ctx, Kept::Held))
                }
                Expr::Ident(n, _, _)
                    if matches!(n.as_str(), "length" | "keys") && args.len() == 1 =>
                {
                    named(&args[0]) || self.elems_stay(p, &args[0], ctx, Kept::Held)
                }
                Expr::Ident(n, _, _) => args.iter().enumerate().all(|(i, a)| match named(a) {
                    true => self.elems_params.contains(&(n.to_string(), args.len(), i)),
                    false => self.elems_stay(p, a, ctx, Kept::Held),
                }),
                _ => mentions(p, e) == 0,
            },
            Expr::Guard { cond, early, rest, .. } => {
                self.elems_stay(p, cond, ctx, Kept::Read)
                    && self.elems_stay(p, early, ctx, Kept::Answer)
                    && self.elems_stay_below(p, rest, ctx, kept)
            }
            Expr::Block(stmts, _) => self.elems_stay_below(p, stmts, ctx, kept),
            Expr::Lambda { .. } => mentions(p, e) == 0,
            _ => child_exprs(e).all(|c| self.elems_stay(p, c, ctx, Kept::Held)),
        }
    }

    fn elems_stay_below(&self, p: &str, stmts: &[Stmt], ctx: &FnDecl, kept: Kept) -> bool {
        stmts.iter().enumerate().all(|(n, stmt)| match stmt {
            Stmt::Expr(t) if n + 1 == stmts.len() => self.elems_stay(p, t, ctx, kept),
            Stmt::Bind { expr, .. } | Stmt::Expr(expr) => self.elems_stay(p, expr, ctx, Kept::Held),
        })
    }

    /// A read `p[k]` that takes the element away: `p` is a map parameter
    /// whose values only it holds, every caller hands it over and this arm
    /// writes it in place, and the read is bound to a name that goes back
    /// into `p` at the same key, written into there and only read besides.
    /// Until the write puts it back, the map holds the element and nobody
    /// reads the map.
    fn element_moves(&self, p: &str, read: &Expr, ctx: &FnDecl) -> bool {
        let arity = ctx.params.len();
        let Some(j) = ctx.params.iter().position(|q| q.bound() == Some(p)) else {
            return false;
        };
        // a linear parameter that is written is used once in every arm, so
        // the outer write is in place too
        self.elems_params.contains(&(ctx.name.clone(), arity, j))
            && self.linear_params.contains(&ctx.name, arity, j)
            && goes_back(p, read, &ctx.body)
    }

    /// Drops each entry the moment its check fails, as `field_fixpoint` does
    /// and for the reason it gives.
    fn fixpoint(&mut self) {
        loop {
            let mut changed = false;
            let params: Vec<_> = self
                .linear_params
                .iter()
                .map(|(name, arity, i)| (name.to_string(), arity, i))
                .collect();
            for (name, arity, i) in params {
                if !self.call_sites_hand_over(&name, arity, i) {
                    self.linear_params.remove(&name, arity, i);
                    changed = true;
                }
            }
            let groups: Vec<_> = self.returns_unique.iter().cloned().collect();
            for k in groups {
                if !self.answers_alone(&k.0, k.1) {
                    self.returns_unique.remove(&k);
                    changed = true;
                }
            }
            if !changed {
                return;
            }
        }
    }

    /// Every arm of the group answers a value nothing else holds.
    fn answers_alone(&self, name: &str, arity: usize) -> bool {
        self.group(name, arity)
            .all(|d| matches!(d.body.last(), Some(Stmt::Expr(e)) if self.unique_list(e, d)))
    }

    /// A group's declarations, read out of the index rather than scanned for.
    /// The empty slice stands for a name nothing declares, which is what the
    /// scan answered for one too.
    fn group<'s>(&'s self, name: &str, arity: usize) -> impl Iterator<Item = &'a FnDecl> + 's {
        self.groups
            .get(name)
            .map_or(&[][..], |v| v.as_slice())
            .iter()
            .copied()
            .filter(move |d| d.params.len() == arity)
    }

    /// The arm half of a parameter's linearity: every arm moves it. The caller
    /// half is `callers_hand_over`, asked in front of the two refusals for a
    /// group whose calls the walk cannot see, so that a folder handed to
    /// `fold`, mentioned as a value and never called by name, is not marked an
    /// accumulator on the silence of a walk that found no call site.
    fn arms_move(&self, name: &str, arity: usize, i: usize) -> bool {
        // In every arm the parameter must be moved: a name used at most
        // once, or a wildcard (dropped, used zero times). Anything else — a
        // literal discriminator, a destructure, a number — can't be a linear
        // accumulator.
        for decl in self.group(name, arity) {
            match decl.params.get(i) {
                Some(Pattern::Wildcard(_)) => {}
                Some(p) => {
                    let Some(own) = p.bound().filter(|_| !p.is_number()) else { return false };
                    if effective_uses(own, &decl.body) > 1 && !only_rendered(own, &decl.body) {
                        return false;
                    }
                }
                None => return false,
            }
        }
        true
    }

    /// Every call site of this group hands over a uniquely-owned value at `i`.
    ///
    /// This is the caller half of a parameter's linearity. The analysis asks
    /// its refusals when it seeds the set (`called_by_name`) and its walk
    /// on every round (`call_sites_hand_over`), so the refusals reach the
    /// grant, which is the whole point of them. It is also asked on its own at
    /// the reuse sites, without the other half. That half — used at most once
    /// — is deliberately not asked there, because a record read twice for its
    /// fields is used twice and is still finished afterwards; the reuse site
    /// replaces it with a stricter local test: every mention of the parameter
    /// anywhere in the arm is inside the one expression that consumes it.
    fn callers_hand_over(&self, name: &str, arity: usize, i: usize) -> bool {
        // An operator is called by syntax, so its calls are `a * b` rather
        // than a named call this walk can find — the same blindness
        // `escapes_as_value` refuses, arrived at from the other direction.
        // With no call sites to look at the question answers yes for free,
        // and a parameter marked an accumulator on that answer reaches the
        // runtime as a plain string it was promised it could write into.
        self.called_by_name(name, arity) && self.call_sites_hand_over(name, arity, i)
    }

    /// The refusals in front of `callers_hand_over`'s walk: an operator, a
    /// function named as a value, and a fold's lambda, which the fold calls.
    /// None reads anything the fixpoint removes, so the seeding asks them once.
    fn called_by_name(&self, name: &str, arity: usize) -> bool {
        !crate::is_operator(name)
            && !self.escapes_as_value(name, arity)
            && !self.folders.contains_key(name)
    }

    /// `callers_hand_over`'s walk over the call sites, without its refusals.
    fn call_sites_hand_over(&self, name: &str, arity: usize, i: usize) -> bool {
        // ONLY THE DECLARATIONS THAT NAME IT. `callsites_unique` answers false
        // only where it finds a call to `name`, so a declaration whose body
        // never mentions the name at all can only answer true, and walking it
        // is pure cost. This was every function in the program, asked once per
        // parameter per fixpoint round: 63.60% of a `kanso build` on a
        // forty-line corpus, where most names are mentioned in one or two
        // declarations.
        self.mentions.mentioning(name).iter().all(|&d| {
            let caller = &self.program.fns[d];
            caller.body.iter().all(|stmt| {
                let e = stmt.expr();
                self.callsites_unique(caller, e, name, arity, i)
            })
        })
    }

    /// Is this group ever mentioned as a value rather than called?
    ///
    /// Handing a group to a fold, or currying it, means it is called from
    /// somewhere no call site in this program describes — and a question about
    /// what every caller hands over then has no calls to look at and answers
    /// yes for free. The seed a fold carries in never reaches a conversion
    /// site, so a parameter marked an accumulator on that answer arrives at
    /// the runtime as a plain string it was promised it could write into.
    fn escapes_as_value(&self, name: &str, arity: usize) -> bool {
        self.mentions.escapes(name, arity)
    }

    /// True unless some call to `name`/`arity` in `e` passes a non-unique list
    /// at position `i`.
    fn callsites_unique(&self, ctx: &FnDecl, e: &Expr, name: &str, arity: usize, i: usize) -> bool {
        self.callsites_unique_in(ctx, e, &Handover { name, arity, i }, None, None)
    }

    /// `scoped` names a value that is unique within `e` because of how `e` was
    /// reached — the parameter of a folding lambda, which the fold hands a
    /// uniquely-owned accumulator on every call. It is set only where that has
    /// been checked, so a lambda that captures or reorders its accumulator
    /// never gets it, and calls inside such a lambda stay non-unique.
    fn callsites_unique_in(
        &self,
        ctx: &FnDecl,
        e: &Expr,
        q: &Handover,
        scoped: Option<&str>,
        lambda_bound: Option<&HashSet<String>>,
    ) -> bool {
        let Handover { name, arity, i } = *q;
        if let Expr::App { head, args, .. } = e {
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == name)
                && args.len() == arity
                && (!self.unique_in(&args[i], ctx, scoped)
                    || !hands_over_fresh(&args[i], lambda_bound))
            {
                return false;
            }
            // a fold's own lambda is where an accumulator legitimately arrives
            // as a parameter; check the lambda in that light, and everything
            // else in this expression without it
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if self.folds.contains(n.as_str()))
                && args.len() == 3
            {
                // A folder the fields' facts are kept for answers for its own
                // body: what it hands over is judged by what every fold gives
                // it, and a name it captures is none of its parameters.
                if let Some(folder) = self.folder_at(ctx, &args[2]) {
                    let own = folder
                        .body
                        .iter()
                        .all(|s| self.callsites_unique_in(folder, s.expr(), q, None, None));
                    if own {
                        return self.callsites_unique_in(ctx, &args[0], q, scoped, lambda_bound)
                            && self.callsites_unique_in(ctx, &args[1], q, scoped, lambda_bound);
                    }
                }
                if let (Expr::Lambda { params, body, .. }, true) =
                    (&args[2], self.fold_owns_accumulator(args, ctx, scoped))
                {
                    let inner = params.first().map(|(n, _)| n.as_str());
                    // `scoped` says the ACCUMULATOR is unique, which is the
                    // fold's own contract. Everything else the folder captures
                    // is still handed over once per element, so the folder's
                    // body carries the same capture set any other consumer's
                    // callback would — fusion writes `map` as a reducer applied
                    // where it stands inside exactly this lambda, and without
                    // the set the interpolation bug walks straight back in.
                    let mut bound: HashSet<String> =
                        lambda_bound.cloned().unwrap_or_else(HashSet::default);
                    bound.extend(params.iter().map(|(n, _)| n.clone()));
                    collect_bound_names(body, &mut bound);
                    return self.callsites_unique_in(ctx, &args[0], q, scoped, lambda_bound)
                        && self.callsites_unique_in(ctx, &args[1], q, scoped, lambda_bound)
                        && self.callsites_unique_in(ctx, body, q, inner, Some(&bound));
                }
            }
        }
        // A lambda in HEAD position is applied where it stands — `a . (x -> b)`
        // parses as `App { head: the lambda, args: [a] }` — so it runs exactly
        // once per evaluation of this expression, which is what the use count
        // already measures. The streaming-loop idiom this language is written
        // in (`io/write "" . (_ -> go n acc)`) is all of these, and treating
        // them as consumers' callbacks costs pendbench its in-place push and
        // two per cent of its instructions for nothing.
        //
        // `lambda_bound` travels through unchanged rather than being cleared:
        // fusion writes a map's reducer as an immediately-applied lambda inside
        // a folder, and that folder IS a consumer's callback.
        if let Expr::App { head, args, .. } = e {
            if let Expr::Lambda { body, .. } = head.as_ref() {
                return self.callsites_unique_in(ctx, body, q, scoped, lambda_bound)
                    && args
                        .iter()
                        .all(|a| self.callsites_unique_in(ctx, a, q, scoped, lambda_bound));
            }
        }
        // Anywhere else a lambda body runs when its consumer decides, and how
        // many times is not a question this walk can answer. `list/map xs
        // (n -> kept s n)` mentions `s` once and hands it over once per
        // element, so the one-use count that licenses a hand-over is measuring
        // the wrong thing. `walk_for_builder` already refuses to license a join
        // site inside a lambda for the same reason.
        //
        // What survives is the call whose argument the lambda MAKES rather than
        // captures: `_ -> walk (built 500 []) 1` hands over a fresh `[]` every
        // time it runs, and the twin fixture in tests/golden/mem depends on
        // that push staying in place. So the names bound by the lambda travel
        // down, and only an argument built entirely from them still counts.
        if let Expr::Lambda { params, body, .. } = e {
            let mut bound: HashSet<String> = lambda_bound.cloned().unwrap_or_else(HashSet::default);
            bound.extend(params.iter().map(|(n, _)| n.clone()));
            collect_bound_names(body, &mut bound);
            return self.callsites_unique_in(ctx, body, q, scoped, Some(&bound));
        }
        child_exprs(e)
            .into_iter()
            .all(|c| self.callsites_unique_in(ctx, c, q, scoped, lambda_bound))
    }

    /// The declaration kept for a fold's lambda, `ctx` being where it stands.
    fn folder_at(&self, ctx: &FnDecl, e: &Expr) -> Option<&FnDecl> {
        let Expr::Lambda { span, .. } = e else { return None };
        if self.folders.is_empty() {
            return None;
        }
        self.folders.get(&folder_name(ctx, *span))?.lambda.as_ref()
    }

    /// Does `e` evaluate to a freshly-owned list (refcount would be one)?
    fn unique_list(&self, e: &Expr, ctx: &FnDecl) -> bool {
        self.unique_in(e, ctx, None)
    }

    /// Does this folding function hand back a uniquely-owned value?
    ///
    /// Only the shape an accumulator loop written with `fold` actually takes:
    /// a lambda whose body is one call receiving the lambda's own first
    /// parameter first and mentioning it nowhere else. A lambda that captures
    /// an accumulator from outside, or passes it second, could alias — and
    /// mutating in place under an alias is corruption, not a wrong answer.
    fn folder_is_unique(&self, f: &Expr, ctx: &FnDecl, scoped: Option<&str>) -> bool {
        let _ = (ctx, scoped);
        let Expr::Lambda { params, body, .. } = f else { return false };
        let Some((acc, _)) = params.first() else { return false };
        self.body_is_folder(body.as_ref(), acc)
    }

    /// Does every path through a folder's body either hand the accumulator
    /// back untouched or apply an accumulator operation to it?
    ///
    /// Fusion writes chains in two shapes and this answers both. A `map`
    /// becomes the reducer applied where it stands — an immediately-applied
    /// lambda wearing a wrapper. A `select` cannot be composed that way,
    /// because it has to decide whether to write at all, so it becomes a
    /// conditional whose arms are the write and the accumulator unchanged.
    /// Neither is a named call, which is all the older test looked for.
    fn body_is_folder(&self, body: &Expr, acc: &str) -> bool {
        match body {
            // an arm that declines to write hands the accumulator back
            Expr::Ident(n, _, _) if n == acc => true,
            // `"{acc}{piece}"` joins onto the accumulator and mentions it
            // nowhere else, so its result is the accumulator extended
            Expr::Str(..) if joins_onto(body, acc) => true,
            // and a value written without it is a new one, as the first
            // piece of `if (acc == "") "{x}" "{acc},{x}"` is
            Expr::Str(..) | Expr::List(..) | Expr::MapLit(..) => mentions(acc, body) == 0,
            // bindings above a last line that writes, `sep = if (acc == "")
            // "" ","`, when each is finished with the accumulator by then
            Expr::Block(stmts, _) => {
                let Some(Stmt::Expr(last)) = stmts.last() else { return false };
                held_in_body(acc, stmts) <= 1 && self.body_is_folder(last, acc)
            }
            Expr::App { head, args, .. } => match head.as_ref() {
                // the wrapper: the same folder, applied where it stands
                Expr::Lambda { params, body: inner, .. } => {
                    let Some((inner_acc, _)) = params.first() else { return false };
                    takes_acc_first(args, acc) && self.body_is_folder(inner, inner_acc)
                }
                // a conditional writes on some paths and not others, and the
                // test it branches on must not be holding the accumulator
                Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                    held_by_condition(acc, &args[0]) == 0
                        && self.body_is_folder(&args[1], acc)
                        && self.body_is_folder(&args[2], acc)
                }
                Expr::Ident(callee, _, _) => {
                    // the accumulator builtins are the ones whose result is
                    // unique when their first argument is, which the folder's
                    // contract already gives; they are not declarations, so
                    // `returns_unique` never held them. They also force their
                    // arguments, so a sibling may read the accumulator.
                    let builtin = (matches!(
                        callee.as_str(),
                        grows_first!() | "concat" | "list/concat" | "builtin_concat"
                    ) && args.len() == 2)
                        || (callee == "put" && args.len() == 3);
                    if !takes_acc_first_with(args, acc, builtin) {
                        return false;
                    }
                    builtin || self.returns_unique.contains(&(callee.to_string(), args.len()))
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// May a write inside this fold's folder be made in place?
    ///
    /// Two conditions, and only the first was ever asked. The folder must hand
    /// back a uniquely-owned value from a uniquely-owned first argument, AND
    /// the SEED must be uniquely owned, because step one writes into the seed
    /// itself. `unique_in_with`'s own fold arm has always asked both, so the
    /// question "is the fold's RESULT unique" was answered correctly while the
    /// question "may the folder write" was not.
    ///
    /// A seed something else still holds is corrupted by that write, and
    /// silently: an outer fold storing its accumulator once a step, with an
    /// inner fold writing into it, gave every stored copy the last step's
    /// value. tests/golden/micro/a_folds_seed_is_held_by_something_else.kso
    /// holds that red.
    ///
    /// Asked in one place because the licence walk and the marking walk must
    /// agree about it, and this is exactly where they had drifted apart.
    fn fold_owns_accumulator(&self, args: &[Expr], ctx: &FnDecl, scoped: Option<&str>) -> bool {
        self.folder_is_unique(&args[2], ctx, scoped) && self.unique_in(&args[1], ctx, scoped)
    }

    fn unique_in(&self, e: &Expr, ctx: &FnDecl, scoped: Option<&str>) -> bool {
        self.unique_in_with(e, ctx, scoped, None)
    }

    /// The same question, of the value the builtin `write` goes into. Its
    /// other arguments are all evaluated before it runs, so a read of the map
    /// inside one of them is finished by then: `put m k (bump m[k])` mentions
    /// `m` twice and holds it once.
    fn unique_in_with(
        &self,
        e: &Expr,
        ctx: &FnDecl,
        scoped: Option<&str>,
        write: Option<&Expr>,
    ) -> bool {
        if let Some((p, f)) = field_path(e) {
            return self.field_moves(p, &f, ctx);
        }
        if let Expr::Index { base, .. } = e {
            if let Expr::Ident(p, _, _) = base.as_ref() {
                return self.element_moves(p, e, ctx);
            }
        }
        match e {
            // a literal is interned or freshly written and an interpolation
            // allocates its result, so nothing else holds the value; an
            // interned one carries no spare capacity, which is what keeps a
            // write-through off a shared constant
            Expr::List(..) | Expr::MapLit(..) | Expr::Str(..) => true,
            // A fold threads its seed through the folding function and returns
            // what the last call gave back, so the result is unique when the
            // seed is and the folder returns unique from a unique first
            // argument. This is an accumulator loop written with `fold`
            // instead of recursion, and without it the encode path collapses
            // at `escape_able`, where the byte builder passes through one.
            Expr::App { head, args, .. }
                if matches!(head.as_ref(), Expr::Ident(n, _, _) if self.folds.contains(n.as_str()))
                    && args.len() == 3 =>
            {
                self.unique_in_with(&args[1], ctx, scoped, write)
                    && self.folder_is_unique(&args[2], ctx, scoped)
            }
            // a conditional yields a unique value when every arm does; the
            // encode loop returns `if done acc (step acc)` and neither arm
            // aliases, but an unknown head would have read it as opaque
            Expr::App { head, args, .. }
                if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == "if")
                    && args.len() == 3 =>
            {
                self.unique_in_with(&args[1], ctx, scoped, write)
                    && self.unique_in_with(&args[2], ctx, scoped, write)
            }
            Expr::Guard { early, rest, .. } => {
                let tail = matches!(rest.last(), Some(Stmt::Expr(e))
                    if self.unique_in_with(e, ctx, scoped, write));
                self.unique_in_with(early, ctx, scoped, write) && tail
            }
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _) if matches!(n.as_str(), grows_first!()) && args.len() == 2 => {
                    self.unique_in(&args[0], ctx, scoped)
                }
                Expr::Ident(n, _, _) if n == "put" && args.len() == 3 => {
                    self.unique_in(&args[0], ctx, scoped)
                }
                // `concat` always allocates a fresh list (k_b_concat), so its
                // result is uniquely owned regardless of its arguments.
                Expr::Ident(n, _, _)
                    if matches!(n.as_str(), "concat" | "list/concat" | "builtin_concat")
                        && args.len() == 2 =>
                {
                    true
                }
                // and a byte builder is born fresh — it is the seed the whole
                // encode chain is threaded from, so without it every
                // accumulator downstream fails to prove unique at the root
                Expr::Ident(n, _, _)
                    if matches!(n.as_str(), "bytes" | "text/bytes" | "builtin_bytes")
                        && args.len() == 1 =>
                {
                    true
                }
                // a constructor allocates its record, so nobody else holds
                // the result — the same fact as a list or map literal, which
                // was missing only because a type is not a declaration and
                // `returns_unique` is built from declarations
                Expr::Ident(n, _, _) if self.types.contains(n.as_str()) => true,
                Expr::Ident(n, _, _) => {
                    let group = (n.to_string(), args.len());
                    self.returns_unique.contains(&group)
                        || self.records_answered.contains(&group)
                        || self.passes.get(n.as_str()).is_some_and(|ps| {
                            ps.iter().any(|&(arity, i)| {
                                arity == args.len()
                                    && self.unique_in_with(&args[i], ctx, scoped, write)
                            })
                        })
                }
                _ => false,
            },
            Expr::Ident(name, _, _) => self.is_unique_source(name, e, ctx, scoped, write),
            _ => false,
        }
    }

    /// A variable holding a uniquely-owned list: a linear parameter, or a local
    /// bound to a unique list, in either case used at most once on the paths
    /// that run `at`, so no alias outlives the move. An `if` hands a record
    /// back whole from one arm, `if c (state (put st.seen x true) st.out) st`,
    /// and reads it twice for its fields in the other, and no call does both.
    fn is_unique_source(
        &self,
        var: &str,
        at: &Expr,
        ctx: &FnDecl,
        scoped: Option<&str>,
        write: Option<&Expr>,
    ) -> bool {
        // a folding lambda's parameter: the fold hands it a uniquely-owned
        // accumulator on every call, and the lambda was checked before this
        // name was put in scope
        if scoped == Some(var) {
            return true;
        }
        // Every caller hands over a linear parameter's value, and
        // `records_handed` says so of one that some path reads twice for its
        // fields. Asked before the uses, which walk the whole body.
        let param = ctx.params.iter().position(|p| p.bound() == Some(var));
        let source = match param {
            Some(i) => {
                let arity = ctx.params.len();
                self.linear_params.contains(&ctx.name, arity, i)
                    || self.records_handed.contains(&(ctx.name.clone(), arity, i))
            }
            // a local binding `var = e`, read through the guards above it: the
            // lines under a `return x if c` are the guard's `rest`, one arm of
            // the same body, so a name bound there is a binding like any other
            None => bound_in(&ctx.body, var)
                .is_some_and(|bound| self.unique_in_with(bound, ctx, scoped, write)),
        };
        if !source {
            return false;
        }
        // The write's other arguments are finished before it writes, whoever
        // they read. A write into `var` by name had its own discounted where
        // the uses were counted.
        let finished: usize = match write {
            Some(Expr::App { args, .. }) if !write.is_some_and(|w| writes_into(var, w)) => {
                args[1..].iter().filter(|e| !holds(var, e)).map(|e| effective_uses_in(var, e)).sum()
            }
            _ => 0,
        };
        // used at most once on this path, so no alias outlives the move
        effective_uses(var, &ctx.body).saturating_sub(finished) <= 1
            || effective_uses_at(var, &ctx.body, at).saturating_sub(finished) <= 1
    }
}

/// The parameter and field a read names, spelled `p.f` or as its getter.
fn field_read(e: &Expr) -> Option<(&str, &str)> {
    match e {
        Expr::Field { base, name, .. } => match base.as_ref() {
            Expr::Ident(p, _, _) => Some((p.as_str(), name.as_str())),
            _ => None,
        },
        Expr::App { head, args, .. } if args.len() == 1 => match (head.as_ref(), &args[0]) {
            (Expr::Ident(g, _, _), Expr::Ident(p, _, _)) => {
                crate::ast::getter_field(g).map(|f| (p.as_str(), f))
            }
            _ => None,
        },
        _ => None,
    }
}

/// What stands between the fields of a path. No field's name contains it.
pub const PATH: char = '.';

/// How many records deep a path is followed.
const DEEP: usize = 3;

/// The parameter and the field a read names, through the records between them:
/// `st.box.out` is `box.out` of `st`.
fn field_path(e: &Expr) -> Option<(&str, Cow<'_, str>)> {
    let (base, name) = match e {
        Expr::Field { base, name, .. } => (base.as_ref(), name.as_str()),
        Expr::App { head, args, .. } if args.len() == 1 => match head.as_ref() {
            Expr::Ident(g, _, _) => (&args[0], crate::ast::getter_field(g)?),
            _ => return None,
        },
        _ => return None,
    };
    if let Expr::Ident(p, _, _) = base {
        return Some((p, Cow::Borrowed(name)));
    }
    let (p, path) = field_path(base)?;
    Some((p, Cow::Owned(format!("{path}{PATH}{name}"))))
}

/// The fields some arm writes into: the first argument of a write, the first
/// piece of a template, or handed to a function that writes into the parameter
/// it arrives at, or into a field of it. A field of a record in a field is a
/// path, `box.out`, and the record is written with it.
fn written_fields(real: &[&FnDecl]) -> HashSet<String> {
    #[derive(Default)]
    struct Writes<'a> {
        fields: HashSet<String>,
        /// What is written of each parameter: the paths of its fields, and
        /// the empty path for the parameter itself.
        params: HashMap<Slot<'a>, HashSet<String>>,
        /// A field read, the parameter that holds it when one does, and the
        /// parameter it is handed to.
        given: Vec<(String, Option<Slot<'a>>, Slot<'a>)>,
        /// A parameter, and the one it is handed to.
        handed: Vec<(Slot<'a>, Slot<'a>)>,
    }
    fn named<'a>(decl: &'a FnDecl, p: &str) -> Option<Slot<'a>> {
        let i = decl.params.iter().position(|q| q.bound() == Some(p))?;
        Some((decl.name.as_str(), decl.params.len(), i))
    }
    fn slot<'a>(decl: &'a FnDecl, e: &Expr) -> Option<Slot<'a>> {
        let Expr::Ident(p, _, _) = e else { return None };
        named(decl, p)
    }
    fn walk<'a>(decl: &'a FnDecl, e: &'a Expr, out: &mut Writes<'a>) {
        let into = match e {
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _)
                    if matches!(
                        n.as_str(),
                        grows_first!() | "put" | "concat" | "list/concat" | "builtin_concat"
                    ) =>
                {
                    args.first()
                }
                Expr::Ident(callee, _, _) if crate::ast::getter_field(callee).is_none() => {
                    for (i, arg) in args.iter().enumerate() {
                        let to = (callee.as_str(), args.len(), i);
                        match field_path(arg) {
                            Some((p, f)) => out.given.push((f.into_owned(), named(decl, p), to)),
                            None => out.handed.extend(slot(decl, arg).map(|from| (from, to))),
                        }
                    }
                    None
                }
                _ => None,
            },
            // a template that starts with a field joins onto it
            Expr::Str(parts, _) if parts.len() > 1 => match parts.first() {
                Some(TemplatePart::Interp(first)) => Some(first),
                _ => None,
            },
            _ => None,
        };
        if let Some(into) = into {
            match field_path(into) {
                Some((p, f)) => {
                    let f = f.into_owned();
                    if let Some(slot) = named(decl, p) {
                        out.params.entry(slot).or_default().insert(f.clone());
                    }
                    out.fields.insert(f);
                }
                None => {
                    if let Some(slot) = slot(decl, into) {
                        out.params.entry(slot).or_default().insert(String::new());
                    }
                }
            }
        }
        for c in child_exprs(e) {
            walk(decl, c, out);
        }
    }
    let mut out = Writes::default();
    for decl in real {
        for stmt in &decl.body {
            walk(decl, stmt.expr(), &mut out);
        }
    }
    let Writes { mut fields, mut params, given, handed } = out;
    // what is written of the parameter a value is handed to is written of the
    // one it came from, until a pass adds nothing
    let mut grew = true;
    while std::mem::take(&mut grew) {
        for (from, to) in &handed {
            let Some(theirs) = params.get(to).filter(|_| from != to).cloned() else { continue };
            let ours = params.entry(*from).or_default();
            for f in theirs {
                grew |= ours.insert(f);
            }
        }
        for (held, by, to) in &given {
            for f in params.get(to).cloned().into_iter().flatten() {
                let path = if f.is_empty() { held.clone() } else { format!("{held}{PATH}{f}") };
                if path.matches(PATH).count() == DEEP {
                    continue;
                }
                if let Some(slot) = by {
                    grew |= params.entry(*slot).or_default().insert(path.clone());
                }
                fields.insert(path);
            }
        }
    }
    let holders: Vec<String> = fields
        .iter()
        .flat_map(|f| f.match_indices(PATH).map(|(i, _)| f[..i].to_string()))
        .collect();
    fields.extend(holders);
    fields
}

/// Every mention of a parameter in one arm, counted without the
/// one-arm-of-an-if discount the use counts give: how often it is named,
/// how often as the base of a field read, how often that field is `f`, and
/// whether any mention sits under a lambda.
#[derive(Default)]
struct FieldTally {
    mentions: usize,
    field_reads: usize,
    reads_of_f: usize,
    /// The reads of a record on the way to `f`, which are reads of `f` too.
    reads_above: usize,
    refused: bool,
}

/// Whether the field `f` is inside the record at `above`.
fn below_path(f: &str, above: &str) -> bool {
    f.strip_prefix(above).is_some_and(|rest| rest.starts_with(PATH))
}

impl FieldTally {
    fn walk(&mut self, p: &str, f: &str, e: &Expr, under_lambda: bool) {
        if let Some((base, field)) = field_path(e) {
            if base == p {
                self.mentions += 1;
                self.field_reads += 1;
                let above = below_path(f, &field);
                self.reads_above += above as usize;
                self.reads_of_f += (field == f || above || below_path(&field, f)) as usize;
                self.refused |= under_lambda;
                return;
            }
        }
        if matches!(e, Expr::Ident(n, _, _) if n == p) {
            self.mentions += 1;
            self.refused |= under_lambda;
        }
        // `return st if done` runs instead of the lines below it, never beside
        // them. When the early answer does not read the field, it hands the
        // record back on a path where nothing is moved out of it, so its
        // mentions do not count against the move below. markdown's loop
        // pushed through `st.events` under such a guard and copied the list
        // every lap; the same loop written as two arms grew it in place.
        if let Expr::Guard { cond, early, rest, .. } = e {
            self.walk(p, f, cond, under_lambda);
            let mut fired = FieldTally::default();
            fired.walk(p, f, early, under_lambda);
            for st in rest.iter() {
                self.walk(p, f, st.expr(), under_lambda);
            }
            self.join(fired);
            return;
        }
        // `if c a b` runs one arm, and an arm that does not read the field
        // answers on a path where nothing is moved out of the record, as the
        // guard's early answer does above. `if (k == 0) b (fill (bag (push
        // b.items k) …))` copied the list every lap on both engines, where the
        // guard and the two-arm spellings grew it in place.
        if let Expr::App { head, args, piped: false, .. } = e {
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == "if") && args.len() == 3 {
                self.walk(p, f, &args[0], under_lambda);
                for arm in &args[1..] {
                    let mut taken = FieldTally::default();
                    taken.walk(p, f, arm, under_lambda);
                    self.join(taken);
                }
                return;
            }
        }
        let inner = under_lambda || matches!(e, Expr::Lambda { .. });
        for c in child_exprs(e) {
            self.walk(p, f, c, inner);
        }
    }

    /// The tally of one path that runs instead of another. A path that never
    /// reads the field keeps only its refusal; one that does counts in full.
    fn join(&mut self, path: FieldTally) {
        match path.reads_of_f {
            0 => self.refused |= path.refused,
            _ => {
                self.mentions += path.mentions;
                self.field_reads += path.field_reads;
                self.reads_of_f += path.reads_of_f;
                self.reads_above += path.reads_above;
                self.refused |= path.refused;
            }
        }
    }
}

/// The expression `var` is bound to in `body`, looking under each guard's
/// `rest` for the lines written below it.
fn bound_in<'a>(body: &'a [Stmt], var: &str) -> Option<&'a Expr> {
    for stmt in body {
        match stmt {
            Stmt::Bind { pattern: Pattern::Var(n, _), expr } if n == var => return Some(expr),
            Stmt::Expr(e) => {
                if let Some(e) = below(e).and_then(|rest| bound_in(rest, var)) {
                    return Some(e);
                }
            }
            _ => {}
        }
    }
    None
}

/// The lines under a guard, or under a line that does IO: more of the body
/// `e` is the last statement of.
fn below(e: &Expr) -> Option<&[Stmt]> {
    if let Some((_, rest)) = crate::order::line(e) {
        return match rest {
            Expr::Block(stmts, _) => Some(stmts),
            _ => below(rest),
        };
    }
    match e {
        Expr::Guard { rest, .. } => Some(rest),
        _ => None,
    }
}

/// The parameters each group hands back or replaces with a fresh literal,
/// and does nothing else with.
fn passes_through(real: &[&FnDecl]) -> crate::hash::Map<String, Vec<(usize, usize)>> {
    let fresh = |e: &Expr| matches!(e, Expr::MapLit(..) | Expr::List(..) | Expr::Str(..));
    let mut groups: crate::hash::Map<(&str, usize), Vec<&FnDecl>> = crate::hash::Map::default();
    for &d in real {
        groups.entry((d.name.as_str(), d.params.len())).or_default().push(d);
    }
    let mut out: crate::hash::Map<String, Vec<(usize, usize)>> = crate::hash::Map::default();
    for ((name, arity), arms) in groups {
        for i in 0..arity {
            let ok = arms.iter().all(|d| {
                let Some((Stmt::Expr(tail), lead)) = d.body.split_last() else { return false };
                match &d.params[i] {
                    Pattern::Var(v, _) | Pattern::Annotated { name: v, .. } => {
                        let handed = matches!(tail, Expr::Ident(n, _, _) if n == v);
                        let elsewhere = count_uses(v, lead) > 0;
                        !elsewhere && (handed || (fresh(tail) && mentions(v, tail) == 0))
                    }
                    Pattern::Wildcard(_) | Pattern::Nullary(..) => fresh(tail),
                    _ => false,
                }
            });
            if ok {
                out.entry(name.to_string()).or_default().push((arity, i));
            }
        }
    }
    out
}

/// Where a map element read sits in the program: a value that is kept, an
/// operand read and let go, or the answer of the arm.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kept {
    Held,
    Read,
    Answer,
}

/// Whether `body` uses `p` as a map: reads an element of it, writes into it
/// or hands it whole to a call.
fn used_as_map(p: &str, body: &[Stmt]) -> bool {
    fn uses(p: &str, e: &Expr) -> bool {
        let named = |x: &Expr| matches!(x, Expr::Ident(n, _, _) if n == p);
        let here = match e {
            Expr::Index { base, .. } => named(base),
            Expr::App { args, .. } => args.iter().any(named),
            _ => false,
        };
        here || crate::any_child(e, |c| uses(p, c))
    }
    body.iter().any(|stmt| uses(p, stmt.expr()))
}

/// Whether some binding in `decl` reads an element of a parameter, or some
/// template starts with one.
fn takes_an_element(decl: &FnDecl) -> bool {
    fn reads(decl: &FnDecl, e: &Expr) -> bool {
        matches!(e, Expr::Index { base, .. } if matches!(base.as_ref(), Expr::Ident(n, _, _)
            if decl.params.iter().any(|p| p.bound() == Some(n))))
            || crate::any_child(e, |c| reads(decl, c))
    }
    fn starts_with(decl: &FnDecl, e: &Expr) -> bool {
        first_piece(e).is_some_and(|first| reads(decl, first))
            || crate::any_child(e, |c| starts_with(decl, c))
    }
    fn binds(decl: &FnDecl, body: &[Stmt]) -> bool {
        body.iter().any(|stmt| match stmt {
            Stmt::Bind { expr, .. } => reads(decl, expr),
            Stmt::Expr(e) => below(e).is_some_and(|rest| binds(decl, rest)),
        })
    }
    // most functions read no element at all, and one walk says so
    decl.body.iter().any(|s| reads(decl, s.expr()))
        && (binds(decl, &decl.body) || decl.body.iter().any(|s| starts_with(decl, s.expr())))
}

/// Whether the element `read` takes out of `p` goes back in at its key, by way
/// of a name or straight into the write: `put p k "{f p[k]}…"`.
fn goes_back(p: &str, read: &Expr, body: &[Stmt]) -> bool {
    take_of(p, read, body).is_some() || body.iter().any(|s| joined_back(p, read, s.expr()))
}

/// `put p k "{p[k]}…"` or `put p k "{f p[k]}…"` somewhere in `e`, where the
/// element read is `read` itself.
fn joined_back(p: &str, read: &Expr, e: &Expr) -> bool {
    let is = |x: &Expr, n: &str| matches!(x, Expr::Ident(m, _, _) if m == n);
    if matches!(e, Expr::Lambda { .. }) {
        return false;
    }
    if let (Expr::App { head, args, .. }, Expr::Index { index, .. }) = (e, read) {
        if is(head, "put") && args.len() == 3 && is(&args[0], p) && same_key(&args[1], index) {
            return first_piece(&args[2]).is_some_and(|first| match first {
                Expr::App { args, .. } => args.len() == 1 && std::ptr::eq(&args[0], read),
                _ => std::ptr::eq(first, read),
            });
        }
    }
    crate::any_child(e, |c| joined_back(p, read, c))
}

/// Whether two keys are written the same: one name, or one literal.
fn same_key(a: &Expr, b: &Expr) -> bool {
    match (a, b) {
        (Expr::Ident(a, _, _), Expr::Ident(b, _, _)) => a == b,
        (Expr::Int(a, _), Expr::Int(b, _)) => a == b,
        (Expr::Str(a, _), Expr::Str(b, _)) => match (a.as_slice(), b.as_slice()) {
            ([TemplatePart::Lit(a)], [TemplatePart::Lit(b)]) => a == b,
            _ => false,
        },
        _ => false,
    }
}

/// What a template of several pieces starts with, when that is a value.
fn first_piece(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::Str(parts, _) if parts.len() > 1 => match parts.first() {
            Some(TemplatePart::Interp(first)) => Some(first),
            _ => None,
        },
        _ => None,
    }
}

/// The name a take binds, when `read` is `p[k]` in `v = f p[k]` (or `v =
/// p[k]`) and every later mention of `v` is in the one write `put p k (w v
/// …)` that puts it back at the same key: `w` is a builtin write into `v`
/// whose other arguments only read it, or a template that starts with it.
/// Neither `p` nor `k` is bound again in the block, and `p` is read nowhere
/// else in the binding.
fn take_of<'b>(p: &str, read: &Expr, body: &'b [Stmt]) -> Option<&'b str> {
    let Expr::Index { index, .. } = read else { return None };
    if !same_key(index, index) {
        return None;
    }
    for (i, stmt) in body.iter().enumerate() {
        match stmt {
            Stmt::Expr(e) => {
                if let Some(v) = below(e).and_then(|rest| take_of(p, read, rest)) {
                    return Some(v);
                }
            }
            Stmt::Bind { pattern: Pattern::Var(v, _), expr } if contains(expr, read) => {
                let wrapped = match expr {
                    Expr::App { args, .. } => args.len() == 1 && std::ptr::eq(&args[0], read),
                    _ => std::ptr::eq(expr, read),
                };
                let binds = |name: &str| {
                    body.iter()
                        .filter(|s| matches!(s, Stmt::Bind { pattern: Pattern::Var(n, _), .. } if n == name))
                        .count()
                };
                // `p` is a parameter and `k` and `v` are each bound once
                let key_moves = matches!(index.as_ref(), Expr::Ident(k, _, _) if binds(k) > 1);
                if !wrapped || mentions(p, expr) != 1 || binds(p) > 0 || key_moves {
                    return None;
                }
                let later = &body[i + 1..];
                let total: usize = later.iter().map(|s| mentions(v, s.expr())).sum();
                let back: usize = later.iter().map(|s| puts_back(p, index, v, s.expr())).sum();
                return (total > 0 && back == total && binds(v) == 1).then_some(v.as_str());
            }
            _ => {}
        }
    }
    None
}

/// Mentions of `v` inside writes `put p k (w v …)` in `e`, where `w` writes
/// into `v` and its other arguments only read `v`.
fn puts_back(p: &str, k: &Expr, v: &str, e: &Expr) -> usize {
    let is = |x: &Expr, n: &str| matches!(x, Expr::Ident(m, _, _) if m == n);
    if let Expr::App { head, args, .. } = e {
        if is(head, "put") && args.len() == 3 && is(&args[0], p) && same_key(&args[1], k) {
            // a template reads every piece before it joins
            if first_piece(&args[2]).is_some_and(|first| is(first, v)) {
                return mentions(v, &args[2]);
            }
            if let Expr::App { head: wh, args: wargs, .. } = &args[2] {
                let writes = matches!(wh.as_ref(), Expr::Ident(h, _, _)
                    if matches!(h.as_str(), "put" | grows_first!()));
                if writes
                    && wargs.first().is_some_and(|f| is(f, v))
                    && wargs[1..].iter().all(|a| !holds(v, a))
                {
                    return mentions(v, &args[2]);
                }
            }
            return 0;
        }
    }
    let mut n = 0;
    crate::for_each_child(e, |c| n += puts_back(p, k, v, c));
    n
}

/// Whether `target` is `e` or sits somewhere inside it.
fn contains(e: &Expr, target: &Expr) -> bool {
    std::ptr::eq(e, target) || crate::any_child(e, |c| contains(c, target))
}

/// Collect in-place push sites in `body`: a `push` whose list argument is a
/// uniquely-owned source used exactly once here.
fn collect_pushes(
    a: &Analysis,
    decl: &FnDecl,
    body: &[Stmt],
    out: &mut HashSet<(std::sync::Arc<str>, usize, usize)>,
) {
    for stmt in body {
        let e = stmt.expr();
        walk_for_push(a, decl, e, out);
    }
}

/// Find the writes inside a folder body, following the same two shapes the
/// check accepts: the wrapper fusion leaves, and a conditional's arms.
fn mark_folder_body(
    a: &Analysis,
    decl: &FnDecl,
    body: &Expr,
    out: &mut HashSet<(std::sync::Arc<str>, usize, usize)>,
    acc: Option<&str>,
) {
    if let Expr::App { head, args, .. } = body {
        match head.as_ref() {
            Expr::Lambda { params, body: inner, .. } => {
                let inner_acc = params.first().map(|(n, _)| n.as_str());
                mark_folder_body(a, decl, inner, out, inner_acc);
                return;
            }
            Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                mark_folder_body(a, decl, &args[1], out, acc);
                mark_folder_body(a, decl, &args[2], out, acc);
                return;
            }
            _ => {}
        }
    }
    walk_for_push_in(a, decl, body, out, acc);
}

/// The accumulator arrives first and nowhere else, so the call consumes it
/// exactly once.
fn takes_acc_first(args: &[Expr], acc: &str) -> bool {
    takes_acc_first_with(args, acc, false)
}

/// The accumulator arrives first, and appears nowhere else — unless the callee
/// is a builtin, which forces every argument before it runs. Then a read in a
/// sibling argument of the very call that writes is finished before the write:
/// `tally` is `fold coll {} (m x -> put m x (bump m[x]))`, which mentions the
/// map twice and holds it once. That is the same discount `effective_uses`
/// already gives a bare call site, and without it a tally copied its map once
/// an element.
fn takes_acc_first_with(args: &[Expr], acc: &str, forced_args: bool) -> bool {
    if !matches!(args.first(), Some(Expr::Ident(n, _, _)) if n == acc) {
        return false;
    }
    args[1..].iter().all(|a| match forced_args {
        true => !holds(acc, a),
        false => mentions(acc, a) == 0,
    })
}

/// Whether evaluating `e` can leave something holding `var`'s value: any
/// mention except as the container of an element or field read, which
/// answers the element and lets the container go. A forced sibling argument
/// that only reads is finished with the value before the write; one that puts
/// the value in a list, a record, a closure or another call's hands keeps it,
/// and `push a [a 7]` writing into `a` changed the list it had just stored.
fn holds(var: &str, e: &Expr) -> bool {
    match e {
        Expr::Ident(n, _, _) => n == var,
        Expr::Index { base, index, .. } if matches!(base.as_ref(), Expr::Ident(n, _, _) if n == var) => {
            holds(var, index)
        }
        Expr::Field { base, .. } if matches!(base.as_ref(), Expr::Ident(n, _, _) if n == var) => {
            false
        }
        // a closure keeps what it reads until it runs
        Expr::Lambda { .. } => mentions(var, e) > 0,
        _ => crate::any_child(e, |c| holds(var, c)),
    }
}

fn walk_for_push(
    a: &Analysis,
    decl: &FnDecl,
    e: &Expr,
    out: &mut HashSet<(std::sync::Arc<str>, usize, usize)>,
) {
    walk_for_push_in(a, decl, e, out, None)
}

fn walk_for_push_in(
    a: &Analysis,
    decl: &FnDecl,
    e: &Expr,
    out: &mut HashSet<(std::sync::Arc<str>, usize, usize)>,
    scoped: Option<&str>,
) {
    // A lambda body is not walked here. Whether a write inside one is safe
    // depends on when the lambda runs, and only the shapes handled below
    // answer that: a folder is applied at once, per element, to the
    // accumulator the fold owns. Anything else may run twice, or while the
    // frame that used the value once is still holding it: `f = (n -> push xs
    // n)` reads as a single use of `xs`, and every call of `f` starts from it.
    if matches!(e, Expr::Lambda { .. }) {
        return;
    }
    if let Expr::App { head, args, span, .. } = e {
        // push extends a list, append extends a byte builder, and each writes
        // into its own frontier when nobody else holds the value
        if matches!(head.as_ref(), Expr::Ident(n, _, _) if matches!(n.as_str(), grows_first!()))
            && args.len() == 2
            && a.unique_in(&args[0], decl, scoped)
        {
            out.insert((decl.file.clone(), span.line as usize, span.col as usize));
        }
        // concat extends a list by every element of its second argument
        if matches!(head.as_ref(), Expr::Ident(n, _, _) if matches!(n.as_str(), "concat" | "list/concat" | "builtin_concat"))
            && args.len() == 2
            && a.unique_in(&args[0], decl, scoped)
        {
            out.insert((decl.file.clone(), span.line as usize, span.col as usize));
        }
        // put extends a map the same way, one arity over
        if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == "put")
            && args.len() == 3
            && a.unique_in_with(&args[0], decl, scoped, Some(e))
        {
            out.insert((decl.file.clone(), span.line as usize, span.col as usize));
        }
        // inside a validated folder the accumulator arrives as the lambda's
        // own parameter, and every push or append there is on a unique value
        if matches!(head.as_ref(), Expr::Ident(n, _, _) if a.folds.contains(n.as_str()))
            && args.len() == 3
            && a.fold_owns_accumulator(args, decl, scoped)
        {
            if let Expr::Lambda { params, body, .. } = &args[2] {
                let inner = params.first().map(|(n, _)| n.as_str());
                walk_for_push_in(a, decl, &args[0], out, scoped);
                walk_for_push_in(a, decl, &args[1], out, scoped);
                mark_folder_body(a, decl, body, out, inner);
                return;
            }
        }
    }
    for child in child_exprs(e) {
        walk_for_push_in(a, decl, child, out, scoped);
    }
}

/// `var[k]`, with a key that calls nothing and compares nothing: a read the
/// demand analysis never defers, so it is finished when its binding is.
fn strict_read(var: &str, e: &Expr) -> bool {
    matches!(e, Expr::Index { base, index, .. }
        if matches!(base.as_ref(), Expr::Ident(n, _, _) if n == var) && cheap_key(index))
}

/// A key that calls nothing and compares nothing, so the read it indexes is
/// finished where it is written.
fn cheap_key(e: &Expr) -> bool {
    match e {
        Expr::App { .. } | Expr::Lambda { .. } | Expr::Guard { .. } | Expr::Block(..) => false,
        Expr::BinOp { op, .. } if *op == "==" || *op == "!=" => false,
        _ => {
            let mut ok = true;
            crate::for_each_child(e, |c| ok &= cheap_key(c));
            ok
        }
    }
}

/// Every mention of `var` in `e`, on every path.
fn mentions(var: &str, e: &Expr) -> usize {
    let here = matches!(e, Expr::Ident(n, _, _) if n == var) as usize;
    let mut n = here;
    crate::for_each_child(e, |c| n += mentions(var, c));
    n
}

/// Mentions of `v` that are operands forced by a call consuming `var` as its
/// first argument, or None when some mention of `v` in a sibling of such a
/// call is not one: inside a lambda, a list or another call, it may be forced
/// after the write.
fn fed_to_consumer(var: &str, v: &str, e: &Expr) -> Option<usize> {
    let mut n = 0;
    // a join onto `var` renders every other piece before it writes
    if let Some(pieces) = joined_onto(var, e) {
        if pieces.iter().any(|p| matches!(p, TemplatePart::Interp(x) if forces(v, x))) {
            return Some(mentions(v, e));
        }
    }
    if let Expr::App { head, args, .. } = e {
        let consuming = matches!(head.as_ref(), Expr::Ident(h, _, _)
            if matches!(h.as_str(), "put" | grows_first!()));
        if consuming && matches!(args.first(), Some(Expr::Ident(first, _, _)) if first == var) {
            // a sibling that forces `v` on every path does so before this
            // write, and a binding forced once answers every later mention
            // from its cell
            if args[1..].iter().any(|s| forces(v, s)) {
                return Some(args[1..].iter().map(|s| mentions(v, s)).sum());
            }
            for sibling in &args[1..] {
                n += forced_operand(v, sibling)?;
            }
            return Some(n);
        }
    }
    let mut ok = true;
    crate::for_each_child(e, |c| match fed_to_consumer(var, v, c) {
        Some(k) => n += k,
        None => ok = false,
    });
    ok.then_some(n)
}

/// The pieces after the first of a template that starts with `var`.
fn joined_onto<'e>(var: &str, e: &'e Expr) -> Option<&'e [TemplatePart]> {
    let Expr::Str(parts, _) = e else { return None };
    let (first, rest) = parts.split_first()?;
    matches!(first, TemplatePart::Interp(Expr::Ident(n, _, _)) if n == var).then_some(rest)
}

/// Mentions of `v` reached from `e` through arithmetic and comparison alone,
/// which a builtin's argument evaluation forces; None for a mention anywhere
/// deeper.
fn forced_operand(v: &str, e: &Expr) -> Option<usize> {
    match e {
        Expr::Ident(n, _, _) if n == v => Some(1),
        Expr::BinOp { lhs, rhs, .. } => Some(forced_operand(v, lhs)? + forced_operand(v, rhs)?),
        _ if mentions(v, e) == 0 => Some(0),
        _ => None,
    }
}

/// Whether evaluating `e` forces `v` on every path before `e` answers. A
/// call's arguments are evaluated before it runs, but a name handed bare to a
/// function or a constructor may travel as an unforced cell, so only a
/// position that reads the value counts: an operand, the base of a field or
/// element read, an interpolation, a condition, or an argument of a builtin
/// write. A lambda runs later, and one arm of an `if` (and so of `and` and
/// `or`, which are written as one) may not run.
fn forces(v: &str, e: &Expr) -> bool {
    forces_in(v, e, true)
}

fn forces_in(v: &str, e: &Expr, read: bool) -> bool {
    let strict_builtin = |h: &str| matches!(h, "put" | "length" | "keys" | grows_first!());
    match e {
        Expr::Ident(n, _, _) => read && n == v,
        Expr::Lambda { .. } | Expr::Block(..) => false,
        Expr::Field { base, .. } => forces_in(v, base, true),
        Expr::Index { base, index, .. } => forces_in(v, base, true) || forces_in(v, index, true),
        Expr::BinOp { lhs, rhs, .. } => forces_in(v, lhs, true) || forces_in(v, rhs, true),
        Expr::Str(parts, _) => parts.iter().any(|p| match p {
            TemplatePart::Interp(x) => forces_in(v, x, true),
            TemplatePart::Lit(_) => false,
        }),
        Expr::Guard { cond, .. } => forces_in(v, cond, true),
        Expr::App { head, args, .. } => match head.as_ref() {
            Expr::Ident(h, _, _) if h == "if" && args.len() == 3 => {
                forces_in(v, &args[0], true)
                    || (forces_in(v, &args[1], read) && forces_in(v, &args[2], read))
            }
            Expr::Ident(h, _, _) if crate::ast::getter_field(h).is_some() && args.len() == 1 => {
                forces_in(v, &args[0], true)
            }
            Expr::Ident(h, _, _) => {
                let reads = strict_builtin(h.as_str());
                args.iter().any(|a| forces_in(v, a, reads))
            }
            other => forces_in(v, other, true) || args.iter().any(|a| forces_in(v, a, false)),
        },
        _ => crate::any_child(e, |c| forces_in(v, c, false)),
    }
}

/// Mentions of `var` that are the base of a field read, `var.x`. By the time
/// this pass runs a read is the getter applied to the record, so both
/// spellings are one read.
fn field_reads_in(var: &str, e: &Expr) -> usize {
    let is_var = |b: &Expr| matches!(b, Expr::Ident(n, _, _) if n == var);
    let here = match e {
        Expr::Field { base, .. } => is_var(base),
        Expr::App { head, args, .. } => {
            matches!(head.as_ref(), Expr::Ident(n, _, _) if crate::ast::getter_field(n).is_some())
                && args.len() == 1
                && is_var(&args[0])
        }
        _ => false,
    } as usize;
    here + child_exprs(e).map(|c| field_reads_in(var, c)).sum::<usize>()
}

/// A line that does IO and the lines below it are two children, in the order
/// they run: the lines below stand in a function the program did not write,
/// which runs once.
fn child_exprs(e: &Expr) -> Kids<'_> {
    if let Some((what, below)) = crate::order::line(e) {
        return Kids::Two(Some(what), Some(below));
    }
    match e {
        Expr::Field { base: x, .. }
        | Expr::Upcast { expr: x, .. }
        | Expr::Lambda { body: x, .. } => Kids::Two(Some(x), None),
        Expr::Index { base: a, index: b, .. }
        | Expr::BinOp { lhs: a, rhs: b, .. }
        | Expr::Join { lhs: a, rhs: b, .. } => Kids::Two(Some(a), Some(b)),
        Expr::Block(stmts, _) => Kids::Stmts(stmts.iter()),
        Expr::App { head, args, .. } => Kids::Head(Some(head), args.iter()),
        Expr::Guard { cond, early, rest, .. } => Kids::Guard(Some(cond), Some(early), rest.iter()),
        Expr::List(items, _) => Kids::Exprs(items.iter()),
        Expr::MapLit(pairs, _) => Kids::Pairs(None, pairs.iter()),
        Expr::Str(parts, _) => Kids::Parts(parts.iter()),
        Expr::Partial(..) | Expr::Int(..) | Expr::Float(..) | Expr::Bytes(..) | Expr::Ident(..) => {
            Kids::Two(None, None)
        }
    }
}

/// The direct children of an expression, in evaluation order. The walks in
/// this file ask for them once per node per fixpoint round, so they come from
/// the tree in place rather than through a list built for each node.
enum Kids<'a> {
    Two(Option<&'a Expr>, Option<&'a Expr>),
    Head(Option<&'a Expr>, std::slice::Iter<'a, Expr>),
    Guard(Option<&'a Expr>, Option<&'a Expr>, std::slice::Iter<'a, Stmt>),
    Stmts(std::slice::Iter<'a, Stmt>),
    Exprs(std::slice::Iter<'a, Expr>),
    Pairs(Option<&'a Expr>, std::slice::Iter<'a, (Expr, Expr)>),
    Parts(std::slice::Iter<'a, crate::ast::TemplatePart>),
}

impl<'a> Iterator for Kids<'a> {
    type Item = &'a Expr;
    fn next(&mut self) -> Option<&'a Expr> {
        match self {
            Kids::Two(a, b) => a.take().or_else(|| b.take()),
            Kids::Head(h, rest) => h.take().or_else(|| rest.next()),
            Kids::Guard(c, e, rest) => {
                c.take().or_else(|| e.take()).or_else(|| rest.next().map(Stmt::expr))
            }
            Kids::Stmts(rest) => rest.next().map(Stmt::expr),
            Kids::Exprs(rest) => rest.next(),
            Kids::Pairs(v, rest) => v.take().or_else(|| {
                let (k, val) = rest.next()?;
                *v = Some(val);
                Some(k)
            }),
            Kids::Parts(rest) => rest.find_map(|p| match p {
                crate::ast::TemplatePart::Interp(x) => Some(x),
                crate::ast::TemplatePart::Lit(_) => None,
            }),
        }
    }
}

/// Every mention of `name` in `e` that is not the head of an application of
/// exactly `arity` arguments, or of another count a group of `name` is
/// declared at — a bare reference, or a partial application.
///
/// This was `escapes_as_value`'s inner walk until 2026-09-16, and it is kept as
/// the reference `Mentions` is checked against: the index is the same answer
/// read off one pass, and the spec below runs both over the programs this
/// repository actually compiles. `declared` joined it on 2026-10-26, when a
/// call to another group of the same name stopped counting as an escape.
#[cfg(test)]
fn mentioned_as_value(e: &Expr, name: &str, arity: usize, declared: &[usize]) -> bool {
    if let Expr::Ident(n, _, _) = e {
        return n == name;
    }
    if let Expr::App { head, args, .. } = e {
        let called = matches!(head.as_ref(), Expr::Ident(n, _, _) if n == name)
            && (args.len() == arity || declared.contains(&args.len()));
        let escaping_head = match called {
            true => false,
            false => mentioned_as_value(head, name, arity, declared),
        };
        return escaping_head || args.iter().any(|a| mentioned_as_value(a, name, arity, declared));
    }
    child_exprs(e).any(|c| mentioned_as_value(c, name, arity, declared))
}

/// The hand-over being asked about: which group, at which arity, at which
/// parameter. Fixed for the whole walk, so it travels as one value rather than
/// three that every recursive call has to thread by hand.
struct Handover<'a> {
    name: &'a str,
    arity: usize,
    i: usize,
}

/// Every name a lambda body binds for itself: the locals of its blocks and
/// guards, added to the parameters the caller already put in the set.
fn collect_bound_names(e: &Expr, out: &mut HashSet<String>) {
    match e {
        Expr::Block(stmts, _) => {
            for stmt in stmts {
                if let Stmt::Bind { pattern: Pattern::Var(n, _), .. } = stmt {
                    out.insert(n.to_string());
                }
            }
        }
        Expr::Lambda { params, .. } => out.extend(params.iter().map(|(n, _)| n.clone())),
        _ => {}
    }
    for child in child_exprs(e) {
        collect_bound_names(child, out);
    }
}

/// Outside a lambda, every hand-over is the one the use count measured, so this
/// answers yes. Inside one, only a value the lambda builds from what it binds
/// itself is fresh on each run — a captured name is handed over once per
/// invocation and the count says nothing about how many that is.
fn hands_over_fresh(arg: &Expr, lambda_bound: Option<&HashSet<String>>) -> bool {
    let Some(bound) = lambda_bound else { return true };
    let mut names = Vec::new();
    collect_idents_here(arg, &mut names);
    names.iter().all(|n| bound.contains(n))
}

fn collect_idents_here(e: &Expr, out: &mut Vec<String>) {
    if let Expr::Ident(name, _, _) = e {
        out.push(name.to_string());
    }
    for child in child_exprs(e) {
        collect_idents_here(child, out);
    }
}

/// A set of source positions: the declaration's file, and a span's line and
/// column inside it. The file is shared — `stamp_file` hands every declaration
/// in a module the same `Rc`, so building a key is a refcount bump.
pub type Sites = HashSet<(std::sync::Arc<str>, usize, usize)>;

/// A set of (group name, arity, parameter index) triples. Kept apart from
/// `Sites`, which it used to share an alias with on the grounds that "the two
/// happen to have the same shape" — they do, and a blanket change of that
/// shape compiled everywhere it should not have.
///
/// Keyed by name alone, so a question borrows the name it is asked with: the
/// analyses ask about every argument of every call, and the emitter asks
/// again for every call it writes.
#[derive(Default, Debug, Clone)]
pub struct Slots(HashMap<String, Vec<(usize, usize)>>);

impl Slots {
    pub fn contains(&self, name: &str, arity: usize, i: usize) -> bool {
        self.0.get(name).is_some_and(|slots| slots.contains(&(arity, i)))
    }

    pub fn insert(&mut self, (name, arity, i): (String, usize, usize)) -> bool {
        let slots = self.0.entry(name).or_default();
        let new = !slots.contains(&(arity, i));
        if new {
            slots.push((arity, i));
        }
        new
    }

    fn remove(&mut self, name: &str, arity: usize, i: usize) {
        if let Some(slots) = self.0.get_mut(name) {
            slots.retain(|&s| s != (arity, i));
        }
    }

    pub fn len(&self) -> usize {
        self.0.values().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, usize, usize)> {
        self.0
            .iter()
            .flat_map(|(name, slots)| slots.iter().map(move |&(a, i)| (name.as_str(), a, i)))
    }
}

/// Two answers agree when they hold the same slots, in whatever order.
impl PartialEq for Slots {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().all(|(n, a, i)| other.contains(n, a, i))
    }
}

#[cfg(test)]
mod one_analysis_answers_what_three_answered {
    use super::*;

    /// The three questions asked the way they were asked before: each building
    /// its own `Analysis`. That is the oracle, and it is the three public
    /// wrappers, unchanged and still exported.
    fn separately(program: &Program) -> EmitterFacts {
        let builders = string_builders(program);
        let fields = builders::joined_fields(&Analysis::new(program), &builders.1);
        (in_place_pushes(program), reusable_records(program), builders, fields)
    }

    fn agrees_over(program: &Program) {
        let (want_push, want_rec, (want_join, want_slot, want_carry), want_fields) =
            separately(program);
        let (got_push, got_rec, (got_join, got_slot, got_carry), got_fields) =
            for_the_emitter(program);
        assert_eq!(want_push, got_push, "in_place_pushes differs when the Analysis is shared");
        assert_eq!(want_rec, got_rec, "reusable_records differs when the Analysis is shared");
        assert_eq!(want_join, got_join, "builder joins differ when the Analysis is shared");
        assert_eq!(want_slot, got_slot, "builder params differ when the Analysis is shared");
        assert_eq!(want_carry, got_carry, "builder carried differs when the Analysis is shared");
        assert_eq!(want_fields, got_fields, "joined fields differ when the Analysis is shared");
    }

    #[test]
    fn over_the_library_the_compiler_carries() {
        let program = crate::compile_module(std::path::Path::new("lib/json"), false)
            .expect("lib/json compiles");
        agrees_over(&program);
    }

    #[test]
    fn over_a_program_that_answers_two_of_the_three_yes() {
        // A push into a unique list and a string accumulator carried round a
        // loop, so two of the three answer YES rather than three empty answers
        // agreeing with each other. `reusable_records` is left to the lib/json
        // case above, which is full of real records; a hand-written one here
        // bought nothing the library does not already cover.
        let src = concat!(
            "fn grow xs 0\n  xs\n\n",
            "fn grow xs n\n  grow (push xs \"x\") (n - 1)\n\n",
            "fn spell acc 0\n  acc\n\n",
            "fn spell acc n\n  spell \"{acc}{n}\" (n - 1)\n\n",
            "play = print \"{length (grow [] 3)} {spell \"\" 3}\"\n"
        );
        let program = crate::compile("test.kso", src, false).expect("the sample compiles");
        // Two of the three must actually answer, or this is three empty
        // answers agreeing with each other and it would pass with the sharing
        // removed, with it wrong, or with the functions gutted.
        let (pushes, _, (joins, _, _), _) = for_the_emitter(&program);
        assert!(!pushes.is_empty(), "the sample was meant to push into a unique list");
        assert!(!joins.is_empty(), "the sample was meant to carry a string accumulator");
        agrees_over(&program);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn json_accumulator_pushes_flagged() {
        let program = crate::compile_module(Path::new("lib/json"), false).unwrap();
        let p = in_place_pushes(&program);
        assert!(
            p.iter().any(|(f, _, _)| f.ends_with("value.kso")),
            "array accumulator push should be in-place, got {p:?}"
        );
        assert!(
            p.iter().any(|(f, _, _)| f.ends_with("text.kso")),
            "string accumulator pushes should be in-place, got {p:?}"
        );
    }

    #[test]
    fn aliased_list_not_flagged() {
        // xs is pushed twice, so neither push uniquely owns it — mutating in
        // place would corrupt the other reference. Must stay allocating.
        let src = "fn dup xs\n  a = push xs 1\n  b = push xs 2\n  push a b\n\nplay = print \"{length (dup [1 2 3])}\"\n";
        let program = crate::compile("test.kso", src, false).unwrap();
        assert!(in_place_pushes(&program).is_empty(), "aliased pushes must not be marked in-place");
    }

    /// The walk this replaced, asked the way `escapes_as_value` asked it.
    fn walked(program: &Program, name: &str, arity: usize) -> bool {
        let declared: Vec<usize> =
            program.fns.iter().filter(|d| d.name == name).map(|d| d.params.len()).collect();
        program.fns.iter().any(|d| {
            d.body.iter().any(|s| {
                let e = s.expr();
                mentioned_as_value(e, name, arity, &declared)
            })
        })
    }

    /// Every name the index could be asked about, at every arity the program
    /// uses, on real programs rather than a fixture.
    ///
    /// The index is not an approximation of the walk and this says so on the
    /// programs this repository compiles: the same question, both ways, for
    /// every (name, arity) pair `escapes_as_value` can be handed. Watched red
    /// before it was trusted: with `escapes` answering `self.bare.contains`
    /// alone, so that an application head with the wrong argument count
    /// stopped escaping, it names the first disagreement it finds —
    /// "lib/json: the index and the walk disagree about `Get_position` at
    /// arity 0".
    fn agrees_on(dir: &str) {
        let program = crate::compile_module(std::path::Path::new(dir), false)
            .unwrap_or_else(|e| panic!("{dir} compiles: {e}"));
        let index = Mentions::of(&program);
        let mut arities: Vec<usize> = program.fns.iter().map(|d| d.params.len()).collect();
        arities.push(0);
        arities.sort_unstable();
        arities.dedup();
        let names: Vec<&str> = {
            let mut v: Vec<&str> = program.fns.iter().map(|d| d.name.as_str()).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let mut asked = 0usize;
        for name in &names {
            for arity in &arities {
                let want = walked(&program, name, *arity);
                let got = index.escapes(name, *arity);
                assert_eq!(
                    want, got,
                    "{dir}: the index and the walk disagree about `{name}` at arity {arity}"
                );
                asked += 1;
            }
        }
        assert!(asked > 500, "{dir} asks {asked} questions, too few to prove anything");
    }

    #[test]
    fn the_value_mention_index_agrees_with_the_walk_it_replaced() {
        agrees_on("lib/json");
        agrees_on("bench/compile_corpus");
    }
}

#[cfg(test)]
mod the_group_index_answers_what_the_scan_answered {
    use super::*;

    /// What `group` did before the index existed, kept as the oracle.
    fn scanned<'a>(program: &'a Program, name: &str, arity: usize) -> Vec<&'a FnDecl> {
        program.fns.iter().filter(|d| d.name == name && d.params.len() == arity).collect()
    }

    /// Every question the fixpoint can ask, asked both ways.
    ///
    /// The names are the program's own, and the arities are every arity any
    /// declaration has -- not just each name's own -- because the index is
    /// keyed by NAME and filters arity off the result, so a name declared at
    /// two arities is exactly where a wrong filter shows up. A name nothing
    /// declares is asked too: the scan answered the empty vector for one and
    /// so must the index.
    fn agrees_over(program: &Program) {
        let mut arities: Vec<usize> = program.fns.iter().map(|d| d.params.len()).collect();
        arities.sort_unstable();
        arities.dedup();
        let a = Analysis::new(program);
        let mut names: Vec<&str> = program.fns.iter().map(|d| d.name.as_str()).collect();
        names.push("a name nothing declares");
        for name in names {
            for &arity in arities.iter().chain(std::iter::once(&99)) {
                let want = scanned(program, name, arity);
                let got: Vec<&FnDecl> = a.group(name, arity).collect();
                assert_eq!(
                    want.len(),
                    got.len(),
                    "`{name}` at arity {arity}: the scan found {} declarations and the index \
                     found {}",
                    want.len(),
                    got.len()
                );
                for (w, g) in want.iter().zip(got.iter()) {
                    assert!(
                        std::ptr::eq(*w, *g),
                        "`{name}` at arity {arity}: the index answered a different declaration, \
                         or the same ones in a different order -- the fixpoint reads them in \
                         order and `arms_move` stops at the first arm that disproves, so \
                         order is part of the answer"
                    );
                }
            }
        }
    }

    #[test]
    fn over_the_library_the_compiler_carries() {
        // lib/json is the largest program the compiler always has to hand, and
        // it declares names at more than one arity, which is the case a
        // name-keyed index has to get right.
        let program =
            crate::compile_module(std::path::Path::new("lib/json"), false).expect("lib/json");
        agrees_over(&program);
    }

    #[test]
    fn over_a_name_declared_at_two_arities() {
        // The shape the index is keyed against, written small: one name at two
        // arities, and a second name that shares neither.
        let src = concat!(
            "fn f x\n  x\n\n",
            "fn f x y\n  x + y\n\n",
            "fn g x\n  x\n\n",
            "play = print \"{f 1} {f 1 2} {g 3}\"\n"
        );
        let program = crate::compile("test.kso", src, false).expect("the fixture compiles");
        agrees_over(&program);
    }
}
