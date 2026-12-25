// The questions inference makes answerable, asked on one descent: the tables
// they read, the three checks, and the walk that asks them. check.rs reads
// this file with include!, so the items stay in the check module and the
// compiler builds to the same instructions it did when they sat in check.rs
// (kanso#1867). cargo fmt does not reach an included file, so CI's format job
// checks the files under src/'s subdirectories itself.

/// The tables the two questions below read. Each check built its own and then
/// walked the whole program for itself; they are asked on one descent now, so
/// the tables travel together.
struct AfterInfer<'a, 'r> {
    /// What each dispatch group's arms say, one entry per group (see `Group`).
    groups: &'r Groups<'a>,
    /// What a dispatch group answers, built once by the caller and handed
    /// round, for the checks that ask it of a call's argument.
    returns: &'r HashMap<(&'a str, usize), crate::infer::Set>,
    /// Where an outcome is known to arrive; see `Inference::arrivals`.
    arrivals: &'r crate::hash::Set<crate::infer::Arrival>,
    /// The outcomes of the program's own among them, by name.
    outcomes: Outcomes<'r>,
    /// What the calls written out in full answer; see `Inference::told`.
    told: &'r crate::hash::Map<(usize, Span), String>,
}

impl AfterInfer<'_, '_> {
    /// The outcomes nothing takes at a place, as a sentence lists them, how
    /// many there are, and what to do about them.
    fn untaken(
        &self,
        decl: u32,
        called: &str,
        at: Span,
        pos: usize,
    ) -> Option<(String, usize, &'static str)> {
        let named = crate::infer::Outcome::Named;
        let names = self.outcomes.untaken(crate::infer::Arrival::new(decl, called, at, pos, named));
        let what = match names.as_slice() {
            [] => return None,
            [one] => format!("`{one}`"),
            [most @ .., last] => format!("`{}` or `{last}`", most.join("`, `")),
        };
        let way_out = match names.iter().all(|ty| self.outcomes.lazy(ty)) {
            true => "a lazy sequence becomes a list with `list/to_list`",
            false => "resolve it here",
        };
        Some((what, names.len(), way_out))
    }

    /// The other way out of a refused call: an arm in the function called, and
    /// the file it goes in. A library's function is not the reader's to give
    /// one, so there it is nothing. The file is named by its last segment,
    /// since where a build found it tells a reader nothing. `caller` is the
    /// file of the call, for a group whose own file is not recorded.
    ///
    /// The arm's type goes by its bare name where the file is that type's own
    /// module, and where the module's name is no name a program can write, the
    /// directory `kanso-json` among them.
    fn or_an_arm(&self, name: &str, arity: usize, arm: &str, caller: &str) -> String {
        let file = self.groups.get(&(name, arity)).map_or("", |group| {
            self.outcomes.program.fns.get(group.last as usize).map_or("", |d| d.file.as_ref())
        });
        if crate::library::is_library_file(file) {
            return String::new();
        }
        let file = if file.is_empty() { caller } else { file };
        let file = file.rsplit_once('/').map_or(file, |(_, last)| last);
        let arm = match arm.split_once("_:").and_then(|(a, ty)| Some((a, ty.split_once('/')?))) {
            Some((a, (qual, ty)))
                if qual.contains('-')
                    || crate::ast::split_qual(name).is_some_and(|q| q.0 == qual) =>
            {
                format!("{a}_:{ty}")
            }
            _ => arm.to_string(),
        };
        format!(", or give `{name}` {arm} (in {file})")
    }

    /// Whether `name` only hands what it takes at `pos` to calls that take it,
    /// by what `taken` reads off a group; see `handed_on`.
    fn handed_on(&self, name: &str, arity: usize, pos: usize, taken: fn(&Group) -> u64) -> bool {
        let takes = |name: &str, arity: usize, pos: usize| {
            let group = self.groups.get(&(name, arity));
            group.is_some_and(|g| taken(g) & (1u64 << pos.min(63)) != 0)
        };
        handed_on::handed_on(self.outcomes.program, name, arity, pos, &takes)
    }

    /// Where an operand nobody's operator takes is refused, and the function it
    /// went through. One that arrives by a parameter is refused at each call
    /// that hands it over, since that is where the mistake is. A library's
    /// line is no use to a reader, so an operand of its own that came some
    /// other way is left to the run, whose report names the program's line
    /// that called in (ruled on #2099).
    fn refused_operand(&self, decl: usize, operand: &Expr) -> Vec<RefusedAt> {
        let fns = &self.outcomes.program.fns;
        let mut refused = Vec::new();
        let mut seen = HashSet::default();
        let mut left = vec![(decl, operand.span(), None)];
        while let Some((at, span, through)) = left.pop() {
            let owner = &fns[at];
            let taken = param_written_at(owner, span).filter(|&pos| seen.insert((at, pos)));
            let calls = taken.map(|pos| crate::infer::handed_by(self.outcomes.program, at, pos));
            match calls.filter(|calls| !calls.is_empty()) {
                Some(calls) => left.extend(
                    calls.iter().flatten().map(|&(from, span)| (from as usize, span, Some(at))),
                ),
                None if crate::library::is_library_file(&owner.file) => {}
                None => {
                    let through = through.map(|at: usize| fns[at].name.clone());
                    refused.push((Some(std::sync::Arc::clone(&owner.file)), through, span));
                }
            }
        }
        refused
    }

    /// The record `e` is, where a call written out in full says so: the call
    /// itself, or a name bound to one in this body or as a constant.
    fn told(&self, decl: usize, e: &Expr) -> Option<&str> {
        let (decl, call) = match e {
            Expr::Ident(name, ..) => {
                let fns = &self.outcomes.program.fns;
                let bound = fns[decl].body.iter().find_map(|stmt| match stmt {
                    Stmt::Bind { pattern: Pattern::Var(n, _), expr } if n == name => Some(expr),
                    _ => None,
                });
                let constant = || {
                    let at = fns.iter().position(|d| d.params.is_empty() && d.name == *name)?;
                    match fns[at].body.as_slice() {
                        [Stmt::Expr(held)] => Some((at, held)),
                        _ => None,
                    }
                };
                bound.map(|held| (decl, held)).or_else(constant)?
            }
            _ => (decl, e),
        };
        let Expr::App { head, .. } = call else { return None };
        let Expr::Ident(_, at, _) = head.as_ref() else { return None };
        self.told.get(&(decl, *at)).map(String::as_str)
    }
}

/// The file a refusal is in, the function that handed the value on, and where.
type RefusedAt = (Option<std::sync::Arc<str>>, Option<String>, Span);

/// The parameter a declaration reads at `span`, where what is written there is
/// a bare parameter's name that nothing in the body binds again.
fn param_written_at(decl: &FnDecl, span: Span) -> Option<usize> {
    let mut stack: Vec<&Expr> = decl
        .body
        .iter()
        .map(|stmt| match stmt {
            Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expr,
        })
        .collect();
    let mut written = None;
    while let Some(e) = stack.pop() {
        match e {
            Expr::Ident(name, at, _) if *at == span => written = Some(name.as_str()),
            _ => crate::for_each_child(e, |c| stack.push(c)),
        }
    }
    let name = written?;
    let mut rebound = HashSet::default();
    decl.body.iter().for_each(|stmt| bound_in_stmt(stmt, &mut rebound));
    let pos = decl.params.iter().position(|p| matches!(p, Pattern::Var(n, _) if n == name))?;
    (!rebound.contains(name)).then_some(pos)
}

/// An effect handed to a position every arm throws away never happens. The
/// argument has to be known for one: a field filled from a list may be
/// anything, an effect included, and is let through (kanso#2612). What an
/// effect hands over is in its set too, so the set of one that is known holds
/// more than `DESC`.
fn effect_discarded_at(e: &Expr, tables: &AfterInfer, diags: &mut Vec<Diagnostic>) {
    use crate::infer::{Set, DESC, FN, LIST, MAP, REC, STR, WORD};
    // what a set holds when nothing is known of the value
    const ANYTHING: Set = WORD | STR | REC | LIST | MAP | FN;
    let Expr::App { head, args, piped: false, .. } = e else { return };
    let Expr::Ident(name, _, _) = head.as_ref() else { return };
    // An effect is a call, so a call handing no call has nothing to lose,
    // and asking that is a match where asking the table is a hash.
    if !args.iter().any(|a| matches!(a, Expr::App { piped: false, .. })) {
        return;
    }
    let Some(group) = tables.groups.get(&(name.as_str(), args.len())) else { return };
    if group.thrown == 0 {
        return;
    }
    let describes = |e: &Expr| -> bool {
        let Expr::App { head, args, piped: false, .. } = e else { return false };
        let Expr::Ident(name, _, _) = head.as_ref() else { return false };
        let answers = tables.returns.get(&(name.as_str(), args.len()));
        answers.is_some_and(|s| s & DESC != 0 && s & ANYTHING != ANYTHING)
    };
    for (pos, arg) in args.iter().enumerate().take(63) {
        if group.thrown & (1u64 << pos) == 0 || !describes(arg) {
            continue;
        }
        diags.push(Diagnostic::new(
            "effect",
            format!(
                "`{name}` reads none of what it is handed here, so this effect \
                 never happens — hand it back, or give `{name}` a name for it"
            ),
            arg.span(),
        ));
    }
}

/// A lazy sequence handed where a builtin takes a list. `list/map` answers a
/// record of std/list's that walks its source on demand, and a builtin whose
/// demand holds a list refuses that record on every engine, at run time and
/// with no location. The argument is known to be one when it is a call of a
/// std/list group whose every arm answers a record and nothing else. Anything
/// less certain is left to the run, the under-refusing direction.
fn lazy_where_a_list_goes(
    e: &Expr,
    aliases: &HashMap<(&str, usize), &str>,
    returns: &HashMap<(&str, usize), crate::infer::Set>,
    shadow: &dyn Fn(&str) -> bool,
    diags: &mut Vec<Diagnostic>,
) {
    use crate::infer::REC;
    let Expr::App { head, args, piped: false, .. } = e else { return };
    let Expr::Ident(name, _, _) = head.as_ref() else { return };
    // THE CHEAP TEST FIRST: an argument that calls a std/list group, read off
    // the spelling. Every call in the program reaches this line, and the
    // lookups below hash the callee's name; almost no call has such an
    // argument.
    let made_by_list = |a: &Expr| {
        matches!(a, Expr::App { head, piped: false, .. }
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if n.starts_with("list/")))
    };
    if !args.iter().any(made_by_list) {
        return;
    }
    // a std wrapper forwards to its builtin, and a name the program declares
    // otherwise is its own (the literal check above reads them the same way)
    let bare = match aliases.get(&(name.as_str(), args.len())) {
        Some(builtin) => *builtin,
        None if returns.contains_key(&(name.as_str(), args.len())) => return,
        None => name.as_str(),
    };
    let bare = bare.strip_prefix("builtin_").unwrap_or(bare);
    for (pos, arg) in args.iter().enumerate() {
        let Some(demand) = builtin_demand(bare, pos) else { continue };
        if demand & crate::infer::LIST == 0 {
            continue;
        }
        let Expr::App { head: inner, args: inner_args, piped: false, .. } = arg else { continue };
        let Expr::Ident(maker, _, _) = inner.as_ref() else { continue };
        if !maker.starts_with("list/") || shadow(maker.as_str()) || shadow(name.as_str()) {
            continue;
        }
        let Some(&answers) = returns.get(&(maker.as_str(), inner_args.len())) else { continue };
        if answers != REC {
            continue;
        }
        let want = describe_demand(demand);
        diags.push(Diagnostic::new(
            "type",
            format!(
                "`{}` takes {} here, and `{}` answers a lazy sequence — make it a list with `list/to_list`",
                crate::ast::spoken(name.as_str()),
                or_join(want),
                crate::ast::spoken(maker.as_str())
            ),
            arg.span(),
        ));
    }
}

/// A string handed to `list/concat`. Two strings join by interpolation and a
/// list of them by `text/join` (#1906), and concat stops at run time on every
/// engine when either side is a string. The argument is known to be one when
/// it is a string template, or a call of a group whose every arm answers a
/// string. A string literal is refused already by the literal check; anything
/// less certain is left to the run.
fn string_where_a_list_goes(
    e: &Expr,
    aliases: &HashMap<(&str, usize), &str>,
    returns: &HashMap<(&str, usize), crate::infer::Set>,
    shadow: &dyn Fn(&str) -> bool,
    diags: &mut Vec<Diagnostic>,
) {
    use crate::infer::STR;
    let Expr::App { head, args, piped: false, .. } = e else { return };
    let Expr::Ident(name, _, _) = head.as_ref() else { return };
    if args.len() != 2 || shadow(name.as_str()) {
        return;
    }
    let bare = match aliases.get(&(name.as_str(), args.len())) {
        Some(builtin) => *builtin,
        None if returns.contains_key(&(name.as_str(), args.len())) => return,
        None => name.as_str(),
    };
    if bare.strip_prefix("builtin_").unwrap_or(bare) != "concat" {
        return;
    }
    for arg in args {
        let a_string = match arg {
            // a plain literal is the literal check's
            Expr::Str(parts, _) => parts.iter().any(|p| !matches!(p, TemplatePart::Lit(_))),
            Expr::App { head: inner, args: inner_args, piped: false, .. } => match inner.as_ref() {
                Expr::Ident(maker, _, _) if !shadow(maker.as_str()) => returns
                    .get(&(maker.as_str(), inner_args.len()))
                    .is_some_and(|&answers| answers == STR),
                _ => false,
            },
            _ => false,
        };
        if a_string {
            diags.push(Diagnostic::new(
                "type",
                "`list/concat` joins two lists, and this is a string — two strings join by \
                 interpolation, `\"{a}{b}\"`, and a list of them by `text/join`"
                    .to_string(),
                arg.span(),
            ));
        }
    }
}

/// A list handed where a builtin takes a map: `put`, `delete`, `keys`,
/// `values` or `entries`. Each stops at run time on a list, on every engine,
/// and a list literal written in place was refused by the literal check while
/// the same list bound to a name passed (#2091's fifth item). The argument is
/// known to be a list when it is a name this declaration binds once to a list
/// literal, or a call of a group whose every arm answers a list and nothing
/// else. Anything less certain is left to the run.
fn list_where_a_map_goes(
    e: &Expr,
    aliases: &HashMap<(&str, usize), &str>,
    returns: &HashMap<(&str, usize), crate::infer::Set>,
    shadow: &dyn Fn(&str) -> bool,
    decl: &crate::ast::FnDecl,
    diags: &mut Vec<Diagnostic>,
) {
    use crate::infer::LIST;
    let Expr::App { head, args, piped: false, .. } = e else { return };
    let Expr::Ident(name, _, _) = head.as_ref() else { return };
    // THE CHEAP TEST FIRST: the callee's last segment, compared in place.
    // Every call in the program reaches this line, and the shadowing test
    // and the lookups below hash the name. Splitting the name on `/` cost
    // the front end 0.3% in a memrchr per call.
    let ends = |w: &str| {
        name.ends_with(w)
            && (name.len() == w.len() || name.as_bytes()[name.len() - w.len() - 1] == b'/')
    };
    let named = match name.as_bytes().last() {
        Some(b't') => ends("put"),
        Some(b'e') => ends("delete"),
        Some(b's') => ends("keys") || ends("values") || ends("entries"),
        _ => false,
    };
    if !named || shadow(name.as_str()) {
        return;
    }
    let bare = match aliases.get(&(name.as_str(), args.len())) {
        Some(builtin) => *builtin,
        None if returns.contains_key(&(name.as_str(), args.len())) => return,
        None => name.as_str(),
    };
    let bare = bare.strip_prefix("builtin_").unwrap_or(bare);
    let Some(demand) = builtin_demand(bare, 0) else { return };
    if demand & crate::infer::LIST != 0 || demand & crate::infer::MAP == 0 {
        return;
    }
    let Some(arg) = args.first() else { return };
    let a_list = match arg {
        Expr::Ident(n, _, _) => list_names(decl).contains(&n.as_str()),
        Expr::App { head: inner, args: inner_args, piped: false, .. } => match inner.as_ref() {
            Expr::Ident(maker, _, _) => {
                returns.get(&(maker.as_str(), inner_args.len())).is_some_and(|&s| s == LIST)
            }
            _ => false,
        },
        _ => false,
    };
    if a_list {
        diags.push(Diagnostic::new(
            "type",
            format!("`{}` takes a map here, not a list", crate::ast::spoken(name.as_str())),
            arg.span(),
        ));
    }
}

/// An argument a call answers, of one kind only, where no arm of the callee
/// takes that kind (kanso#2331). The literal check asks this of an argument
/// whose kind is on the page; here the kind is what every arm of the
/// argument's own group answers. That is a join, so it may say more than the
/// call ever answers but never less: a group that answers a map and nothing
/// else hands a map, and an arm that takes no map cannot take it. Only
/// positions where every arm restricts are asked, which `restricted` names,
/// so a call to a group with a bare binder there costs one lookup.
fn answered_argument_at(
    e: &Expr,
    tables: &AfterInfer,
    arms_of: &ArmsOf,
    shadow: &dyn Fn(&str) -> bool,
    diags: &mut Vec<Diagnostic>,
) {
    let Expr::App { head, args, piped: false, .. } = e else { return };
    let Expr::Ident(name, _, _) = head.as_ref() else { return };
    // Most calls hand no argument that is itself a call, so that is asked
    // before the table is.
    if !args.iter().any(|a| matches!(a, Expr::App { piped: false, .. })) {
        return;
    }
    // A field read is a getter whose arms do not say what it takes.
    if crate::ast::getter_field(name).is_some() {
        return;
    }
    let Some(group) = tables.groups.get(&(name.as_str(), args.len())) else { return };
    let mask = group.restricted;
    if mask == 0 {
        return;
    }
    if shadow(name.as_str()) {
        return;
    }
    for (i, arg) in args.iter().enumerate().take(64) {
        if mask & (1u64 << i) == 0 {
            continue;
        }
        let Expr::App { head: inner, args: inner_args, piped: false, .. } = arg else {
            continue;
        };
        let Expr::Ident(maker, _, _) = inner.as_ref() else { continue };
        if crate::ast::getter_field(maker).is_some() || shadow(maker.as_str()) {
            continue;
        }
        let Some(&set) = tables.returns.get(&(maker.as_str(), inner_args.len())) else {
            continue;
        };
        // A thunk is forced before it is matched, so it is the value it forces to.
        let Some(kind) = sole_kind(set & !crate::infer::THUNK) else {
            continue;
        };
        // The group's arms, threaded through `next` from its first; the
        // types are built once, the first time a call gets this far.
        let ArmsOf { program, next, types } = arms_of;
        let mut arms: Vec<&FnDecl> = Vec::new();
        let mut j = group.last;
        while j != u32::MAX {
            arms.push(&program.fns[j as usize]);
            j = next[j as usize];
        }
        arms.reverse();
        let types =
            types.get_or_init(|| program.types.iter().map(|t| (t.name.as_str(), t)).collect());
        let admitted =
            arms.iter().any(|a| a.params.get(i).is_some_and(|p| pattern_admits(p, kind, types)));
        if admitted {
            continue;
        }
        let wanted: Vec<String> =
            arms.iter().filter_map(|a| a.params.get(i)).map(describe_pattern).collect();
        diags.push(Diagnostic::new(
            "type",
            format!(
                "no arm of `{name}` takes {} here (arms take {})",
                describe_literal(kind),
                dedup_join(wanted)
            ),
            arg.span(),
        ));
    }
}

/// What `answered_argument_at` reads only when a refusal is likely: a
/// group's arms, and the program's types, built the first time one is.
struct ArmsOf<'p, 'g> {
    program: &'p Program,
    next: &'g [u32],
    types: std::cell::OnceCell<HashMap<&'p str, &'p TypeDecl>>,
}

/// What a dispatch group's arms say, gathered in one pass over the
/// declarations so that a call site pays ONE hash of the name for all of it.
/// Separate tables keyed by the name cost a string hash each to build and
/// another each to read, and a (name, arity, position) table cost one per
/// PARAMETER. Each mask holds a bit per position. A position past its width
/// reads in the under-refusing direction, and nothing in the tree is close:
/// the widest group in lib/ takes five.
#[derive(Clone, Copy)]
struct Group {
    /// what any arm answers
    returns: crate::infer::Set,
    /// the last arm; the rest thread back through `next`
    last: u32,
    /// positions at which some arm binds anything, a box included
    binds: u64,
    /// positions at which some arm names a none
    named: u64,
    /// positions at which some arm takes what a zero divisor answers
    zero: u64,
    /// positions at which no arm binds bare, for `answered_argument_at`
    restricted: u64,
    /// positions every arm throws away with `_`
    thrown: u64,
}

type Groups<'a> = crate::hash::Map<(&'a str, usize), Group>;

/// The one literal kind a return set holds, or none when it holds more than
/// one kind or anything a literal is not.
fn sole_kind(s: crate::infer::Set) -> Option<LitKind> {
    use crate::infer::{ANY_INT, FLOAT, LIST, MAP, STR};
    match s {
        MAP => Some(LitKind::Map),
        LIST => Some(LitKind::List),
        STR => Some(LitKind::Str),
        FLOAT => Some(LitKind::Float),
        s if s != 0 && s & !ANY_INT == 0 => Some(LitKind::Int),
        _ => None,
    }
}

/// The names one declaration binds to a list literal, for
/// `list_where_a_map_goes`, which asks only after it has found a call of
/// `put` or its kin. A name bound twice is left out.
fn list_names(decl: &crate::ast::FnDecl) -> Vec<&str> {
    let mut seen: Vec<&str> = Vec::new();
    let mut lists: Vec<&str> = Vec::new();
    for stmt in &decl.body {
        if let Stmt::Bind { pattern: Pattern::Var(n, _), expr } = stmt {
            if seen.contains(&n.as_str()) {
                lists.retain(|l| *l != n.as_str());
                continue;
            }
            seen.push(n.as_str());
            if matches!(expr, Expr::List(..)) {
                lists.push(n.as_str());
            }
        }
    }
    lists
}

/// Whether an arm's pattern names what a zero divisor answers: the type
/// itself, a type above it, or a typeset with one of those in it. A bare name
/// and `_` are no more an arm for it than they are for a none.
fn takes_a_zero_divisor(param: &Pattern, program: &Program) -> bool {
    fn admits(ty: &str, program: &Program) -> bool {
        matches!(ty, crate::DIVIDE_BY_ZERO | crate::MATH_FAILURE | "string" | "some" | "any")
            || program
                .types
                .iter()
                .find(|t| t.name == ty)
                .is_some_and(|t| t.members.iter().any(|m| admits(m, program)))
    }
    match param {
        Pattern::Annotated { ty, .. } => admits(ty, program),
        Pattern::Ctor { ty, .. } => {
            matches!(ty.as_str(), crate::DIVIDE_BY_ZERO | crate::MATH_FAILURE)
        }
        _ => false,
    }
}

fn field_of_none(field: &str, at: Span) -> Diagnostic {
    let message =
        format!("this can be a none, and a none has no field `{field}` — resolve it here");
    Diagnostic::new("exhaustive", message, at)
}

/// The gavel makes a receiver responsible for a none it can be handed, and
/// lets the caller discharge that by resolving first: an operator is a group
/// like any other, and a builtin has no arms at all. The report belongs at
/// the argument, because that is the line an author edits.
///
/// Inference says where a none is known to arrive (`Inference::arrivals`), after
/// the arms and the `!= none` tests around it have taken theirs out. Nothing
/// here looks at the shape of an argument, so a none reads the same written
/// in place, bound to a name, answered by a call or handed over by a `.>`.
fn none_exhaustive_at(
    e: &Expr,
    tables: &AfterInfer,
    decl: u32,
    owner: &str,
    diags: &mut Vec<Diagnostic>,
) {
    zero_divisor_at(e, tables, decl, owner, diags);
    unlisted_at(e, tables, decl, owner, diags);
    unfit_at(e, tables, decl, diags);
    let arrives = |called: &str, at: Span, pos: usize| {
        let missing = crate::infer::Outcome::Missing;
        tables.arrivals.contains(&crate::infer::Arrival::new(decl, called, at, pos, missing))
    };
    let (name, at, args, named) = match e {
        Expr::BinOp { op, lhs, rhs, span } if !matches!(*op, "==" | "!=") => {
            let named = tables.groups.get(&(*op, 2)).map_or(0, |g| g.named);
            for (pos, side) in [lhs, rhs].into_iter().enumerate() {
                if arrives(op, *span, pos) && named & (1u64 << pos) == 0 {
                    diags.push(Diagnostic::new(
                        "exhaustive",
                        format!(
                            "this can be a none and `{op}` does not take one — resolve it here"
                        ),
                        side.span(),
                    ));
                }
            }
            return;
        }
        Expr::Field { base, name, span } => {
            if arrives(name, *span, 0) {
                diags.push(field_of_none(name, base.span()));
            }
            return;
        }
        Expr::Index { base, span, .. } => {
            if arrives(crate::infer::INDEXED, *span, 0) {
                let message =
                    "this can be a none, and a none has nothing to index — resolve it here";
                diags.push(Diagnostic::new("exhaustive", message.to_string(), base.span()));
            }
            return;
        }
        Expr::App { head, args, .. } => {
            let Expr::Ident(name, at, _) = head.as_ref() else { return };
            if !(0..args.len()).any(|pos| arrives(name, *at, pos)) {
                return;
            }
            // Nobody can give a getter an arm, since it is synthesized from
            // the field read. A module checked alone is asked before the read
            // is rewritten into one, which is the arm below.
            if let Some(field) = crate::ast::getter_field(name) {
                diags.push(field_of_none(field, args[0].span()));
                return;
            }
            let group = tables.groups.get(&(name.as_str(), args.len())).map(|g| g.named);
            // A builtin has no arms to give a none to. The positions its demand
            // table constrains take the kinds it lists and never a none, which
            // is checked there by running each wrong kind, so a none reaching
            // one is refused as a group's would be. sat's `push` and kv's
            // `length` of a slice past the end passed check and stopped at run
            // time.
            if group.is_none() && !crate::check::BUILTINS.contains(&name.as_str()) {
                return;
            }
            (name, *at, args, group)
        }
        _ => return,
    };
    for (pos, arg) in args.iter().enumerate() {
        if !arrives(name, at, pos) {
            continue;
        }
        let message = match named {
            Some(named) if named & (1u64 << pos.min(63)) != 0 => continue,
            Some(_) if tables.handed_on(name, args.len(), pos, |g| g.named) => continue,
            Some(_) => {
                let way_out = tables.or_an_arm(name, args.len(), "a `none` arm", owner);
                format!(
                    "this can be a none and `{name}` has no arm for it — resolve it here{way_out}"
                )
            }
            None if builtin_demand(name, pos).is_none() => continue,
            None => {
                format!("this can be a none and `{name}` does not take one — resolve it here")
            }
        };
        diags.push(Diagnostic::new("exhaustive", message, arg.span()));
    }
}

/// A number, a string or a bool that reaches a group whose arms are written
/// for other values of its kind (#2621). Numbers and strings run on past any
/// list of them, so those arms need one that takes the rest. An argument
/// written out in the call is one value, and is held to the arms by it.
fn unlisted_at(e: &Expr, tables: &AfterInfer, decl: u32, owner: &str, diags: &mut Vec<Diagnostic>) {
    if let Expr::BinOp { op, lhs, rhs, span } = e {
        for (pos, side) in [lhs, rhs].into_iter().enumerate() {
            left_out_at(op, *span, pos, side, tables, decl, diags);
        }
        return;
    }
    let Expr::App { head, args, .. } = e else { return };
    let Expr::Ident(name, at, _) = head.as_ref() else { return };
    for (pos, arg) in args.iter().enumerate() {
        let unlisted = crate::infer::Outcome::Unlisted;
        if !tables.arrivals.contains(&crate::infer::Arrival::new(decl, name, *at, pos, unlisted)) {
            continue;
        }
        let fns = &tables.outcomes.program.fns;
        let written: Vec<&Pattern> = fns
            .iter()
            .filter(|d| d.name == *name && d.params.len() == args.len())
            .map(|d| &d.params[pos])
            .filter(|p| {
                matches!(p, Pattern::IntLit(..) | Pattern::StrLit(..))
                    || matches!(p, Pattern::Nullary(n, _) if n == "true" || n == "false")
            })
            .collect();
        let bools = written.iter().find_map(|p| match p {
            Pattern::Nullary(n, _) => Some(if n == "true" { "false" } else { "true" }),
            _ => None,
        });
        let said = match arg {
            Expr::Int(n, _) => Some(n.to_string()),
            Expr::Str(parts, _) => match parts.as_slice() {
                [] => Some("\"\"".to_string()),
                [TemplatePart::Lit(text)] => Some(format!("\"{text}\"")),
                _ => None,
            },
            _ => None,
        };
        let listed: Vec<String> = written.iter().map(|p| describe_pattern(p)).collect();
        let (what, arm) = match (said, bools) {
            (Some(said), _) if listed.contains(&said) => continue,
            (Some(said), _) => {
                let arms = dedup_join(listed);
                (format!("no arm of `{name}` takes {said} (arms take {arms})"), "an arm for it")
            }
            (None, Some("false")) => {
                (format!("this can be `false` and `{name}` has no arm for it"), "a `false` arm")
            }
            (None, Some(_)) => {
                (format!("this can be `true` and `{name}` has no arm for it"), "a `true` arm")
            }
            (None, None) => {
                let kind = match written.first() {
                    Some(Pattern::StrLit(..)) => "string",
                    _ => "number",
                };
                (
                    format!(
                        "this can be a {kind} no arm of `{name}` takes (arms take {})",
                        dedup_join(listed)
                    ),
                    "an arm for the rest",
                )
            }
        };
        let way_out = tables.or_an_arm(name, args.len(), arm, owner);
        // a value written out has nothing to resolve, only an arm to be given
        let message = match arm {
            "an arm for it" => format!("{what}{}", way_out.replacen(", or", " —", 1)),
            _ => format!("{what} — resolve it here{way_out}"),
        };
        diags.push(Diagnostic::new("exhaustive", message, arg.span()));
    }
}

/// A number, a string or a bool beside a record, which sends an operator to
/// its arms, where none of them takes it (#2628).
fn left_out_at(
    op: &str,
    at: Span,
    pos: usize,
    side: &Expr,
    tables: &AfterInfer,
    decl: u32,
    diags: &mut Vec<Diagnostic>,
) {
    use crate::infer::{ANY_INT, FLOAT, RUN, STR};
    let arrival = crate::infer::Arrival::new(decl, op, at, pos, crate::infer::Outcome::Unlisted);
    if !tables.arrivals.contains(&arrival) {
        return;
    }
    let left = tables.outcomes.untaken.get(&arrival).copied().unwrap_or(0);
    let kinds = [(ANY_INT, "an int"), (FLOAT, "a float"), (STR, "a string")];
    let kind = kinds.iter().find(|(set, _)| left & set != 0).map_or("a bool", |(_, said)| said);
    let fns = tables.outcomes.program.fns.iter();
    let arms = fns.filter(|d| d.name == op && d.params.len() == 2);
    let taken = dedup_join(arms.map(|d| describe_pattern(&d.params[pos])).collect());
    let message = match left & RUN {
        0 => format!("no arm of `{op}` takes {kind} here (arms take {taken})"),
        _ => format!(
            "this can be {kind}, which no arm of `{op}` takes here (arms take {taken}) — \
             resolve it here"
        ),
    };
    diags.push(Diagnostic::new("exhaustive", message, side.span()));
}

/// An operand of a kind its operator never takes, or a pair of kinds no order
/// is defined for (#2629). Every engine stops on one.
fn unfit_at(e: &Expr, tables: &AfterInfer, decl: u32, diags: &mut Vec<Diagnostic>) {
    let Expr::BinOp { op, lhs, rhs, span } = e else { return };
    let unfit = |pos: usize| {
        let arrival =
            crate::infer::Arrival::new(decl, op, *span, pos, crate::infer::Outcome::Unfit);
        tables.arrivals.contains(&arrival).then(|| kind_said(tables.outcomes.untaken[&arrival]))
    };
    let takes = match *op {
        "&" | "|" | "^" => "whole numbers",
        "<" | "<=" | ">" | ">=" => "two numbers or two strings",
        _ => "numbers",
    };
    let (what, at) = match (unfit(0), unfit(1)) {
        (Some(a), Some(b)) if a != b && takes.starts_with("two") => {
            (format!("these are {a} and {b}"), rhs)
        }
        (Some(a), _) => (format!("this is {a}"), lhs),
        (None, Some(b)) => (format!("this is {b}"), rhs),
        (None, None) => return,
    };
    let refused = tables.refused_operand(decl as usize, at);
    diags.extend(refused.into_iter().map(|(file, through, span)| {
        let message = match through {
            None => format!("`{op}` takes {takes}, and {what}"),
            Some(name) => format!("`{name}` hands this to `{op}`, which takes {takes}, and {what}"),
        };
        Diagnostic { file, ..Diagnostic::new("type", message, span) }
    }));
}

/// The kinds in a set, as a reader names them.
fn kind_said(set: crate::infer::Set) -> String {
    use crate::infer::{ANY_INT, BOOL, BYTES, DONE, FLOAT, FN, LIST, MAP, NONE, REC, STR};
    let kinds = [
        (ANY_INT, "an int"),
        (FLOAT, "a float"),
        (STR, "a string"),
        (BOOL, "a bool"),
        (LIST, "a list"),
        (MAP, "a map"),
        (BYTES, "bytes"),
        (FN, "a function"),
        (REC, "a record"),
        (NONE, "a none"),
        (DONE, "`done`"),
    ];
    let held: Vec<&str> =
        kinds.iter().filter(|(kind, _)| set & kind != 0).map(|&(_, said)| said).collect();
    held.join(" or ")
}

/// What a zero divisor answers, handed to something with no arm for it
/// (ruled 2026-12-22). Division answers a `divide_by_zero` where the divisor
/// is zero, and a value that arrives where nothing takes it is a compile
/// error, so this is `none_exhaustive_at` asked of the other outcome a
/// builtin answers. Inference leaves out a division whose divisor it can show
/// is never zero.
fn zero_divisor_at(
    e: &Expr,
    tables: &AfterInfer,
    decl: u32,
    owner: &str,
    diags: &mut Vec<Diagnostic>,
) {
    let arrives = |called: &str, at: Span, pos: usize| {
        let zero = crate::infer::Outcome::ZeroDivisor;
        tables.arrivals.contains(&crate::infer::Arrival::new(decl, called, at, pos, zero))
    };
    let what = "this can be a `divide_by_zero`";
    let mut refuse =
        |message: String, at: Span| diags.push(Diagnostic::new("exhaustive", message, at));
    match e {
        Expr::BinOp { op, lhs, rhs, span } if !matches!(*op, "==" | "!=") => {
            let taken = tables.groups.get(&(*op, 2)).map_or(0, |g| g.zero);
            for (pos, side) in [lhs, rhs].into_iter().enumerate() {
                if arrives(op, *span, pos) && taken & (1u64 << pos) == 0 {
                    refuse(
                        format!("{what} and `{op}` does not take one — resolve it here"),
                        side.span(),
                    );
                }
            }
        }
        Expr::Field { base, name, span } if arrives(name, *span, 0) => {
            refuse(format!("{what}, which has no field `{name}` — resolve it here"), base.span())
        }
        Expr::Index { base, span, .. } if arrives(crate::infer::INDEXED, *span, 0) => {
            refuse(format!("{what}, which has nothing to index — resolve it here"), base.span())
        }
        Expr::App { head, args, .. } => {
            let Expr::Ident(name, at, _) = head.as_ref() else { return };
            let group = tables.groups.get(&(name.as_str(), args.len())).map(|g| g.zero);
            for (pos, arg) in args.iter().enumerate().filter(|(pos, _)| arrives(name, *at, *pos)) {
                let message = match (crate::ast::getter_field(name), group) {
                    (Some(field), _) => {
                        format!("{what}, which has no field `{field}` — resolve it here")
                    }
                    (None, Some(taken)) if taken & (1u64 << pos.min(63)) != 0 => continue,
                    (None, Some(_)) if tables.handed_on(name, args.len(), pos, |g| g.zero) => {
                        continue
                    }
                    (None, Some(_)) => format!(
                        "{what} and `{name}` has no arm for it — resolve it here{}",
                        tables.or_an_arm(name, args.len(), "a `divide_by_zero` arm", owner)
                    ),
                    // It is a string too, so a builtin that takes one takes it.
                    (None, None) if !crate::check::BUILTINS.contains(&name.as_str()) => continue,
                    (None, None) => match builtin_demand(name, pos) {
                        Some(takes) if takes & crate::infer::STR == 0 => {
                            format!("{what} and `{name}` does not take one — resolve it here")
                        }
                        _ => continue,
                    },
                };
                refuse(message, arg.span());
            }
        }
        _ => {}
    }
}

/// What `outcome_at` reads: the types nothing takes at each arrival.
struct Outcomes<'r> {
    untaken: &'r crate::hash::Map<crate::infer::Arrival, crate::infer::Set>,
    named: &'r [u32],
    program: &'r Program,
}

impl Outcomes<'_> {
    /// The names of the outcomes nothing takes there.
    fn untaken(&self, at: crate::infer::Arrival) -> Vec<&str> {
        let left = self.untaken.get(&at).filter(|left| *left & crate::infer::RUN == 0);
        let Some(left) = left else { return Vec::new() };
        (self.named.iter().enumerate())
            .filter(|(bit, _)| left >> (crate::infer::NAMED_FROM + *bit as u32) & 1 == 1)
            .map(|(_, &ty)| self.program.types[ty as usize].name.as_str())
            .collect()
    }

    /// Whether `ty` is one of std/list's lazy sequences: `list/next` walks it.
    fn lazy(&self, ty: &str) -> bool {
        self.program.fns.iter().any(|f| {
            f.name == "list/next"
                && matches!(f.params.as_slice(), [Pattern::Ctor { ty: of, .. }] if of == ty)
        })
    }
}

/// What a line of a body is told when its answer can be one of the outcomes
/// `what` names.
fn unread(what: &str) -> String {
    format!(
        "this can answer a {what}, and nothing reads a line's answer — hand it on with `.>` \
         to a function with an arm for it"
    )
}

/// An outcome of the program's own handed to something with no arm for it: a
/// type some declaration answers beside another kind of value, as
/// `os/read_file` answers a string or a `file_not_found`. The same question
/// as the two above. A bare name does take one, so a declaration that only
/// stores a value or hands it on is not asked for an arm; one that computes
/// on it is (`outcomes::Refusals`).
fn outcome_at(
    e: &Expr,
    tables: &AfterInfer,
    decl: u32,
    owner: &str,
    mark: usize,
    diags: &mut Vec<Diagnostic>,
) {
    let untaken = |called: &str, at: Span, pos: usize| tables.untaken(decl, called, at, pos);
    // A value another question already refused is reported once, by the one
    // that knows more about it: a lazy sequence is told how to become a list.
    let mut refuse = |message: String, at: Span| {
        if !diags[mark..].iter().any(|d| d.span == at) {
            diags.push(Diagnostic::new("exhaustive", message, at));
        }
    };
    let this = |e: &Expr, what: &str| match tables.told(decl as usize, e) {
        Some(told) => format!("this is `{told}`"),
        None => format!("this can be a {what}"),
    };
    match e {
        Expr::BinOp { op, lhs, rhs, span } => {
            for (pos, side) in [lhs, rhs].into_iter().enumerate() {
                if let Some((what, _, way_out)) = untaken(op, *span, pos) {
                    let this = this(side, &what);
                    refuse(format!("{this} and `{op}` does not take one — {way_out}"), side.span());
                }
            }
        }
        Expr::Field { base, name, span } => {
            if let Some((what, _, way_out)) = untaken(name, *span, 0) {
                let this = this(base, &what);
                refuse(format!("{this}, which has no field `{name}` — {way_out}"), base.span());
            }
        }
        Expr::Index { base, span, .. } => {
            if let Some((what, _, way_out)) = untaken(crate::infer::INDEXED, *span, 0) {
                let this = this(base, &what);
                refuse(format!("{this}, which has nothing to index — {way_out}"), base.span());
            }
        }
        Expr::Join { lhs, rhs, .. } => {
            for line in [lhs, rhs] {
                if let Some((what, ..)) = untaken(crate::infer::DROPPED, line.span(), 0) {
                    refuse(unread(&what), line.span());
                }
            }
        }
        Expr::App { head, args, .. } => {
            if let Expr::Lambda { params, .. } = head.as_ref() {
                if let [(_, at)] = params.as_slice() {
                    if let Some((what, ..)) = untaken(crate::infer::DROPPED, *at, 0) {
                        refuse(
                            format!(
                                "this can be a {what}, and `_` drops it — hand it to a \
                                 function with an arm for it"
                            ),
                            *at,
                        );
                    }
                }
            }
            let Expr::Ident(name, at, _) = head.as_ref() else { return };
            for (pos, arg) in args.iter().enumerate() {
                let Some((what, many, way_out)) = untaken(name, *at, pos) else { continue };
                let this = this(arg, &what);
                let message = if let Some(field) = crate::ast::getter_field(name) {
                    format!("{this}, which has no field `{field}` — {way_out}")
                } else if tables.groups.contains_key(&(name.as_str(), args.len())) {
                    let arm = match many {
                        1 => format!("a `_:{}` arm", what.trim_matches('`')),
                        _ => "an arm for each".to_string(),
                    };
                    format!(
                        "{this} and `{name}` has no arm for it — {way_out}{}",
                        tables.or_an_arm(name, args.len(), &arm, owner)
                    )
                } else {
                    format!("{this} and `{name}` does not take one — {way_out}")
                };
                refuse(message, arg.span());
            }
        }
        _ => {}
    }
}

/// The three questions inference makes answerable, asked on ONE descent.
///
/// Each used to walk the whole program for itself, over the same declarations,
/// the same statements and the same nodes, in the same order. The answers go
/// into four vectors rather than one because this route hands diagnostics
/// back in push order and the checks pushed from either side of the fused
/// walk's rotation; the caller splices each where its own check used to push.
fn check_after_infer<'p>(
    program: &'p Program,
    inference: &crate::infer::Inference,
    returns: &HashMap<(&str, usize), crate::infer::Set>,
    aliases: &HashMap<(&str, usize), &str>,
    effect_diags: &mut Vec<Diagnostic>,
    box_diags: &mut Vec<Diagnostic>,
    none_diags: &mut Vec<Diagnostic>,
) {
    use crate::infer::{Set, DESC, THUNK, TOP};
    // ONE MAP. Every fact below is about a group, keyed by its name and
    // arity, so they are gathered in one pass and a call site reads them all
    // with one hash of the name (see `Group`). The member list threads each
    // group's arms, the last in the map and the rest through `next`, for the
    // tail read below.
    let mut groups: Groups =
        crate::hash::Map::with_capacity_and_hasher(program.fns.len(), Default::default());
    let mut next: Vec<u32> = vec![u32::MAX; program.fns.len()];
    let zeros = inference.arrivals.iter().any(|a| a.outcome == crate::infer::Outcome::ZeroDivisor);
    for (i, d) in program.fns.iter().enumerate() {
        let key = (d.name.as_str(), d.params.len());
        let group = groups.entry(key).or_insert(Group {
            returns: 0,
            last: u32::MAX,
            binds: 0,
            named: 0,
            zero: 0,
            restricted: u64::MAX,
            thrown: u64::MAX,
        });
        group.returns |= inference.returns[i];
        next[i] = group.last;
        group.last = i as u32;
        let mut bare = 0u64;
        let mut wild = 0u64;
        for (pos, param) in d.params.iter().enumerate().take(64) {
            let bit = 1u64 << pos;
            // a bare binder takes a box, and so does an arm that names the
            // effect type: `e:<int>effect` says it holds the channel
            let anything = match param {
                Pattern::Var(..) | Pattern::Wildcard(..) => true,
                Pattern::Annotated { ty, .. } => crate::ast::is_effect_type(ty),
                _ => false,
            };
            if anything {
                group.binds |= bit;
            }
            // Only an arm that NAMES a none handles one. A wildcard binds a
            // none the same way a bare name does, and the ruling's own
            // fixture is a bare name: `fn describe price` runs for a none
            // and prints `<none> yen`, which is the program the check
            // exists to refuse. Counting either as an arm would leave the
            // rule with nothing to say.
            let names_none = match param {
                Pattern::Nullary(n, _) => n == "none",
                Pattern::Annotated { ty, .. } => ty == "none",
                _ => false,
            };
            if names_none {
                group.named |= bit;
            }
            if zeros && takes_a_zero_divisor(param, program) {
                group.zero |= bit;
            }
            if matches!(param, Pattern::Var(..) | Pattern::Wildcard(..) | Pattern::Keyed { .. }) {
                bare |= bit;
            }
            if matches!(param, Pattern::Wildcard(_)) {
                wild |= bit;
            }
        }
        // A position past the width reads as bound bare and named a none by
        // some arm, and thrown away by none, which refuses less.
        if d.params.len() > 64 {
            bare |= 1u64 << 63;
            group.named |= 1u64 << 63;
            group.zero |= 1u64 << 63;
        }
        group.restricted &= !bare;
        group.thrown &= wild & !(1u64 << 63);
    }
    let outcomes = Outcomes { untaken: &inference.untaken, named: &inference.named, program };
    let tables = AfterInfer {
        groups: &groups,
        returns,
        arrivals: &inference.arrivals,
        outcomes,
        told: &inference.told,
    };
    let values = TOP & !THUNK & !DESC;
    let boxed = |s: Set| s & DESC != 0 && s & values == 0;
    // WHETHER ANY NAME IN THE PROGRAM COULD ANSWER A BOX. When none could, a
    // name and a call can never be one, so the two arms below that ask the
    // table answer no without asking -- and the binder set those arms consult
    // is never read, so it is never built either. What is left is the chain,
    // which the expression says on its own. A program that never names an
    // effect pays a walk instead of a walk plus a set.
    //
    // The test is the DESCRIPTION BIT, not `boxed`. A wrapper like
    // `os/read_file` carries its callback's answer beside that bit, so its set
    // is not `boxed` and the tail walk below is what decides it; gating that
    // walk on `boxed` would hide every such group behind the short circuit.
    // Asking for the bit alone admits a superset of what `boxed` admits, so no
    // refusal is lost, and a program with no io at all still pays nothing.
    let any_boxed = groups.values().any(|g| g.returns & DESC != 0);
    // a name the declaration binds itself — a parameter, a binding, a
    // lambda's parameter — is that binding, whatever declaration shares
    // its spelling; `fn either ... args` reads its own list, not `os/args`
    fn yields_box(
        e: &Expr,
        boxed_group: &dyn Fn(&str, usize) -> bool,
        shadows: &dyn Fn(&str) -> bool,
        any_boxed: bool,
        held: Option<&dyn Fn(&str) -> bool>,
    ) -> bool {
        match e {
            // a `.>` step answers the chain its subject opened
            Expr::App { args, piped: true, .. } => {
                args.first().is_some_and(|a| yields_box(a, boxed_group, shadows, any_boxed, held))
            }
            // THE TABLE ANSWERS BEFORE THE BINDER SET DOES, and both are a hash
            // of the same name. A name the table does not hold, or holds as
            // something other than a box, is not a box whoever bound it — so
            // the shadowing question is asked only of the few names that come
            // back boxed. Asking the binder set first paid its hash on every
            // name in every expression to short-circuit the locals, and the
            // locals are the common case only in the arms this pass walks past.
            // the box built by hand answers one whatever else the program
            // holds, so it is asked before the short circuit below, and so
            // does `print`: it is the one effect a program names without an
            // import, so no group's set need carry the bit that opens the
            // short circuit, and `is_effect_builtin` does not list it
            Expr::App { head, args, piped: false, .. }
                if args.len() == 1
                    && matches!(head.as_ref(), Expr::Ident(name, _, _)
                        if name == "effect" || name == "print") =>
            {
                matches!(head.as_ref(), Expr::Ident(name, _, _) if !shadows(name.as_str()))
            }
            Expr::App { head, args, piped: false, .. } if any_boxed => match head.as_ref() {
                // both branches of an `if` answering a box makes the `if` one
                Expr::Ident(name, _, _) if name == "if" && args.len() == 3 => {
                    yields_box(&args[1], boxed_group, shadows, any_boxed, held)
                        && yields_box(&args[2], boxed_group, shadows, any_boxed, held)
                }
                Expr::Ident(name, _, _) => {
                    boxed_group(name.as_str(), args.len()) && !shadows(name.as_str())
                }
                _ => false,
            },
            // a parameter some call hands a box holds one here (ruled
            // 2026-09-30); `held` is `None` everywhere but the pass that
            // reads the declarations those calls reach
            Expr::Ident(name, _, _) if held.is_some_and(|h| h(name.as_str())) => true,
            Expr::Ident(name, _, _) if any_boxed => {
                boxed_group(name.as_str(), 0) && !shadows(name.as_str())
            }
            Expr::Join { .. } => true,
            _ => false,
        }
    }
    // A group answers a box when its set says so, or when every arm ENDS in
    // one. The set alone misses the shape most of std/os takes: `os/read_file`
    // is `builtin_read_file path .> (r -> found path r)`, and a pipe's set
    // carries the callback's answer beside the description bit, because the
    // yield rides in the set — so `length (os/read_file p)` read as a value
    // and died at run time with `chars takes a string`. The tail can tell: a
    // `.>` over a box, a join, an effect builtin, or a call of a group
    // that answers one, followed through the callee's own tail, so a wrapper
    // of a wrapper is seen. Every arm must agree, which the one-shape rule at
    // dispatch already asks of them. A group still being decided — a tail
    // that calls back into its own group — answers no, which refuses nothing.
    //
    // Whether the tail's head is a name the arm binds is asked of the arm
    // itself rather than of a set built per arm: a tail asks it once or
    // twice, and a set for every declaration is an allocation apiece.
    struct Tails<'a> {
        program: &'a Program,
        returns: &'a Groups<'a>,
        next: &'a [u32],
        boxed: &'a dyn Fn(Set) -> bool,
        state: Vec<std::cell::Cell<u8>>,
    }
    const UNKNOWN: u8 = 0;
    const DECIDING: u8 = 1;
    const NO: u8 = 2;
    const YES: u8 = 3;
    impl Tails<'_> {
        fn group(&self, name: &str, arity: usize) -> bool {
            let Some(&Group { returns: set, last: head, .. }) = self.returns.get(&(name, arity))
            else {
                return crate::infer::is_effect_builtin(name);
            };
            if (self.boxed)(set) {
                return true;
            }
            // the state lives on the group's first member
            let cell = &self.state[head as usize];
            match cell.get() {
                YES => return true,
                NO | DECIDING => return false,
                _ => cell.set(DECIDING),
            }
            let mut i = head;
            let mut all = true;
            while i != u32::MAX && all {
                let decl = &self.program.fns[i as usize];
                all = match decl.body.last() {
                    Some(Stmt::Expr(tail)) => yields_box(
                        tail,
                        &|n, a| self.group(n, a),
                        &|n| binds_name(decl, n),
                        true,
                        None,
                    ),
                    _ => false,
                };
                i = self.next[i as usize];
            }
            cell.set(if all { YES } else { NO });
            all
        }
    }
    /// Every place `param` is handed to something that takes a value: an
    /// operator, an index, a field read, an `if`'s condition or a builtin that
    /// reads its argument. A lambda inside that binds the same name hides it.
    fn read_as_value(
        e: &Expr,
        param: &str,
        reads_value: &dyn Fn(&str) -> bool,
        found: &mut dyn FnMut(&str, Span),
    ) {
        let is_param = |x: &Expr| matches!(x, Expr::Ident(n, _, _) if n == param);
        match e {
            Expr::Lambda { params, .. } if params.iter().any(|(n, _)| n == param) => return,
            Expr::BinOp { op, lhs, rhs, .. } => {
                for side in [lhs, rhs] {
                    if is_param(side) {
                        found(&format!("`{op}`"), side.span());
                    }
                }
            }
            Expr::Index { base, index, .. } => {
                for part in [base, index] {
                    if is_param(part) {
                        found("an index", part.span());
                    }
                }
            }
            Expr::Field { base, name, .. } if is_param(base) => {
                found(&format!("`.{name}`"), base.span());
            }
            Expr::App { head, args, piped: false, .. } => {
                if let Expr::Ident(name, _, _) = head.as_ref() {
                    let reading = name == "if" || reads_value(name.as_str());
                    let args = if name == "if" { &args[..args.len().min(1)] } else { &args[..] };
                    for arg in args.iter().filter(|a| reading && is_param(a)) {
                        found(&format!("`{name}`"), arg.span());
                    }
                }
            }
            _ => {}
        }
        crate::for_each_child(e, |c| read_as_value(c, param, reads_value, found));
    }
    fn binds_name(decl: &FnDecl, name: &str) -> bool {
        fn lambda_binds(e: &Expr, name: &str) -> bool {
            if let Expr::Lambda { params, .. } = e {
                if params.iter().any(|(n, _)| n == name) {
                    return true;
                }
            }
            let mut hit = false;
            crate::for_each_child(e, |c| {
                if !hit {
                    hit = lambda_binds(c, name);
                }
            });
            hit
        }
        let mut hit = false;
        for param in &decl.params {
            for_each_param_name(param, &mut |n| hit |= n == name);
        }
        hit || decl.body.iter().any(|stmt| match stmt {
            Stmt::Bind { pattern, expr } => {
                let mut bound = false;
                for_each_param_name(pattern, &mut |n| bound |= n == name);
                bound || lambda_binds(expr, name)
            }
            Stmt::Expr(expr) => lambda_binds(expr, name),
        })
    }
    let tails = Tails {
        program,
        returns: &groups,
        next: &next,
        boxed: &boxed,
        state: vec![std::cell::Cell::new(UNKNOWN); program.fns.len()],
    };
    let boxed_group = |name: &str, arity: usize| tails.group(name, arity);
    // the builtins that read a value. The words take the box; `print` and an
    // interpolation render it; `is_desc` asks about it; `push` and `put`
    // store it, which is holding.
    // A std wrapper calls its builtin under the `builtin_` prefix, and a box a
    // program hands the wrapper reaches the builtin under that spelling.
    let reads_value = |name: &str| {
        let name = name.strip_prefix("builtin_").unwrap_or(name);
        BUILTINS.contains(&name)
            && !matches!(name, "bind" | "print" | "is_desc" | "push" | "put" | "effect")
    };
    let refuse = |diags: &mut Vec<Diagnostic>, who: &str, at: Span| {
        diags.push(Diagnostic::new(
            "effect",
            format!(
                "this is an effect — a box the words open — and {who} takes a value; \
                 open it with `.>`"
            ),
            at,
        ));
    };
    // THE BINDER SET IS BUILT ON FIRST ASK, and most declarations never ask.
    // It is a second full traversal of the body -- `bound_in_expr` walks every
    // expression to find the names lambdas and bindings introduce -- and its
    // only reader is the shadowing test, which now sits behind the returns
    // table and so runs for the few names the table holds as a box. Filling on
    // the first of those asks answers it with the same set the eager build
    // would have handed over, because the fill happens before the answer; a
    // declaration that never names a box pays one walk over its body instead
    // of two.
    struct Binders<'b> {
        loaded: usize,
        set: HashSet<&'b str>,
    }
    let binders: std::cell::RefCell<Binders<'p>> =
        std::cell::RefCell::new(Binders { loaded: usize::MAX, set: HashSet::default() });
    let shadows = |i: usize, name: &str| -> bool {
        let mut b = binders.borrow_mut();
        if b.loaded != i {
            let decl = &program.fns[i];
            let set = &mut b.set;
            set.clear();
            for param in &decl.params {
                for_each_param_name(param, &mut |n| {
                    set.insert(n);
                });
            }
            for stmt in &decl.body {
                bound_in_stmt(stmt, set);
            }
            b.loaded = i;
        }
        b.set.contains(name)
    };
    // Whether a standard-library group reads the parameter at `pos` as a
    // value. A box a program hands `text/utf8` reaches `builtin_utf8` inside
    // std, and the refusal belongs at the program's call rather than in the
    // library's body, where the reader cannot change anything.
    let std_reads = |head: u32, pos: usize| -> bool {
        let mut j = head;
        let mut reads = false;
        while j != u32::MAX && !reads {
            let decl = &program.fns[j as usize];
            if !decl.file.starts_with("std/") {
                return false;
            }
            // an arm that names an effect at this position is where a box goes
            if let Some(Pattern::Annotated { ty, .. }) = decl.params.get(pos) {
                if crate::ast::is_effect_type(ty) {
                    return false;
                }
            }
            if let Some(Pattern::Var(param, _)) = decl.params.get(pos) {
                for stmt in &decl.body {
                    let (Stmt::Bind { expr, .. } | Stmt::Expr(expr)) = stmt;
                    read_as_value(expr, param, &reads_value, &mut |_, _| reads = true);
                }
            }
            j = next[j as usize];
        }
        reads
    };
    // A parameter some call hands a box: the name, and the call where the box
    // first went into a parameter, as the declaration making it and the group
    // it called. A box handed on from one parameter to the next keeps the
    // first call, since that is where it can be opened.
    type Held<'a> = (&'a str, &'a str, &'a str);
    type Handed<'a> = (u32, usize, Option<(&'a str, &'a str)>);
    let site = |e: &Expr,
                shadow: &dyn Fn(&str) -> bool,
                held: &[Held<'p>],
                handed: &mut Vec<Handed<'p>>,
                diags: &mut Vec<Diagnostic>| {
        let holds = |n: &str| held.iter().any(|h| h.0 == n);
        let holds: Option<&dyn Fn(&str) -> bool> = (!held.is_empty()).then_some(&holds);
        let is_box = |e: &Expr| yields_box(e, &boxed_group, shadow, any_boxed, holds);
        let say = |diags: &mut Vec<Diagnostic>, who: &str, at: &Expr| {
            let from = match at {
                Expr::Ident(n, _, _) => held.iter().find(|h| h.0 == n.as_str()),
                _ => None,
            };
            let Some((name, caller, callee)) = from else {
                return refuse(diags, who, at.span());
            };
            diags.push(Diagnostic::new(
                "effect",
                format!(
                    "`{name}` holds an effect — `{caller}` hands `{callee}` one — and \
                     {who} takes a value; open it with `.>` where `{caller}` calls `{callee}`"
                ),
                at.span(),
            ));
        };
        match e {
            Expr::BinOp { op, lhs, rhs, .. } => {
                for side in [lhs, rhs] {
                    if is_box(side) {
                        say(diags, &format!("`{op}`"), side);
                    }
                }
            }
            Expr::Index { base, index, .. } => {
                if is_box(base) {
                    say(diags, "an index", base);
                }
                if is_box(index) {
                    say(diags, "an index", index);
                }
            }
            Expr::Field { base, name, .. } => {
                if is_box(base) {
                    say(diags, &format!("`.{name}`"), base);
                }
            }
            // `box . (n -> n - 1)` is the lambda applied to the box, and the
            // dot opens nothing, so `n` IS the box. The operand the checker
            // would refuse is a parameter rather than a call, which the test
            // above cannot see, so the lambda's body is read for the places
            // that parameter meets something that takes a value.
            Expr::App { head, args, piped: false, .. }
                if matches!(head.as_ref(), Expr::Lambda { .. }) =>
            {
                let Expr::Lambda { params, body, .. } = head.as_ref() else { return };
                for ((param, _), arg) in params.iter().zip(args) {
                    if param != "_" && is_box(arg) {
                        read_as_value(body, param, &reads_value, &mut |who, at| {
                            refuse(diags, who, at)
                        });
                    }
                }
            }
            Expr::App { head, args, piped: false, .. } => {
                let Expr::Ident(name, _, _) = head.as_ref() else { return };
                if name == "if" {
                    if let Some(cond) = args.first() {
                        if is_box(cond) {
                            say(diags, "`if`", cond);
                        }
                    }
                    return;
                }
                // NOTHING TO SAY UNLESS AN ARGUMENT IS A BOX, and asking that is a
                // match on the argument where asking the table is a hash of the
                // callee's name. A call whose arguments are literals, arithmetic
                // or field reads answers no on the match alone, so the table is
                // consulted only where a refusal is actually in question. The
                // second walk over the arguments below costs a few compares on
                // the sites that reach it, which are the rare ones.
                if !args.iter().any(&is_box) {
                    return;
                }
                // A name the declaration binds is a parameter or a local: the
                // call reaches whatever was handed in, which no group says. In a
                // module the importer's own functions sit in the table under
                // bare names, so the lookup below would find one of them for an
                // imported module's parameter (kanso#2553).
                if shadow(name.as_str()) {
                    return;
                }
                // one lookup for the whole call: whether the name is a group,
                // and which of its positions bind anything
                let found = groups.get(&(name.as_str(), args.len())).copied();
                if found.is_none() && !reads_value(name.as_str()) {
                    return;
                }
                let binds = found.map_or(0, |g| g.binds);
                for (pos, arg) in args.iter().enumerate() {
                    if !is_box(arg) {
                        continue;
                    }
                    if let Some(Group { last: head, .. }) = found {
                        if pos >= 64 {
                            continue;
                        }
                        if binds & (1u64 << pos) != 0 && std_reads(head, pos) {
                            say(diags, &format!("`{name}`"), arg);
                            continue;
                        }
                        if binds & (1u64 << pos) != 0 {
                            let first = match arg {
                                Expr::Ident(n, _, _) => held.iter().find(|h| h.0 == n.as_str()),
                                _ => None,
                            };
                            handed.push((head, pos, first.map(|h| (h.1, h.2))));
                            continue;
                        }
                    }
                    say(diags, &format!("`{name}`"), arg);
                }
            }
            _ => {}
        }
    };

    // One worklist for the whole program rather than one per statement, which
    // keeps the capacity a long declaration earned instead of doubling up from
    // nothing at the next one. The `clear` is what makes that safe: the loop
    // below happens to drain the stack every time, but nothing tests that it
    // does — a mutation that leaves items behind keeps the whole error corpus
    // green — so the reuse does not rest on it.
    let mut stack: Vec<&Expr> = Vec::new();
    // Asked once: a name read as a value can raise only if some constant does.
    // every group position a box was let into, with the declaration whose call
    // let it in, for the pass after this walk
    let mut handed: Vec<(Handed<'p>, u32)> = Vec::new();
    let mut handed_here: Vec<Handed<'p>> = Vec::new();
    let arms_of = ArmsOf { program, next: &next, types: Default::default() };
    // Most declarations are never handed a none, and those are asked nothing.
    let mut missing = vec![false; program.fns.len()];
    for arrival in &inference.arrivals {
        missing[arrival.decl as usize] = true;
    }
    for (i, decl) in program.fns.iter().enumerate() {
        // The box question's shadowing test is asked of THIS declaration, and
        // the set behind it is filled on the first ask — so the closure has to
        // be rebuilt per declaration even though nothing else here is.
        let shadow = |n: &str| shadows(i, n);
        let marks = (effect_diags.len(), box_diags.len(), none_diags.len());
        for stmt in &decl.body {
            let e = match stmt {
                Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expr,
            };
            stack.clear();
            stack.push(e);
            while let Some(cur) = stack.pop() {
                effect_discarded_at(cur, &tables, effect_diags);
                if missing[i] {
                    none_exhaustive_at(cur, &tables, i as u32, &decl.file, none_diags);
                }
                lazy_where_a_list_goes(cur, aliases, returns, &shadow, none_diags);
                string_where_a_list_goes(cur, aliases, returns, &shadow, none_diags);
                list_where_a_map_goes(cur, aliases, returns, &shadow, decl, none_diags);
                answered_argument_at(cur, &tables, &arms_of, &shadow, none_diags);
                if missing[i] {
                    outcome_at(cur, &tables, i as u32, &decl.file, marks.2, none_diags);
                }
                site(cur, &shadow, &[], &mut handed_here, box_diags);
                crate::for_each_child(cur, |c| stack.push(c));
            }
        }
        // A program of one line has no join to ask about it.
        let only = decl.body.last().filter(|_| missing[i] && decl.name == crate::ast::ENTRY);
        if let Some(Stmt::Expr(line)) = only.filter(|s| !matches!(s, Stmt::Expr(Expr::Join { .. })))
        {
            if let Some((what, ..)) =
                tables.untaken(i as u32, crate::infer::DROPPED, line.span(), 0)
            {
                none_diags.push(Diagnostic::new("exhaustive", unread(&what), line.span()));
            }
        }
        handed.extend(handed_here.drain(..).map(|h| (h, i as u32)));
        // All three are about this declaration's statements, and in a module
        // the program holds every file's, so each is placed in its file.
        place_in(&mut effect_diags[marks.0..], &decl.file);
        place_in(&mut box_diags[marks.1..], &decl.file);
        // The walk takes a statement's last piece first, and a reader fixes
        // a line from its start.
        none_diags[marks.2..].sort_by_key(|d| (d.span.line, d.span.col));
        place_in(&mut none_diags[marks.2..], &decl.file);
    }
    if handed.is_empty() {
        return;
    }

    // A BOX HANDED TO A PARAMETER IS A BOX INSIDE THE BODY (ruled 2026-09-30).
    // The walk above lets a box through wherever the callee's group binds that
    // position, and a bare binder may hold one: a description reaching a
    // dispatch lands on the bare arm, and `held e` hands its box back. What
    // it cannot see is the body. Every arm that NAMES the position now holds a
    // box under that name, so the body is read again with the name counted as
    // one, and a box it hands on to a further group is followed the same way.
    // Names are only ever added and there are finitely many, so the reading
    // stops. A name the body binds again, in a binding or a lambda, is left
    // out: the check under-refuses where it cannot tell which one is meant.
    let mut held: crate::hash::Map<u32, Vec<Held<'p>>> = crate::hash::Map::default();
    let mut reread: Vec<u32> = Vec::new();
    let mut rebound: HashSet<&str> = HashSet::default();
    let read = |j: u32,
                names: &[Held<'p>],
                stack: &mut Vec<&'p Expr>,
                handed: &mut Vec<Handed<'p>>,
                diags: &mut Vec<Diagnostic>| {
        let shadow = |n: &str| shadows(j as usize, n);
        for stmt in &program.fns[j as usize].body {
            let e = match stmt {
                Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expr,
            };
            stack.clear();
            stack.push(e);
            while let Some(cur) = stack.pop() {
                site(cur, &shadow, names, handed, diags);
                crate::for_each_child(cur, |c| stack.push(c));
            }
        }
    };
    let mut scratch: Vec<Diagnostic> = Vec::new();
    while !handed.is_empty() {
        for ((head, pos, first), caller) in handed.drain(..) {
            let (from, to) = first.unwrap_or((
                program.fns[caller as usize].name.as_str(),
                program.fns[head as usize].name.as_str(),
            ));
            let mut j = head;
            while j != u32::MAX {
                let decl = &program.fns[j as usize];
                let name = match decl.params.get(pos) {
                    Some(Pattern::Var(n, _)) => Some(n.as_str()),
                    Some(Pattern::Annotated { name, ty, .. }) if crate::ast::is_effect_type(ty) => {
                        Some(name.as_str())
                    }
                    _ => None,
                };
                if let Some(name) = name.filter(|n| *n != "_") {
                    rebound.clear();
                    for stmt in &decl.body {
                        bound_in_stmt(stmt, &mut rebound);
                    }
                    let names = held.entry(j).or_default();
                    if !rebound.contains(name) && !names.iter().any(|h| h.0 == name) {
                        names.push((name, from, to));
                        reread.push(j);
                    }
                }
                j = next[j as usize];
            }
        }
        reread.sort_unstable();
        reread.dedup();
        for j in reread.drain(..) {
            let names = held[&j].clone();
            read(j, &names, &mut stack, &mut handed_here, &mut scratch);
            handed.extend(handed_here.drain(..).map(|h| (h, j)));
        }
        scratch.clear();
    }
    // What the second reading says that the first did not is the refusal of a
    // held name, so only a refusal at a span the first reading left alone is
    // kept; everything else there was already said above.
    let mut order: Vec<u32> = held.iter().filter(|(_, n)| !n.is_empty()).map(|(j, _)| *j).collect();
    order.sort_unstable();
    for j in order {
        let mut before: Vec<Diagnostic> = Vec::new();
        read(j, &[], &mut stack, &mut handed_here, &mut before);
        read(j, &held[&j], &mut stack, &mut handed_here, &mut scratch);
        handed_here.clear();
        let mark = box_diags.len();
        box_diags.extend(scratch.drain(..).filter(|d| !before.iter().any(|b| b.span == d.span)));
        place_in(&mut box_diags[mark..], &program.fns[j as usize].file);
    }
}
