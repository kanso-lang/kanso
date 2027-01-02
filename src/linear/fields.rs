//! What the fields of a record hold, and whether a write may go into one in
//! place: `st.out`, and through the records between, `st.box.out`.

use std::borrow::Cow;

use super::*;

/// Where an answer stands in `returns_field`.
pub(super) const ANSWER: usize = 0;

/// What the laps of `field_fixpoint` ask of a group and no lap changes.
struct Group<'a> {
    name: String,
    arity: usize,
    sites: Vec<Site<'a>>,
    /// No arm reads an element.
    quiet: bool,
}

/// A call's arguments, and the arm it stands in.
type Site<'a> = (&'a FnDecl, &'a [Expr]);

impl<'a> Analysis<'a> {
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
    pub(super) fn field_fixpoint(&mut self) {
        self.folders = self.gather_folders();
        let mut written = self.written_fields();
        if written.is_empty() {
            return;
        }
        let mut answers: Vec<(String, Vec<(&'a str, usize)>)> =
            written.iter().map(|f| (f.clone(), Vec::new())).collect();
        for &decl in &self.real {
            let last = decl.body.last().map(Stmt::expr);
            for (f, groups) in &mut answers {
                if last.is_some_and(|e| self.could_hold(e, f))
                    && self.returns_field.insert(f, &decl.name, decl.params.len(), ANSWER)
                {
                    groups.push((&decl.name, decl.params.len()));
                }
            }
            let group = (decl.name.as_str(), decl.params.len());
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
        let wanted = self.wanted(&written);
        let called =
            wanted.into_iter().filter(|((name, arity, _), _)| self.called_by_name(name, *arity));
        let named = called.map(|((name, arity, i), want)| (name.to_string(), arity, i, want));
        let folded = self.folders.keys().map(|name| (name.clone(), 2, 0, Want::Fields));
        // A path through a map is asked of every parameter that may hold it,
        // since every arm the map reaches has to let its elements go.
        let mut through: Vec<String> = written.extract_if(|f| f.contains(ELEMENT)).collect();
        // an element is asked about before what is inside it
        through.sort_unstable();
        let seeded: Vec<_> = named.chain(folded).collect();
        let written_ids: Vec<u32> =
            written.iter().map(|f| self.field_params.intern_path(f)).collect();
        for (name, arity, i, want) in seeded {
            if want == Want::Fields && !written_ids.is_empty() {
                self.field_params.insert_many(&written_ids, &name, arity, i);
            }
            self.records_handed.insert((name, arity, i));
        }
        for path in &through {
            let pid = self.field_params.intern_path(path);
            for name in self.folders.keys() {
                self.field_params.insert_at(pid, name, 2, 0);
            }
        }
        if !through.is_empty() {
            let through_ids: Vec<u32> =
                through.iter().map(|p| self.field_params.intern_path(p)).collect();
            for decl in &self.real {
                let arity = decl.params.len();
                if !self.called_by_name(&decl.name, arity) {
                    continue;
                }
                for (j, param) in decl.params.iter().enumerate() {
                    let Some(p) = param.bound() else { continue };
                    let mut held = ("", false);
                    for (path, &pid) in through.iter().zip(&through_ids) {
                        let step = path.split(PATH).next().unwrap_or(path);
                        if held.0 != step {
                            held = (step, may_hold(p, step, &decl.body));
                        }
                        if held.1 {
                            self.field_params.insert_at(pid, &decl.name, arity, j);
                        }
                    }
                }
            }
        }
        // An entry goes the moment its check fails, rather than at the end of
        // the lap, so a refusal that cascades through a chain of calls is
        // seen by the next entry asked rather than the next lap. Each check
        // only turns from yes to no as the sets lose entries, so a no read
        // against a larger set is a no against the fixpoint, and the order
        // the entries are asked in cannot change what is left.
        let mut groups: Vec<Group<'a>> = Vec::new();
        // Each path, its index in `field_params.paths`, and where the group of
        // each parameter asked about it is.
        type AskedPath = (String, u32, Vec<(u32, u32)>);
        let mut asked: Vec<AskedPath> = self
            .field_params
            .paths
            .iter()
            .enumerate()
            .map(|(pid, path)| (path.clone(), pid as u32, Vec::new()))
            .collect();
        let mut facts = std::mem::take(&mut self.field_params);
        for (name, held) in &mut facts.by_name {
            let mut last = (u32::MAX, false);
            held.sort_unstable_by_key(|&(_, arity, _)| arity);
            held.retain(|&(path, arity, i)| {
                if last.0 != arity {
                    let sites = self.call_sites(name, arity as usize);
                    last = (arity, sites.is_some());
                    if let Some(sites) = sites {
                        let arity = arity as usize;
                        let quiet = self.arms_read_no_element(name, arity);
                        groups.push(Group { name: name.clone(), arity, sites, quiet });
                    }
                }
                if last.1 {
                    asked[path as usize].2.push((groups.len() as u32 - 1, i));
                } else {
                    facts.held -= 1;
                }
                last.1
            });
        }
        self.field_params = facts;
        asked.sort_unstable_by(|(a, _, _), (b, _, _)| a.cmp(b));
        answers.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
        let mut handed: Vec<(String, usize, usize)> = self
            .records_handed
            .iter()
            .map(|(name, arity, i)| (name.to_string(), arity, i))
            .collect();
        let mut answered: Vec<(&'a str, usize)> = self.records_answered.iter().copied().collect();
        // Nothing inside an element is alone when the element is not. The two
        // are asked of the same parameters (`may_hold`).
        let above = |path: &str| through.iter().rev().find(|a| below_path(path, a));
        loop {
            let mut changed = false;
            handed.retain(|(name, arity, i)| {
                let folded = |ctx: &FnDecl, e: &Expr| self.unique_in(e, ctx, None);
                // Every caller of a linear parameter hands it over by the facts
                // the first fixpoint left, and these only add to them.
                let kept = (self.linear_params.contains(name, *arity, *i)
                    || self.call_sites_hand_over(name, *arity, *i))
                    && self.folds_hand(name, *arity, folded);
                if !kept {
                    self.records_handed.remove(name, *arity, *i);
                    changed = true;
                }
                kept
            });
            answered.retain(|&(name, arity)| {
                let kept = self.answers_alone(name, arity);
                if !kept {
                    self.records_answered.remove(&(name, arity));
                    changed = true;
                }
                kept
            });
            for (path, pid, slots) in &mut asked {
                let (through, above) = (path.contains(ELEMENT), above(path));
                slots.retain(|&(group, i)| {
                    let i = i as usize;
                    let Group { name, arity, sites, quiet } = &groups[group as usize];
                    let folded = |ctx: &FnDecl, e: &Expr| self.holds_field_alone(e, path, ctx);
                    let kept = above.is_none_or(|a| self.field_params.contains(name, *arity, i, a))
                        && self.fields_handed_over(sites, i, path)
                        && self.folds_hand(name, *arity, folded)
                        && (!through || *quiet || self.arms_let_go(name, *arity, i, path));
                    if !kept {
                        self.field_params.remove_at(*pid, name, *arity, i);
                        changed = true;
                    }
                    kept
                });
            }
            for (path, groups) in &mut answers {
                let above = above(path);
                groups.retain(|&(name, arity)| {
                    let holds = |d: &FnDecl| {
                        d.body.last().is_some_and(|stmt| {
                            matches!(stmt, Stmt::Expr(e) if self.holds_field_alone(e, path, d))
                        })
                    };
                    let kept = above
                        .is_none_or(|a| self.returns_field.contains(name, arity, ANSWER, a))
                        && self.group(name, arity).all(holds);
                    if !kept {
                        self.returns_field.remove(path, name, arity, ANSWER);
                        changed = true;
                    }
                    kept
                });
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
    pub(super) fn wanted(&self, written: &HashSet<String>) -> HashSet<Wanted<'a>> {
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
    pub(super) fn folds_hand(
        &self,
        name: &str,
        arity: usize,
        ok: impl Fn(&FnDecl, &Expr) -> bool,
    ) -> bool {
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
    pub(super) fn gather_folders(&self) -> crate::hash::Map<String, Folder<'a>> {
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
                            body: match body.as_ref() {
                                Expr::Block(lines, _) => lines.clone(),
                                e => vec![Stmt::Expr(e.clone())],
                            },
                            file: ctx.file.clone(),
                            synthetic: false,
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

    /// Every call to the group, or none of them when one stands under a lambda:
    /// that one runs when somebody else decides, so nothing it hands over is
    /// known to be alone. The fixpoint asks about the same calls once for
    /// each path of each parameter on each lap, and no lap changes them, so the
    /// bodies are walked once.
    fn call_sites(&self, name: &str, arity: usize) -> Option<Vec<Site<'a>>> {
        /// Answers no at the first call under a lambda.
        fn walk<'a>(
            ctx: &'a FnDecl,
            e: &'a Expr,
            group: (&str, usize),
            lambda: bool,
            out: &mut Vec<Site<'a>>,
        ) -> bool {
            if let Expr::App { head, args, .. } = e {
                let named = matches!(head.as_ref(), Expr::Ident(n, _, _) if n == group.0);
                if named && args.len() == group.1 {
                    if lambda {
                        return false;
                    }
                    out.push((ctx, args));
                }
            }
            let lambda = lambda || matches!(e, Expr::Lambda { .. });
            child_exprs(e).all(|c| walk(ctx, c, group, lambda, out))
        }
        let mut out = Vec::new();
        self.mentions
            .mentioning(name)
            .iter()
            .map(|&d| &self.program.fns[d])
            .all(|ctx| ctx.body.iter().all(|s| walk(ctx, s.expr(), (name, arity), false, &mut out)))
            .then_some(out)
    }

    /// Every call hands in, at `i`, a record whose field `f` is alone.
    fn fields_handed_over(&self, sites: &[Site], i: usize, f: &str) -> bool {
        sites.iter().all(|(ctx, args)| self.holds_field_alone(&args[i], f, ctx))
    }

    /// Whether `holds_field_alone` could answer yes of `e` under any facts at
    /// all. It is asked before a group is filed as one that might, since most
    /// answer a string or a number.
    fn could_hold(&self, e: &Expr, f: &str) -> bool {
        let first = f.split(PATH).next().unwrap_or(f);
        match e {
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _) => match self.type_fields.get(n.as_str()) {
                    Some(fields) => fields.iter().any(|x| x == first),
                    None => {
                        matches!(n.as_str(), "if" | "put" | "delete")
                            || self.hands_back.contains(n.as_str())
                            || crate::ast::getter_field(n).is_some()
                            || self.group(n, args.len()).next().is_some()
                    }
                },
                _ => false,
            },
            Expr::MapLit(..) => first == ELEMENT,
            Expr::Guard { .. } | Expr::Ident(..) | Expr::Field { .. } | Expr::Index { .. } => true,
            _ => false,
        }
    }

    /// The record `e` evaluates to holds, in field `f`, a value nothing else
    /// holds.
    ///
    /// `f` may be a path, `box.out`: then the record in `box` is alone, and
    /// holds `out` alone.
    pub(super) fn holds_field_alone(&self, e: &Expr, f: &str, ctx: &FnDecl) -> bool {
        if let Some(at) = self.place(e, ctx) {
            return self.place_holds_alone(&at, f, ctx);
        }
        let (first, rest) = match f.split_once(PATH) {
            Some((first, rest)) => (first, Some(rest)),
            None => (f, None),
        };
        let alone = |v: &Expr| {
            self.unique_in(v, ctx, None) && rest.is_none_or(|r| self.holds_field_alone(v, r, ctx))
        };
        match e {
            Expr::MapLit(entries, _) if first == ELEMENT => entries.iter().all(|(_, v)| alone(v)),
            Expr::App { head, args, .. } => match head.as_ref() {
                Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                    self.holds_field_alone(&args[1], f, ctx)
                        && self.holds_field_alone(&args[2], f, ctx)
                }
                Expr::Ident(n, _, _)
                    if first == ELEMENT && matches!(n.as_str(), "put" | "delete") =>
                {
                    self.holds_field_alone(&args[0], f, ctx)
                        && self.unique_in_with(&args[0], ctx, None, Some(e))
                        && (n == "delete" || args.get(2).is_some_and(alone))
                }
                Expr::Ident(n, _, _) => match self.type_fields.get(n.as_str()) {
                    Some(fields) => {
                        fields.len() == args.len()
                            && fields
                                .iter()
                                .position(|x| x == first)
                                .is_some_and(|k| alone(&args[k]))
                    }
                    None => self.returns_field.contains(n, args.len(), ANSWER, f),
                },
                _ => false,
            },
            Expr::Guard { early, rest, .. } => {
                self.holds_field_alone(early, f, ctx)
                    && matches!(rest.last(), Some(Stmt::Expr(t)) if self.holds_field_alone(t, f, ctx))
            }
            // a parameter is a place
            Expr::Ident(n, _, _) => {
                bound_in(&ctx.body, n).is_some_and(|b| self.holds_field_alone(b, f, ctx))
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
    pub(super) fn field_moves(&self, p: &str, f: &str, ctx: &FnDecl) -> bool {
        let arity = ctx.params.len();
        let Some(j) = ctx.params.iter().position(|q| q.bound() == Some(p)) else {
            return false;
        };
        if !self.field_params.contains(&ctx.name, arity, j, f)
            || !self.records_handed.contains(&ctx.name, arity, j)
        {
            return false;
        }
        moves_within(p, f, &ctx.body)
    }
}

/// Whether one use in `body` may hold what `p` has at the path `f`, `p` being
/// handed over to it.
pub(super) fn moves_within(p: &str, f: &str, body: &[Stmt]) -> bool {
    if f.is_empty() {
        return effective_uses(p, body) <= 1;
    }
    let mut tally = FieldTally::default();
    for stmt in body {
        tally.walk(p, f, stmt.expr(), false);
    }
    if tally.refused || tally.mentions != tally.field_reads {
        return false;
    }
    if tally.spared && effective_uses_within(p, f, body) > 1 {
        return false;
    }
    // a read of the record that holds `f` holds `f` with it, and only the
    // reads of `f` itself are counted by path
    tally.reads_of_f == 1 || (tally.reads_above == 0 && effective_uses_of_field(p, f, body) == 1)
}

/// The parameter and field a read names, spelled `p.f` or as its getter.
pub(super) fn field_read(e: &Expr) -> Option<(&str, &str)> {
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
pub(super) fn field_path(e: &Expr) -> Option<(&str, Cow<'_, str>)> {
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
impl<'a> Analysis<'a> {
    fn written_fields(&self) -> HashSet<String> {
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
        /// What `e` reads, by the parameter it reads from.
        fn read<'a>(
            a: &Analysis,
            decl: &'a FnDecl,
            e: &Expr,
        ) -> Option<(Option<Slot<'a>>, String)> {
            if let Some((p, f)) = field_path(e) {
                if let Some(slot) = named(decl, p) {
                    return Some((Some(slot), f.into_owned()));
                }
            }
            match a.place(e, decl) {
                Some(at) => Some((named(decl, at.param), at.path)),
                None => field_path(e).map(|(_, f)| (None, f.into_owned())),
            }
        }
        fn walk<'a>(a: &Analysis, decl: &'a FnDecl, e: &'a Expr, out: &mut Writes<'a>) {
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
                    Expr::Ident(callee, _, _)
                        if crate::ast::getter_field(callee).is_none()
                            && !a.types.contains(callee.as_str()) =>
                    {
                        for (i, arg) in args.iter().enumerate() {
                            let to = (callee.as_str(), args.len(), i);
                            match read(a, decl, arg) {
                                Some((Some(from), f)) if f.is_empty() => {
                                    out.handed.push((from, to))
                                }
                                Some((by, f)) => out.given.push((f, by, to)),
                                None => {}
                            }
                        }
                        None
                    }
                    _ => None,
                },
                // a template that starts with a field joins onto it
                _ => first_piece(e),
            };
            if let Some((by, f)) = into.and_then(|into| read(a, decl, into)) {
                if let Some(slot) = by {
                    out.params.entry(slot).or_default().insert(f.clone());
                }
                if !f.is_empty() {
                    out.fields.insert(f);
                }
            }
            for c in child_exprs(e) {
                walk(a, decl, c, out);
            }
        }
        let mut out = Writes::default();
        let lambdas = self.folders.values().filter_map(|folder| folder.lambda.as_ref());
        for decl in self.real.iter().copied().chain(lambdas) {
            for stmt in &decl.body {
                walk(self, decl, stmt.expr(), &mut out);
            }
        }
        let Writes { mut fields, mut params, given, handed } = out;
        // what is written of the parameter a value is handed to is written of
        // the one it came from, until a pass adds nothing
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
                    let path = joined(held, &f);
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
}

/// Every mention of a parameter in one arm, counted without the
/// one-arm-of-an-if discount the use counts give: how often it is named,
/// how often as the base of a field read, how often that field is `f`, and
/// whether any mention sits under a lambda.
#[derive(Default)]
pub(super) struct FieldTally {
    mentions: usize,
    field_reads: usize,
    reads_of_f: usize,
    /// The reads of a record on the way to `f`, which are reads of `f` too.
    reads_above: usize,
    refused: bool,
    /// An arm that names the record and does not read `f` was let off below. A
    /// line above the choice may have moved `f` out already, and then the arm
    /// hands on a record that was written into, so the caller counts by path.
    spared: bool,
}

/// Whether the field `f` is inside the record at `above`.
pub(super) fn below_path(f: &str, above: &str) -> bool {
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
            0 => {
                self.refused |= path.refused;
                self.spared |= path.spared || path.mentions > 0;
            }
            _ => {
                self.mentions += path.mentions;
                self.field_reads += path.field_reads;
                self.reads_of_f += path.reads_of_f;
                self.reads_above += path.reads_above;
                self.refused |= path.refused;
                self.spared |= path.spared;
            }
        }
    }
}
