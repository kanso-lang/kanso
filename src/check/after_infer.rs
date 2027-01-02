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
    /// Concrete callback callees behind higher-order `Outcome::Unfit` arrivals.
    unfit_callees: &'r crate::hash::Map<crate::infer::Arrival, crate::infer::UnfitCallee>,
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

    /// The kind of a value noted as one that `called` never takes there.
    fn unfit(&self, decl: u32, called: &str, at: Span, pos: usize) -> Option<crate::infer::Set> {
        let unfit = crate::infer::Outcome::Unfit;
        let arrival = crate::infer::Arrival::new(decl, called, at, pos, unfit);
        self.arrivals.contains(&arrival).then(|| self.outcomes.untaken[&arrival])
    }

    /// Whether a value is refused where it is written or not at all: it is a
    /// parameter, which each call answers for, or it stands in a library,
    /// whose lines a reader cannot change (ruled on #2099).
    fn left_to_the_calls(&self, decl: u32, e: &Expr) -> bool {
        let owner = &self.outcomes.program.fns[decl as usize];
        crate::library::is_library_file(&owner.file)
            || (matches!(e, Expr::Ident(..)) && param_written_at(owner, e.span()).is_some())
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

/// The parameter a declaration reads at `span`, where what is written there is
/// a bare parameter's name that nothing in the body binds again.
fn param_written_at(decl: &FnDecl, span: Span) -> Option<usize> {
    let mut stack: Vec<&Expr> = decl.body.iter().map(|stmt| stmt.expr()).collect();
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
    /// positions at which some arm names a none
    named: u64,
    /// positions at which some arm takes what a zero divisor answers
    zero: u64,
    /// positions at which no arm binds bare, for `answered_argument_at`
    restricted: u64,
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
/// is defined for (#2629), and an argument of a kind a call never takes. Every
/// engine stops on one.
///
/// Nothing is said of a parameter where the body reads it. What it holds is
/// joined over the calls, and the arm that reads it may be one that no such
/// call reaches, so it is each call that is held to what the body does.
fn unfit_at(e: &Expr, tables: &AfterInfer, decl: u32, diags: &mut Vec<Diagnostic>) {
    if let Expr::App { head, args, .. } = e {
        match head.as_ref() {
            Expr::Ident(name, at, _) => {
                unfit_arguments(name, *at, args, tables, decl, diags);
            }
            Expr::Field { name, span, .. } => {
                unfit_arguments(name, *span, args, tables, decl, diags);
            }
            Expr::App { head: inner, args: iargs, piped: false, .. } if iargs.len() == 1 => {
                if let Expr::Ident(g, at, _) = inner.as_ref() {
                    if let Some(field) = crate::ast::getter_field(g) {
                        unfit_arguments(field, *at, args, tables, decl, diags);
                    }
                }
            }
            _ => {}
        }
        return;
    }
    let Expr::BinOp { op, lhs, rhs, span } = e else { return };
    let unfit = |pos: usize| tables.unfit(decl, op, *span, pos).map(kind_said);
    let (what, at) = match (unfit(0), unfit(1)) {
        (Some(a), Some(b)) if a != b && crate::owed::orders(op) => {
            (format!("these are {a} and {b}"), rhs)
        }
        (Some(a), _) => (format!("this is {a}"), lhs),
        (None, Some(b)) => (format!("this is {b}"), rhs),
        (None, None) => return,
    };
    if tables.left_to_the_calls(decl, at) {
        return;
    }
    let message = format!("`{op}` takes {}, and {what}", operands_said(op));
    diags.push(Diagnostic::new("type", message, at.span()));
}

/// What an operator takes, as a reader says it.
fn operands_said(op: &str) -> &'static str {
    match op {
        "&" | "|" | "^" => "whole numbers",
        _ if crate::owed::orders(op) => "two numbers or two strings",
        _ => "numbers",
    }
}

/// An argument of a kind a builtin never takes (#2631), or one that stops the
/// run on every path through the function called (#2633).
fn unfit_arguments(
    name: &str,
    at: Span,
    args: &[Expr],
    tables: &AfterInfer,
    decl: u32,
    diags: &mut Vec<Diagnostic>,
) {
    let program = tables.outcomes.program;
    let mut beside = None;
    for (pos, arg) in args.iter().enumerate() {
        let Some(kind) = tables.unfit(decl, name, at, pos) else { continue };
        let arrival = crate::infer::Arrival::new(decl, name, at, pos, crate::infer::Outcome::Unfit);
        if let Some(crate::infer::UnfitCallee::Arity { name: callee, expected, got }) =
            tables.unfit_callees.get(&arrival)
        {
            let who = callee
                .as_deref()
                .map(crate::ast::spoken)
                .unwrap_or_else(|| crate::ast::spoken(name));
            let plural = if *expected == 1 { "argument" } else { "arguments" };
            diags.push(Diagnostic::new(
                "type",
                format!("`{who}` takes {expected} {plural}, not {got}"),
                at,
            ));
            continue;
        }
        let is_dynamic = tables.unfit_callees.contains_key(&arrival);
        if is_dynamic {
            if crate::library::is_library_file(&program.fns[decl as usize].file) {
                continue;
            }
        } else if tables.left_to_the_calls(decl, arg) {
            continue;
        }
        let what = kind_said(kind);
        let (speaker, by) = match tables.unfit_callees.get(&arrival) {
            Some(crate::infer::UnfitCallee::Named { name: callee, arity, pos: cpos }) => {
                (callee.as_str(), asks(program, (callee, *arity, *cpos), kind, &mut Vec::new()))
            }
            Some(crate::infer::UnfitCallee::Builtin { name: builtin, pos: cpos }) => {
                (builtin.as_str(), Some(Asks::Builtin(builtin.as_str(), *cpos)))
            }
            Some(crate::infer::UnfitCallee::Lambda { decl: ldecl, span: lspan, pos: cpos }) => {
                (name, asks_lambda(program, *ldecl, *lspan, *cpos, kind))
            }
            Some(crate::infer::UnfitCallee::Arity { .. }) => unreachable!(),
            None => (
                name,
                match tables.groups.contains_key(&(name, args.len())) {
                    true => asks(program, (name, args.len(), pos), kind, &mut Vec::new()),
                    false => Some(Asks::Builtin(name, pos)),
                },
            ),
        };
        let message = match by {
            None if tables.unfit_callees.contains_key(&arrival) => {
                let spoken = crate::ast::spoken(speaker);
                format!("no arm of `{spoken}` takes {what} here")
            }
            // an arm's own pattern, which `unlisted_at` speaks of
            None => continue,
            Some(Asks::Operator(op)) => {
                let fits = crate::owed::operand(op) & kind != 0;
                let what = match beside.replace(what.clone()).filter(|_| fits) {
                    Some(first) => format!("these are {first} and {what}"),
                    // the other of the pair comes after it, and is refused
                    None if fits
                        && (pos + 1..args.len())
                            .any(|pos| tables.unfit(decl, name, at, pos).is_some()) =>
                    {
                        continue;
                    }
                    None if fits => {
                        let text = kind & crate::infer::STR != 0;
                        let other = if text { "a number" } else { "a string" };
                        format!("this is {what} beside {other}")
                    }
                    None => format!("this is {what}"),
                };
                format!(
                    "`{speaker}` hands this to `{op}`, which takes {}, and {what}",
                    operands_said(op)
                )
            }
            Some(Asks::Builtin(builtin, pos)) => {
                let bare = builtin.strip_prefix("builtin_").unwrap_or(builtin);
                let takes = crate::infer::builtin_takes(bare, pos).unwrap_or(0);
                let takes = or_join(describe_demand(takes));
                let named = crate::ast::split_qual(speaker).map_or(speaker, |q| q.1);
                if bare == "concat" && named == bare && what == "a string" {
                    "`list/concat` joins two lists, and this is a string — two strings join by \
                     interpolation, `\"{a}{b}\"`, and a list of them by `text/join`"
                        .to_string()
                } else if named == builtin || named == bare {
                    format!("`{bare}` takes {takes} here, not {what}")
                } else {
                    format!(
                        "`{speaker}` hands this to `{bare}`, which takes {takes}, and this is {what}"
                    )
                }
            }
        };
        diags.push(Diagnostic::new("type", message, arg.span()));
    }
}

/// What a function hands a parameter to that does not take it.
enum Asks<'a> {
    Operator(&'a str),
    Builtin(&'a str, usize),
}

/// The first operator or builtin that a value of this kind stops the run in,
/// once a call has handed it to `called`'s parameter. This is asked for the
/// words of a refusal, so it reads the bodies again rather than keeping what
/// the walk in `owed` met.
fn asks<'a>(
    program: &'a Program,
    called: (&str, usize, usize),
    kind: crate::infer::Set,
    seen: &mut Vec<(u32, usize)>,
) -> Option<Asks<'a>> {
    let (name, arity, pos) = called;
    for (i, d) in program.fns.iter().enumerate() {
        let Some(Pattern::Var(held, _)) = d.params.get(pos) else { continue };
        if d.name != name || d.params.len() != arity || seen.contains(&(i as u32, pos)) {
            continue;
        }
        seen.push((i as u32, pos));
        let roots: Vec<&'a Expr> = d.body.iter().rev().map(Stmt::expr).collect();
        if let Some(found) = asks_in_roots(program, held.as_str(), roots, kind, seen) {
            return Some(found);
        }
    }
    None
}

/// Finds the first operator or builtin in a lambda body that refuses `kind`
/// when handed to parameter `pos`.
fn asks_lambda<'a>(
    program: &'a Program,
    decl: usize,
    span: Span,
    pos: usize,
    kind: crate::infer::Set,
) -> Option<Asks<'a>> {
    let d = program.fns.get(decl)?;
    let mut stack: Vec<&'a Expr> = d.body.iter().map(Stmt::expr).collect();
    while let Some(e) = stack.pop() {
        if let Expr::Lambda { params, body, span: lspan } = e {
            if *lspan == span {
                let held = params.get(pos)?.0.as_str();
                return asks_in_roots(program, held, vec![body.as_ref()], kind, &mut Vec::new());
            }
        }
        crate::for_each_child(e, |c| stack.push(c));
    }
    None
}

fn asks_in_roots<'a>(
    program: &'a Program,
    held: &str,
    mut stack: Vec<&'a Expr>,
    kind: crate::infer::Set,
    seen: &mut Vec<(u32, usize)>,
) -> Option<Asks<'a>> {
    let is_held = |e: &Expr| matches!(e, Expr::Ident(n, ..) if n.as_str() == held);
    while let Some(e) = stack.pop() {
        match e {
            Expr::Lambda { .. } => continue,
            Expr::BinOp { op, lhs, rhs, .. } if is_held(lhs) || is_held(rhs) => {
                if crate::owed::operand(op) & kind == 0 || crate::owed::orders(op) {
                    return Some(Asks::Operator(op));
                }
            }
            Expr::App { head, args, piped: false, .. } => {
                let at = args.iter().position(is_held);
                if let (Expr::Ident(to, ..), Some(at)) = (head.as_ref(), at) {
                    let takes = crate::infer::builtin_takes(to, at);
                    if takes.is_some_and(|takes| takes & kind == 0) {
                        return Some(Asks::Builtin(to, at));
                    }
                    let further = asks(program, (to, args.len(), at), kind, seen);
                    if further.is_some() {
                        return further;
                    }
                }
            }
            _ => {}
        }
        let mut children = Vec::new();
        crate::for_each_child(e, |c| children.push(c));
        stack.extend(children.into_iter().rev());
    }
    None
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
        "this can answer a {what}, and nothing reads a line's answer — hand it to a \
         function with an arm for it"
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
        Expr::Join { lhs, silenced, .. } => {
            if !silenced {
                if let Some((what, ..)) = untaken(crate::infer::DROPPED, lhs.span(), 0) {
                    refuse(unread(&what), lhs.span());
                }
            }
        }
        Expr::App { head, args, .. } => {
            if let Expr::Lambda { params, .. } = head.as_ref() {
                if let [(_, at)] = params.as_slice() {
                    if let Some((what, ..)) = untaken(crate::infer::DROPPED, *at, 0) {
                        refuse(unread(&what), *at);
                    }
                }
            }
            if let Expr::Ident(name, _, _) = head.as_ref() {
                if name.as_str() == "builtin_concur" && args.len() == 2 {
                    if matches!(&args[1], Expr::Ident(n, ..) if n.as_str() == "none") {
                        if let Expr::List(items, _) = &args[0] {
                            for item in items.iter().take(items.len().saturating_sub(1)) {
                                if let Some((what, ..)) =
                                    untaken(crate::infer::DROPPED, item.span(), 0)
                                {
                                    refuse(unread(&what), item.span());
                                }
                            }
                        }
                    } else {
                        let mut cursor = &args[1];
                        while let Expr::Lambda { params, body, .. } = cursor {
                            for (p, at) in params {
                                if p == "_" {
                                    if let Some((what, ..)) = untaken(crate::infer::DROPPED, *at, 0)
                                    {
                                        refuse(unread(&what), *at);
                                    }
                                }
                            }
                            cursor = body;
                        }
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
    none_diags: &mut Vec<Diagnostic>,
) {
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
            named: 0,
            zero: 0,
            restricted: u64::MAX,
        });
        group.returns |= inference.returns[i];
        next[i] = group.last;
        group.last = i as u32;
        let mut bare = 0u64;
        for (pos, param) in d.params.iter().enumerate().take(64) {
            let bit = 1u64 << pos;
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
        }
        // A position past the width reads as bound bare and named a none by
        // some arm, which refuses less.
        if d.params.len() > 64 {
            bare |= 1u64 << 63;
            group.named |= 1u64 << 63;
            group.zero |= 1u64 << 63;
        }
        group.restricted &= !bare;
    }
    let outcomes = Outcomes { untaken: &inference.untaken, named: &inference.named, program };
    let tables = AfterInfer {
        groups: &groups,
        returns,
        arrivals: &inference.arrivals,
        outcomes,
        told: &inference.told,
        unfit_callees: &inference.unfit_callees,
    };
    // THE BINDER SET IS BUILT ON FIRST ASK, and most declarations never ask.
    // It is a second full traversal of the body -- `bound_in_expr` walks every
    // expression to find the names lambdas and bindings introduce -- and its
    // only reader is the shadowing test, which sits behind the returns
    // table and so runs for few names. The fill happens before the answer, so
    // a declaration that never asks pays one walk over its body instead of two.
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
    // One worklist for the whole program rather than one per statement, which
    // keeps the capacity a long declaration earned instead of doubling up from
    // nothing at the next one. The `clear` is what makes that safe: the loop
    // below happens to drain the stack every time, but nothing tests that it
    // does — a mutation that leaves items behind keeps the whole error corpus
    // green — so the reuse does not rest on it.
    let mut stack: Vec<&Expr> = Vec::new();
    // Asked once: a name read as a value can raise only if some constant does.
    let arms_of = ArmsOf { program, next: &next, types: Default::default() };
    let mut unfit: Vec<Diagnostic> = Vec::new();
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
        let marks = (none_diags.len(), unfit.len());
        for stmt in &decl.body {
            let e = stmt.expr();
            stack.clear();
            stack.push(e);
            while let Some(cur) = stack.pop() {
                if missing[i] {
                    none_exhaustive_at(cur, &tables, i as u32, &decl.file, none_diags);
                    unfit_at(cur, &tables, i as u32, &mut unfit);
                }
                lazy_where_a_list_goes(cur, aliases, returns, &shadow, none_diags);
                answered_argument_at(cur, &tables, &arms_of, &shadow, none_diags);
                if missing[i] {
                    outcome_at(cur, &tables, i as u32, &decl.file, marks.0, none_diags);
                }
                crate::for_each_child(cur, |c| stack.push(c));
            }
        }
        // A program's last line has nothing after it to ask about it.
        let only = decl.body.last().filter(|_| missing[i] && decl.name == crate::ast::ENTRY);
        let only = only.and_then(|s| match s {
            Stmt::Expr(line) => Some(crate::ast::last_line(line)),
            _ => None,
        });
        if let Some(line) = only.filter(|e| !matches!(e, Expr::Join { .. })) {
            if let Some((what, ..)) =
                tables.untaken(i as u32, crate::infer::DROPPED, line.span(), 0)
            {
                none_diags.push(Diagnostic::new("exhaustive", unread(&what), line.span()));
            }
        }
        // Both are about this declaration's statements, and in a module
        // the program holds every file's, so each is placed in its file.
        place_in(&mut unfit[marks.1..], &decl.file);
        // The walk takes a statement's last piece first, and a reader fixes
        // a line from its start.
        none_diags[marks.0..].sort_by_key(|d| (d.span.line, d.span.col));
        place_in(&mut none_diags[marks.0..], &decl.file);
    }
    // One value may be noted at everything it is handed on to, and is refused
    // once. A check that knows more about what it is has spoken already.
    unfit.sort_by(|a, b| {
        (&a.file, a.span.line, a.span.col).cmp(&(&b.file, b.span.line, b.span.col))
    });
    unfit.dedup_by(|a, b| a.file == b.file && a.span == b.span);
    unfit.retain(|u| !none_diags.iter().any(|d| d.file == u.file && d.span == u.span));
    none_diags.append(&mut unfit);
}
