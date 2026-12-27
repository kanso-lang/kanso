//! Where a string is built by joining onto itself: the third of the three
//! answers `for_the_emitter` gives, read off the shared `Analysis`.

use super::*;

/// Where a string is built by joining onto itself, and which parameter holds
/// the builder.
///
/// `text_build (n - 1) "{s}x"` reads `s` to make the new string and mentions
/// it nowhere else, so by the time the join runs `s` is finished. Asked the
/// way record reuse is asked: every caller hands the parameter over, and every
/// mention of it in the arm is inside this one expression. The shared fixpoint
/// is neither consulted nor changed.
///
/// Returns the join sites, and the (name, arity, index) of each accumulator so
/// the emitter can convert the seed where a caller hands one in from outside.
pub fn string_builders(program: &Program) -> (Sites, Slots, Sites) {
    string_builders_with(&Analysis::new(program), program)
}

/// The body of `string_builders`, reading an `Analysis` it was handed.
pub(super) fn string_builders_with(
    analysis: &Analysis,
    program: &Program,
) -> (Sites, Slots, Sites) {
    let mut sites = HashSet::default();
    let mut accs = Slots::default();
    let walk = |decl: &FnDecl, sites: &mut Sites, accs: &mut Slots| {
        for stmt in &decl.body {
            let e = stmt.expr();
            walk_for_builder(analysis, decl, e, sites, accs);
        }
    };
    for decl in analysis.real.iter().filter(|d| !analysis.is_copied(d)) {
        walk(decl, &mut sites, &mut accs);
    }
    // One piece of source under several names joins in place for all of them or
    // for none, and only then do its callers hand it a builder.
    for copies in &analysis.copies {
        let mut joined = Vec::new();
        let mut theirs = Slots::default();
        for decl in copies {
            let mut one = Sites::default();
            walk(decl, &mut one, &mut theirs);
            joined.push(one);
        }
        if joined.iter().all(|one| *one == joined[0]) {
            sites.extend(joined.swap_remove(0));
            for (name, arity, i) in theirs.iter() {
                accs.insert((name.to_string(), arity, i));
            }
        }
    }
    // a fold's lambda joins onto a field of the record it is handed
    for folder in analysis.folders.values() {
        if let Some(decl) = &folder.lambda {
            for stmt in &decl.body {
                walk_for_builder(analysis, decl, stmt.expr(), &mut sites, &mut accs);
            }
        }
    }
    named_folder_joins(analysis, program, &mut sites);
    let built = joins_onto_a_local(analysis, &mut sites);
    // A parameter that forwards the accumulator on is carrying one too, so it
    // joins the set whose callers convert a seed — the conversion moves out to
    // where the value enters the cycle, rather than happening on every hop.
    let (accs, carried) = carried_args(analysis, program, &sites, &built, accs);
    (sites, accs, carried)
}

/// The joins onto a string a map holds alone and gets back: `put m k "{m[k]}x"`,
/// and the same by way of a name, `v = text_at m[k]` and then `put m k "{v}x"`.
/// The map keeps the string between laps, so no caller can hand it a builder.
/// The first join that finds the string outlasting the lap gives it room where
/// it stands.
pub(super) fn joins_onto_an_element(a: &Analysis) -> Sites {
    fn takes(a: &Analysis, decl: &FnDecl, e: &Expr) -> bool {
        match e {
            Expr::Index { base, .. } => match base.as_ref() {
                Expr::Ident(p, _, _) => a.element_moves(p, e, decl),
                _ => false,
            },
            Expr::App { args, .. } if args.len() == 1 => takes(a, decl, &args[0]),
            _ => false,
        }
    }
    fn walk(a: &Analysis, decl: &FnDecl, e: &Expr, out: &mut Sites) {
        if matches!(e, Expr::Lambda { .. }) {
            return;
        }
        if let Some(first) = first_piece(e) {
            let taken = match first {
                Expr::Ident(v, _, _) => {
                    bound_once(&decl.body, v).is_some_and(|b| takes(a, decl, b))
                }
                _ => takes(a, decl, first),
            };
            if taken && a.unique_in(first, decl, None) {
                let span = e.span();
                out.insert((decl.file.clone(), span.line as usize, span.col as usize));
            }
        }
        for c in child_exprs(e) {
            walk(a, decl, c, out);
        }
    }
    let mut out = Sites::default();
    if a.elems_params.is_empty() {
        return out;
    }
    let collect = |decl: &FnDecl, out: &mut Sites| {
        for stmt in &decl.body {
            walk(a, decl, stmt.expr(), out);
        }
    };
    for decl in &a.real {
        collect(decl, &mut out);
    }
    a.only_agreed(&mut out, collect);
    out
}

/// The parameters whose record holds, alone, a string some loop joins onto:
/// `go st = go (state "{st.out}x" st.n)`. A caller that enters a loop there
/// gives the field a builder first, as it gives one to a parameter that is the
/// string, and so does the caller of an outer loop that only hands the record
/// down.
pub(super) fn joined_fields(a: &Analysis, builders: &Slots) -> FieldHomes {
    fn walk(a: &Analysis, builders: &Slots, decl: &FnDecl, e: &Expr, out: &mut HashSet<String>) {
        if matches!(e, Expr::Lambda { .. }) {
            return;
        }
        for (p, f) in field_joined_onto(e).into_iter().chain(fields_given(builders, e)) {
            if !out.contains(f) && a.field_moves(p, f, decl) {
                out.insert(f.to_string());
            }
        }
        for c in child_exprs(e) {
            walk(a, builders, decl, c, out);
        }
    }
    let mut homes = FieldHomes::default();
    if a.field_params.is_empty() {
        return homes;
    }
    let mut joined = HashSet::default();
    for decl in &a.real {
        for stmt in &decl.body {
            walk(a, builders, decl, stmt.expr(), &mut joined);
        }
    }
    for (name, arity, i, f) in &a.field_params {
        if joined.contains(f) && a.records_handed.contains(&(name.clone(), *arity, *i)) {
            homes.entry((name.to_string(), *arity)).or_default().push((*i, f.clone()));
        }
    }
    homes.values_mut().for_each(|slots| slots.sort());
    homes
}

/// The parameters and fields a call hands to a function that joins onto what
/// it is given.
fn fields_given<'e>(builders: &'e Slots, e: &'e Expr) -> impl Iterator<Item = (&'e str, &'e str)> {
    let call = match e {
        Expr::App { head, args, .. } => match head.as_ref() {
            Expr::Ident(callee, _, _) => Some((callee, args)),
            _ => None,
        },
        _ => None,
    };
    call.into_iter().flat_map(move |(callee, args)| {
        let given = args.iter().enumerate();
        given
            .filter(move |(i, _)| builders.contains(callee, args.len(), *i))
            .filter_map(|(_, arg)| field_read(arg))
    })
}

/// The parameter and field a template joins onto, when its first piece is a
/// field read and more pieces follow.
fn field_joined_onto(e: &Expr) -> Option<(&str, &str)> {
    match e {
        Expr::Str(parts, _) if parts.len() > 1 => match parts.first() {
            Some(TemplatePart::Interp(first)) => field_read(first),
            _ => None,
        },
        _ => None,
    }
}

/// Where a call argument is already carrying the builder, so converting a seed
/// at that site would copy a string this component already owns.
///
/// `build_onto -> handed -> build_onto` is one accumulator passed round a
/// cycle, and only the self-call is recognised as staying inside it. Every
/// other hop looks like a caller from outside and re-seeds, which copies the
/// whole string once per iteration. A parameter a group forwards straight into
/// a carrying position is carrying one too, on the same terms the accumulator
/// itself was granted: every caller hands it over, and the arm mentions it
/// nowhere but that call.
fn carried_args(
    a: &Analysis,
    program: &Program,
    joins: &Sites,
    built: &Built,
    accs: Slots,
) -> (Slots, Sites) {
    let mut carrying = accs;
    // Only an arm that names a carrying group hands a value to one.
    let callers = |carrying: &Slots| {
        let mut at: Vec<usize> = Vec::new();
        for (name, _, _) in carrying.iter() {
            at.extend(a.mentions.mentioning(name));
        }
        at.sort_unstable();
        at.dedup();
        at.into_iter().map(|d| &program.fns[d]).filter(|d| a.reasons_from(d))
    };
    loop {
        let before = carrying.len();
        for decl in callers(&carrying) {
            let arity = decl.params.len();
            for (j, own) in param_names(decl) {
                // This arm answers before the rest of its group is asked.
                if carrying.contains(&decl.name, arity, j) || !forwards_into(&carrying, decl, own) {
                    continue;
                }
                // Every arm of the group, not just this one: the set is keyed by
                // group, so an arm that aliases the parameter or answers it as a
                // plain string would inherit an exemption it cannot honour.
                let all = a.group(&decl.name, arity).all(|d| {
                    match d.params.get(j).and_then(Pattern::bound) {
                        Some(n) => forwards_into(&carrying, d, n),
                        None => false,
                    }
                });
                // A group nothing calls answers every call-site question yes for
                // free.
                if all
                    && a.mentions.called_at(&decl.name, arity)
                    && a.callers_hand_over(&decl.name, arity, j)
                {
                    carrying.insert((decl.name.clone(), arity, j));
                }
            }
        }
        if carrying.len() == before {
            break;
        }
    }
    let collect = |decl: &FnDecl, out: &mut Sites| {
        let held = Held { joins, groups: built, locals: built_locals(joins, built, decl) };
        for stmt in &decl.body {
            let e = stmt.expr();
            collect_carried(a, &carrying, &held, decl, e, out);
        }
    };
    let mut out = HashSet::default();
    for decl in callers(&carrying) {
        collect(decl, &mut out);
    }
    // and a fold's lambda, which the walk above reads as part of its arm
    for decl in a.folders.values().filter_map(|folder| folder.lambda.as_ref()) {
        collect(decl, &mut out);
    }
    a.only_agreed(&mut out, collect);
    (carrying, out)
}

/// The groups that answer a string they joined onto, by name and arity.
type Built = HashSet<(String, usize)>;

/// Marks the joins onto a local that already holds a joined string. A loop
/// that appends twice a lap, `a = "{s}x"` and then `"{a}{i}"`, writes both
/// pieces into the string `s` brought in, and so does one that appends through
/// a function, `a = emit s "x"`. The second join used to copy the whole string
/// at every lap.
///
/// A local bound to any other string is left alone. `"{name}px"` over a short
/// fresh `name` is cheaper copied than given a buffer of its own.
fn joins_onto_a_local(a: &Analysis, sites: &mut Sites) -> Built {
    /// The arm, the name a template starts with, and the template.
    type Join<'e> = (&'e FnDecl, &'e Expr, &'e Expr);
    fn walk<'e>(e: &'e Expr, decl: &'e FnDecl, out: &mut Vec<Join<'e>>) {
        // a lambda runs when somebody else decides
        if matches!(e, Expr::Lambda { .. }) {
            return;
        }
        if let Expr::Str(parts, _) = e {
            if let (true, Some(TemplatePart::Interp(onto @ Expr::Ident(name, _, _)))) =
                (parts.len() > 1, parts.first())
            {
                if !decl.params.iter().any(|p| p.bound() == Some(name.as_str())) {
                    out.push((decl, onto, e));
                }
            }
        }
        for c in child_exprs(e) {
            walk(c, decl, out);
        }
    }
    let mut built = Built::default();
    if sites.is_empty() {
        return built;
    }
    let mut waiting = Vec::new();
    // what a local holds alone can rest on who calls the arm, and a copy has
    // callers of its own
    for decl in a.real.iter().filter(|d| !a.is_copied(d)) {
        for stmt in &decl.body {
            walk(stmt.expr(), decl, &mut waiting);
        }
    }
    // A join found here can make its group one that answers a joined string,
    // which makes a local bound to that group's answer one to join onto.
    loop {
        let before = (sites.len(), built.len());
        for decl in &a.real {
            let group = (decl.name.clone(), decl.params.len());
            if !built.contains(&group) && a.group(&group.0, group.1).all(|d| {
                matches!(d.body.last(), Some(Stmt::Expr(e)) if is_built(sites, &built, d, e))
            }) {
                built.insert(group);
            }
        }
        waiting.retain(|&(decl, onto, join)| {
            let Expr::Ident(name, _, _) = onto else { return false };
            if !is_built(sites, &built, decl, onto) {
                return true;
            }
            let (inside, everywhere) = uses_around_a_join(name, join, &decl.body);
            let alone = inside == everywhere && a.unique_in(onto, decl, None);
            if alone {
                let span = join.span();
                sites.insert((decl.file.clone(), span.line as usize, span.col as usize));
            }
            false
        });
        if (sites.len(), built.len()) == before {
            return built;
        }
    }
}

/// What `name` is bound to, where the arm binds it once. A block may bind a
/// name again, and a join under the second binding is not onto the first.
fn bound_once<'e>(body: &'e [Stmt], name: &str) -> Option<&'e Expr> {
    fn in_body(body: &[Stmt], name: &str) -> usize {
        body.iter()
            .map(|s| match s {
                Stmt::Bind { pattern, expr } => {
                    in_expr(expr, name) + (pattern.bound() == Some(name)) as usize
                }
                Stmt::Expr(e) => in_expr(e, name),
            })
            .sum()
    }
    fn in_expr(e: &Expr, name: &str) -> usize {
        match e {
            Expr::Guard { cond, early, rest, .. } => {
                in_expr(cond, name) + in_expr(early, name) + in_body(rest, name)
            }
            Expr::Block(stmts, _) => in_body(stmts, name),
            _ => child_exprs(e).map(|c| in_expr(c, name)).sum(),
        }
    }
    let found = bound_in(body, name)?;
    (in_body(body, name) == 1).then_some(found)
}

/// Whether `e` answers a string something joined onto: a marked join, a call
/// of a group that answers one, or a name bound to either.
fn is_built(joins: &Sites, built: &Built, decl: &FnDecl, e: &Expr) -> bool {
    match e {
        Expr::Str(_, span) => {
            joins.contains(&(decl.file.clone(), span.line as usize, span.col as usize))
        }
        Expr::App { head, args, .. } => match head.as_ref() {
            Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                is_built(joins, built, decl, &args[1]) && is_built(joins, built, decl, &args[2])
            }
            Expr::Ident(n, _, _) => built.contains(&(n.to_string(), args.len())),
            _ => false,
        },
        Expr::Ident(n, _, _) => {
            bound_once(&decl.body, n).is_some_and(|b| is_built(joins, built, decl, b))
        }
        _ => false,
    }
}

/// What an arm holds that is a builder already.
struct Held<'a> {
    joins: &'a Sites,
    groups: &'a Built,
    locals: HashSet<String>,
}

/// Names this arm binds to the join itself — the builder made right here.
/// A guard holds the statements after it, so a join bound below a
/// `return acc if …` sits inside the guard rather than in the body's own list,
/// and a bound branch holds its own block; both are walked. Missing them
/// re-seeded the builder at the call that handed it on, a copy of the whole
/// string on every lap.
fn built_locals(joins: &Sites, built: &Built, decl: &FnDecl) -> HashSet<String> {
    type Known<'a> = (&'a Sites, &'a Built);
    fn in_stmts(known: Known<'_>, decl: &FnDecl, stmts: &[Stmt], out: &mut HashSet<String>) {
        for s in stmts {
            let e = match s {
                Stmt::Bind { pattern: Pattern::Var(name, _), expr } => {
                    if is_built(known.0, known.1, decl, expr) {
                        out.insert(name.to_string());
                        continue;
                    }
                    expr
                }
                Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expr,
            };
            in_expr(known, decl, e, out);
        }
    }
    fn in_expr(known: Known<'_>, decl: &FnDecl, e: &Expr, out: &mut HashSet<String>) {
        match e {
            Expr::Guard { rest, .. } => in_stmts(known, decl, rest, out),
            Expr::Block(stmts, _) => in_stmts(known, decl, stmts, out),
            Expr::Lambda { .. } => {}
            _ => {
                for c in child_exprs(e) {
                    in_expr(known, decl, c, out);
                }
            }
        }
    }
    let mut out = HashSet::default();
    in_stmts((joins, built), decl, &decl.body, &mut out);
    out
}

/// The parameters that could be a string, by position.
fn param_names(decl: &FnDecl) -> impl Iterator<Item = (usize, &str)> {
    let could = |(_, p): &(usize, &Pattern)| !p.is_number();
    decl.params.iter().enumerate().filter(could).filter_map(|(j, p)| Some((j, p.bound()?)))
}

/// Does this arm hand `name` on into a carrying position, and mention it
/// nowhere else?
fn forwards_into(carrying: &Slots, decl: &FnDecl, name: &str) -> bool {
    let mut found = false;
    for stmt in &decl.body {
        let e = stmt.expr();
        walk_forwards(carrying, e, name, &mut found);
    }
    found && count_uses(name, &decl.body) == 1
}

fn walk_forwards(carrying: &Slots, e: &Expr, name: &str, found: &mut bool) {
    if let Expr::App { head, args, .. } = e {
        if let Expr::Ident(callee, _, _) = head.as_ref() {
            for (i, arg) in args.iter().enumerate() {
                if matches!(arg, Expr::Ident(n, _, _) if n == name)
                    && carrying.contains(callee, args.len(), i)
                {
                    *found = true;
                }
            }
        }
    }
    for child in child_exprs(e) {
        walk_forwards(carrying, child, name, found);
    }
}

fn collect_carried(
    a: &Analysis,
    carrying: &Slots,
    held: &Held<'_>,
    decl: &FnDecl,
    e: &Expr,
    out: &mut Sites,
) {
    if let Expr::App { head, args, .. } = e {
        if let Expr::Ident(callee, _, _) = head.as_ref() {
            for (i, arg) in args.iter().enumerate() {
                if !carrying.contains(callee, args.len(), i) {
                    continue;
                }
                // a field the loop gave room to, taken out of its record
                if field_read(arg).is_some_and(|(p, f)| a.field_moves(p, f, decl)) {
                    let span = arg.span();
                    out.insert((decl.file.clone(), span.line as usize, span.col as usize));
                }
                // a call that answers a joined string hands one on
                if let Expr::App { span, .. } = arg {
                    if is_built(held.joins, held.groups, decl, arg) {
                        out.insert((decl.file.clone(), span.line as usize, span.col as usize));
                    }
                }
                if let Expr::Ident(n, span, _) = arg {
                    let holds = held.locals.contains(n.as_str())
                        || param_names(decl).any(|(j, p)| {
                            n == p && carrying.contains(&decl.name, decl.params.len(), j)
                        });
                    if holds {
                        out.insert((decl.file.clone(), span.line as usize, span.col as usize));
                    }
                }
            }
        }
    }
    for child in child_exprs(e) {
        collect_carried(a, carrying, held, decl, child, out);
    }
}

fn walk_for_builder(
    a: &Analysis,
    decl: &FnDecl,
    e: &Expr,
    sites: &mut HashSet<(std::sync::Arc<str>, usize, usize)>,
    accs: &mut Slots,
) {
    // a lambda runs when somebody else decides
    if matches!(e, Expr::Lambda { .. }) {
        return;
    }
    // except a fold's own folder, which runs once per element on the
    // accumulator the fold owns: a join onto that accumulator writes into it
    if let Expr::App { head, args, .. } = e {
        if matches!(head.as_ref(), Expr::Ident(n, _, _) if a.folds.contains(n.as_str()))
            && args.len() == 3
            && a.fold_owns_accumulator(args, decl, None)
        {
            if let Expr::Lambda { params, body, .. } = &args[2] {
                if let Some((acc, _)) = params.first() {
                    mark_folder_joins(decl, body, acc, sites);
                }
            }
        }
    }
    if let Expr::Str(parts, span) = e {
        if parts.len() > 1 {
            if let Some(TemplatePart::Interp(Expr::Ident(name, _, _))) = parts.first() {
                if let Some(i) = builder_param(a, decl, name, e) {
                    sites.insert((decl.file.clone(), span.line as usize, span.col as usize));
                    accs.insert((decl.name.clone(), decl.params.len(), i));
                }
            }
            // `"{st.body}x"`, where `st` is a record handed over whole whose
            // `body` nothing else holds, every mention of `st` reads a field,
            // and `body` is read here alone: the string is finished with by
            // the time the join runs, as a builder parameter's is.
            if field_joined_onto(e).is_some_and(|(p, f)| a.field_moves(p, f, decl)) {
                sites.insert((decl.file.clone(), span.line as usize, span.col as usize));
            }
        }
    }
    for child in child_exprs(e) {
        walk_for_builder(a, decl, child, sites, accs);
    }
}

/// Whether every mention of `name` in an arm is a piece of a template. A
/// template reads its pieces into a string of its own and keeps none of them,
/// so an arm like `seed n acc = seed (n - 1) "{acc}{acc}"` reads the value
/// twice and leaves nothing holding it.
pub(super) fn only_rendered(name: &str, body: &[Stmt]) -> bool {
    fn ok(name: &str, e: &Expr) -> bool {
        match e {
            Expr::Ident(n, _, _) => n != name,
            Expr::Str(parts, _) => parts.iter().all(|part| match part {
                TemplatePart::Interp(Expr::Ident(_, _, _)) => true,
                TemplatePart::Interp(inner) => ok(name, inner),
                TemplatePart::Lit(_) => true,
            }),
            _ => child_exprs(e).all(|c| ok(name, c)),
        }
    }
    body.iter().all(|s| ok(name, s.expr()))
}

/// Is `e` a template that starts with `acc` and mentions it nowhere else?
pub(super) fn joins_onto(e: &Expr, acc: &str) -> bool {
    let Expr::Str(parts, _) = e else { return false };
    parts.len() > 1
        && matches!(parts.first(), Some(TemplatePart::Interp(Expr::Ident(n, _, _))) if n == acc)
        && count_in_expr(acc, e) == 1
}

/// The joins in a validated folder's body that extend its accumulator, along
/// the paths `body_is_folder` accepts: the body itself, either arm of a
/// conditional, and a wrapper applied where it stands.
fn mark_folder_joins(
    decl: &FnDecl,
    body: &Expr,
    acc: &str,
    sites: &mut HashSet<(std::sync::Arc<str>, usize, usize)>,
) {
    match body {
        Expr::Str(_, span) if joins_onto(body, acc) => {
            sites.insert((decl.file.clone(), span.line as usize, span.col as usize));
        }
        Expr::App { head, args, .. } => match head.as_ref() {
            Expr::Lambda { params, body: inner, .. } => {
                if let Some((inner_acc, _)) = params.first() {
                    mark_folder_joins(decl, inner, inner_acc, sites);
                }
            }
            Expr::Ident(n, _, _) if n == "if" && args.len() == 3 => {
                mark_folder_joins(decl, &args[1], acc, sites);
                mark_folder_joins(decl, &args[2], acc, sites);
            }
            _ => {}
        },
        Expr::Block(stmts, _) => {
            if let Some(Stmt::Expr(last)) = stmts.last() {
                mark_folder_joins(decl, last, acc, sites);
            }
        }
        _ => {}
    }
}

/// Joins in a function handed to a fold by name, `fold xs "" piece`, where
/// `piece acc i` answers `"{acc}..."`. The fold applies it once per element to
/// the accumulator it owns, as it would a lambda, so the join may write into
/// that accumulator on the same terms: every arm's last expression joins onto
/// its first parameter and mentions it nowhere else, every direct call hands
/// that argument over, and every place the name is used as a value is the
/// folder of a fold whose seed nothing else holds.
fn named_folder_joins(
    a: &Analysis,
    program: &Program,
    sites: &mut HashSet<(std::sync::Arc<str>, usize, usize)>,
) {
    for &decl in &a.real {
        if decl.params.len() != 2 || a.is_copied(decl) || !a.escapes_as_value(&decl.name, 2) {
            continue;
        }
        let arms: Vec<&FnDecl> = a.group(&decl.name, 2).collect();
        // each group once, from its first arm
        if !std::ptr::eq(arms[0], decl) {
            continue;
        }
        let joins: Option<Vec<&Expr>> = arms
            .iter()
            .map(|d| {
                let acc = d.params.first().and_then(Pattern::bound)?;
                let [Stmt::Expr(last)] = d.body.as_slice() else { return None };
                joins_onto(last, acc).then_some(last)
            })
            .collect();
        let Some(joins) = joins else { continue };
        if !a.call_sites_hand_over(&decl.name, 2, 0) || !only_folded(a, program, &decl.name) {
            continue;
        }
        for (d, join) in arms.iter().zip(joins) {
            if let Expr::Str(_, span) = join {
                sites.insert((d.file.clone(), span.line as usize, span.col as usize));
            }
        }
    }
}

/// Is every mention of `name` that is not the head of a call the folder of
/// a fold whose seed nothing else holds?
pub(super) fn only_folded(a: &Analysis, program: &Program, name: &str) -> bool {
    fn walk(a: &Analysis, ctx: &FnDecl, e: &Expr, name: &str, ok: &mut bool) {
        if !*ok {
            return;
        }
        match e {
            Expr::Ident(n, _, _) if n == name => *ok = false,
            Expr::App { head, args, .. } => {
                let folded = matches!(head.as_ref(), Expr::Ident(f, _, _) if a.folds.contains(f.as_str()))
                    && args.len() == 3
                    && matches!(&args[2], Expr::Ident(n, _, _) if n == name);
                if folded {
                    if !a.unique_in(&args[1], ctx, None) {
                        *ok = false;
                    }
                    walk(a, ctx, &args[0], name, ok);
                    walk(a, ctx, &args[1], name, ok);
                    return;
                }
                match head.as_ref() {
                    // a partial application keeps what it was given
                    Expr::Ident(n, _, _) if n == name && args.len() != 2 => *ok = false,
                    Expr::Ident(n, _, _) if n == name => {}
                    _ => walk(a, ctx, head, name, ok),
                }
                for arg in args {
                    walk(a, ctx, arg, name, ok);
                }
            }
            _ => crate::for_each_child(e, |c| walk(a, ctx, c, name, ok)),
        }
    }
    let mut ok = true;
    for &d in a.mentions.mentioning(name) {
        let decl = &program.fns[d];
        for stmt in &decl.body {
            let e = stmt.expr();
            walk(a, decl, e, name, &mut ok);
        }
    }
    ok
}

/// The parameter index of `name`, when every caller hands it over and this
/// expression holds every mention of it in the arm.
fn builder_param(a: &Analysis, decl: &FnDecl, name: &str, here: &Expr) -> Option<usize> {
    let arity = decl.params.len();
    let i = decl.params.iter().position(|p| p.bound() == Some(name))?;
    let (inside, everywhere) = uses_around_a_join(name, here, &decl.body);
    match inside == everywhere && a.callers_hand_over(&decl.name, arity, i) {
        true => Some(i),
        false => None,
    }
}
