// The shadowing check: the scopes a function body declares and the resolver
// that walks them, refusing a binding that takes a declaration's name. A name
// may be bound again once its last version is read. check.rs reads this file
// with include!, so the items stay in the check module and the compiler builds
// to the same instructions it did when they sat in check.rs (kanso#1867). cargo
// fmt does not reach an included file, so CI's format job checks the files
// under src/'s subdirectories itself.

struct Local<'a> {
    /// Borrowed from the pattern that bound it. The declaration this walk
    /// reads outlives the walk, so owning the name meant a `String` per
    /// binding for a vector that is truncated at the end of every scope.
    name: &'a str,
    span: Span,
    used: bool,
    /// Bound to something the function was handed: a parameter, a field of
    /// one, an element of a list passed in, or what a traveling arm answered
    /// for one. A bare name this module cannot see may still be called on
    /// such a value, because the value carries its owner's arms (2026-10-12).
    arrived: bool,
}

/// What the program declares, gathered once and asked about everywhere. The
/// three used to travel as three parameters; a fourth would have been a
/// fourth, and they are one question about one program.
struct Declared<'a> {
    /// Arities of this module's own fn groups; an application of a local
    /// group must match one (arity 0 opts out: a constant's value may be
    /// callable, which only the runtime can arbitrate).
    fn_arities: &'a Arities<'a>,
    /// The functions the module's files declare, each with the first file
    /// that declares it and whether another file declares arms of it too.
    /// With this file's own they are the arms a traveling call of the same
    /// name is offered beside.
    sibling_fns: &'a crate::hash::Map<&'a str, (u32, bool)>,
    /// How many fields each record type declares. Construction is positional,
    /// so an application of a type name has to hand over all of them.
    type_arity: &'a crate::hash::Map<&'a str, (usize, Option<&'a str>)>,
    /// Every declared type name, records and subtypes and typesets alike.
    /// An upcast's target is a name this walk already reaches, so asking
    /// whether a type answers to it costs the lookup and no traversal.
    types: TypeNames<'a>,
}

/// Whether `file` is one of the shipped library's own files, read from disk.
/// Imported, a std module's files are stamped `std/...`; tested from the
/// checkout, as `kanso test lib/list` does, the same files are stamped
/// `lib/...`, and they may reach the builtins they wrap like any other copy of
/// themselves. Asked only on the arm that would refuse a builtin, which a
/// correct program never reaches, so its filesystem calls cost nothing there.
fn in_shipped_library(file: &str) -> bool {
    // The file is resolved, not only its directory, so a module built of links
    // to the library's files (the book's ch08 sample is one) reads as the
    // library, which is the text it is.
    let Ok(file) = std::fs::canonicalize(file) else { return false };
    let Some(module) = file.parent() else { return false };
    // A unit test runs from target/<profile>/deps, one directory deeper than
    // the compiler, so the second root misses the checkout there; the fourth
    // names it, and exists only in that build. The third is the loader's own
    // fallback in `resolve_import`: a source checkout's lib/ beside the working
    // directory, which a binary built into a target directory elsewhere needs.
    // The tab has no checkout to stand in, so its build leaves that root out.
    let roots = [
        std::env::var("KANSO_STD").ok().map(std::path::PathBuf::from),
        std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("../../lib"))),
        #[cfg(not(target_arch = "wasm32"))]
        Some(std::path::PathBuf::from("lib")),
        #[cfg(test)]
        Some(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/lib"))),
    ];
    roots
        .into_iter()
        .flatten()
        .filter_map(|r| std::fs::canonicalize(r).ok())
        .any(|root| module.parent() == Some(root.as_path()))
}

struct Resolver<'a> {
    globals: &'a HashSet<&'a str>,
    locals: Vec<Local<'a>>,
    diags: Vec<Diagnostic>,
    shadowable: &'a HashSet<String>,
    declared: &'a Declared<'a>,
    /// std-origin files (stamped `std/...` by the loader) may name internal
    /// builtins through the builtin_ prefix; nothing else may.
    std_origin: bool,
    /// The file, for the one case `std_origin` misses: a std module tested
    /// from the checkout, which the loader stamps `lib/...`.
    file: &'a str,
    /// Whether the names being bound now arrived with the function: set while
    /// its parameters bind, and while a binding takes an arrived value.
    arriving: bool,
    /// Set just before a lambda handed to a call that also carries an arrived
    /// value, so the lambda's parameters arrive too: `list/map xs (x -> area
    /// x)` reaches each element of a list passed in.
    lambda_arrives: bool,
    /// The calls of a name this module cannot see whose arguments carry an
    /// arrived value. Each is renamed into the traveling group of that name,
    /// which the whole program fills with its owners' arms. Beside them, and
    /// marked, the calls of a function the module declares made on one.
    travels: Vec<(&'a str, Span, bool)>,
}

fn check_fn_body_shadow<'a>(
    (index, decl): (usize, &'a FnDecl),
    globals: &'a HashSet<&'a str>,
    diags: &mut Vec<Diagnostic>,
    shadowable: &'a HashSet<String>,
    declared: &'a Declared<'a>,
    locals: &mut Vec<Local<'a>>,
    travels: &mut Vec<Travel>,
) {
    let mut resolver = Resolver {
        globals,
        locals: std::mem::take(locals),
        diags: Vec::new(),
        std_origin: decl.file.starts_with("std/"),
        file: &decl.file,
        shadowable,
        declared,
        arriving: true,
        lambda_arrives: false,
        travels: Vec::new(),
    };
    for param in &decl.params {
        resolver.bind_pattern(param);
    }
    resolver.arriving = false;
    let last = decl.body.len() - 1;
    for (i, stmt) in decl.body.iter().enumerate() {
        match stmt {
            Stmt::Bind { pattern, expr } => {
                resolver.resolve_expr(expr);
                resolver.arriving = resolver.arrived(expr);
                if i == last {
                    resolver.diags.push(Diagnostic::new(
                        "unused",
                        "a body ends with its result expression, not a binding".to_string(),
                        expr.span(),
                    ));
                }
                resolver.bind_target(pattern);
                resolver.arriving = false;
            }
            Stmt::Expr(expr) => {
                resolver.resolve_expr(expr);
                if i != last {
                    resolver.diags.push(Diagnostic::new(
                        "unused",
                        "unused expression: every non-final line binds a name (sequence \
                         effects with `.>`)"
                            .to_string(),
                        expr.span(),
                    ));
                }
            }
        }
    }
    resolver.flush_unused(0);
    diags.append(&mut resolver.diags);
    travels.extend(resolver.travels.iter().map(|&(name, span, shaded)| {
        (crate::name::Name::new(name), span, shaded.then_some(index))
    }));
    *locals = resolver.locals;
}

impl<'a> Resolver<'a> {
    fn bind_pattern(&mut self, pattern: &'a Pattern) {
        match pattern {
            Pattern::Var(name, span) => self.push_local(name, *span),
            Pattern::Annotated { name, span, .. } => self.push_local(name, *span),
            Pattern::Ctor { fields, whole, .. } => {
                if let Some(named) = whole {
                    self.push_local(&named.0, named.1);
                }
                for field in fields {
                    self.bind_pattern(field);
                }
            }
            _ => {}
        }
    }

    fn bind_target(&mut self, pattern: &'a Pattern) {
        match pattern {
            Pattern::Var(name, span) => self.rebind(name, *span),
            Pattern::Ctor { fields, .. } => {
                for field in fields {
                    self.bind_target_field(field);
                }
            }
            Pattern::Keyed { entries, span } => {
                for pair in entries.windows(2) {
                    if pair[0].field >= pair[1].field {
                        self.diags.push(Diagnostic::new(
                            "formatting",
                            format!(
                                "keyed reads list fields in alphabetical order: `{}` before \
                                 `{}`",
                                pair[1].field, pair[0].field
                            ),
                            pair[1].span,
                        ));
                    }
                }
                let _ = span;
                for entry in entries {
                    self.rebind(&entry.bind_name, entry.span);
                }
            }
            _ => {}
        }
    }

    fn bind_target_field(&mut self, pattern: &'a Pattern) {
        match pattern {
            Pattern::Var(name, span) => self.rebind(name, *span),
            Pattern::Ctor { fields, .. } => {
                for field in fields {
                    self.bind_target_field(field);
                }
            }
            Pattern::Wildcard(span) => self.diags.push(Diagnostic::new(
                "syntax",
                "`_` does not appear in binding patterns; omit fields with a keyed read"
                    .to_string(),
                *span,
            )),
            other => self.diags.push(Diagnostic::new(
                "syntax",
                "binding patterns are irrefutable: names and nested constructor patterns \
                 only"
                    .to_string(),
                other_span(other),
            )),
        }
    }

    fn push_local(&mut self, name: &'a str, span: Span) {
        if self.globals.contains(name) && !self.shadowable.contains(name) {
            self.diags.push(Diagnostic::new(
                "name",
                format!("`{name}` is already a declaration; rename the binding"),
                span,
            ));
        }
        self.locals.push(Local { name, span, used: false, arrived: self.arriving });
    }

    fn rebind(&mut self, name: &'a str, span: Span) {
        if let Some(local) = self.locals.iter().rev().find(|l| l.name == name) {
            if !local.used {
                self.diags.push(Diagnostic::new(
                    "unused",
                    format!("unused binding: each version of `{name}` is used before the next"),
                    local.span,
                ));
            }
        }
        self.push_local(name, span);
    }

    fn flush_unused(&mut self, from: usize) {
        // The set borrows from `self.locals`, which is why the two fields are
        // taken apart here: the loop reads one and writes the other, and
        // reaching them through `self` would be one borrow doing both. Owning
        // the names instead was a `String` per binding in every scope the
        // checker left.
        //
        // A binding is shadowed when a later one in the same scope has its
        // name. A scope holds a handful of bindings, so the later ones are
        // scanned rather than gathered into a set, which was a table built for
        // every scope the checker closed.
        {
            let locals = &self.locals[from..];
            let diags = &mut self.diags;
            for (at, local) in locals.iter().enumerate().rev() {
                // `_:type` ascribes without binding: there is no name to use
                if local.name == "_" {
                    continue;
                }
                let shadowed = locals[at + 1..].iter().any(|l| l.name == local.name);
                if !local.used && !shadowed {
                    diags.push(Diagnostic::new(
                        "unused",
                        format!("unused binding `{}`", local.name),
                        local.span,
                    ));
                }
            }
        }
        self.locals.truncate(from);
    }

    fn resolve_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Int(..) | Expr::Float(..) | Expr::Bytes(..) => {}
            // `&f` reads f exactly as a bare mention does
            Expr::Partial(name, span) => self.resolve_name(name, *span),
            // A block's names are its own and go when it ends.
            Expr::Block(stmts, _) => {
                let from = self.locals.len();
                let last = stmts.len().saturating_sub(1);
                for (i, stmt) in stmts.iter().enumerate() {
                    match stmt {
                        Stmt::Bind { pattern, expr } => {
                            self.resolve_expr(expr);
                            self.arriving = self.arrived(expr);
                            self.bind_pattern(pattern);
                            self.arriving = false;
                        }
                        // The same rule the outer walk applies, applied here
                        // too. A non-final line whose value goes nowhere is a
                        // description nobody joined.
                        Stmt::Expr(expr) => {
                            self.resolve_expr(expr);
                            if i != last {
                                self.diags.push(Diagnostic::new(
                                    "unused",
                                    "unused expression: every non-final line binds a name \
                                     (sequence effects with `.>`)"
                                        .to_string(),
                                    expr.span(),
                                ));
                            }
                        }
                    }
                }
                if matches!(expr, Expr::Block(..)) {
                    self.locals.truncate(from);
                }
            }
            Expr::Field { base, .. } => self.resolve_expr(base),
            // `(x):type` names a type the way an annotation does, and until
            // this arm asked, nothing before the backends did. `kanso check`
            // answered ok and each engine then spoke for itself: the two
            // backends refused the whole program with `unknown type`, and the
            // interpreter said at run time that the value was not one.
            Expr::Upcast { expr, ty, span } => {
                let so = "there is nothing to widen to";
                for message in unanswered(ty, self.declared.types, so) {
                    self.diags.push(Diagnostic::new("type", message, *span));
                }
                self.resolve_expr(expr);
            }
            Expr::MapLit(pairs, _) => {
                for (key, value) in pairs {
                    self.resolve_expr(key);
                    self.resolve_expr(value);
                }
            }
            Expr::Str(parts, _) => {
                for part in parts {
                    if let TemplatePart::Interp(inner) = part {
                        self.resolve_expr(inner);
                    }
                }
            }
            Expr::Ident(name, span, _) => self.resolve_name(name, *span),
            Expr::List(items, _) => {
                for item in items {
                    self.resolve_expr(item);
                }
            }
            Expr::App { head, args, .. } => {
                // Asked only of a call that could travel or that hands a lambda
                // on, so a call to a known name pays nothing for the rule.
                let travels = matches!(&**head, Expr::Ident(name, ..) if self.travels_to(name));
                let shades = matches!(&**head, Expr::Ident(name, ..) if self.shades(name));
                let lambdas = args.iter().any(|a| matches!(a, Expr::Lambda { .. }));
                let carries =
                    (travels || shades || lambdas) && args.iter().any(|a| self.arrived(a));
                match &**head {
                    Expr::Ident(name, span, _) if carries && travels => {
                        self.travels.push((name.as_str(), *span, false));
                    }
                    Expr::Ident(name, span, _) if carries && shades => {
                        self.travels.push((name.as_str(), *span, true));
                        self.resolve_expr(head);
                    }
                    _ => self.resolve_expr(head),
                }
                for arg in args {
                    self.lambda_arrives = carries && matches!(arg, Expr::Lambda { .. });
                    self.resolve_expr(arg);
                    self.lambda_arrives = false;
                }
                if let Expr::Ident(name, span, _) = &**head {
                    let local = self.locals.iter().any(|l| l.name == name.as_str());
                    if !local {
                        if let Some(&(fields, wraps)) = self.declared.type_arity.get(name.as_str())
                        {
                            if let Some(message) =
                                construction_arity(name, fields, wraps, args.len())
                            {
                                self.diags.push(Diagnostic::new("arity", message, *span));
                            }
                        }
                        // A name whose arms are split across the module's
                        // files is counted whole by the merged check, which
                        // sees them all. toml's 2-argument `lookup` in one
                        // file calling its 3-argument arm in another was
                        // refused here with "arms take 2".
                        let split =
                            self.declared.sibling_fns.get(name.as_str()).is_some_and(|s| s.1);
                        if let Some(arities) = self.declared.fn_arities.get(name).filter(|_| !split)
                        {
                            if !arities.contains(&args.len()) && !arities.contains(&0) {
                                let mut known: Vec<String> =
                                    arities.iter().map(|a| a.to_string()).collect();
                                known.sort();
                                self.diags.push(Diagnostic::new(
                                    "arity",
                                    format!(
                                        "no {}-argument arm of `{}` (arms take {})",
                                        args.len(),
                                        name,
                                        known.join(", ")
                                    ),
                                    *span,
                                ));
                            }
                        }
                    }
                }
            }
            Expr::Index { base, index, .. } => {
                self.resolve_expr(base);
                self.resolve_expr(index);
            }
            Expr::Lambda { params, body, .. } => {
                let base = self.locals.len();
                let outer = std::mem::replace(&mut self.arriving, self.lambda_arrives);
                self.lambda_arrives = false;
                for (name, span) in params {
                    if name != "_" {
                        self.push_local(name, *span);
                    }
                }
                self.arriving = outer;
                self.resolve_expr(body);
                self.flush_unused(base);
            }
            Expr::BinOp { lhs, rhs, .. } | Expr::Join { lhs, rhs, .. } => {
                self.resolve_expr(lhs);
                self.resolve_expr(rhs);
            }
            Expr::Guard { cond, early, rest, .. } => {
                self.resolve_expr(cond);
                self.resolve_expr(early);
                let base = self.locals.len();
                for stmt in rest.iter() {
                    match stmt {
                        Stmt::Bind { pattern, expr } => {
                            self.resolve_expr(expr);
                            self.arriving = self.arrived(expr);
                            self.bind_pattern(pattern);
                            self.arriving = false;
                        }
                        Stmt::Expr(expr) => self.resolve_expr(expr),
                    }
                }
                self.flush_unused(base);
            }
        }
    }

    /// Whether a value came in with the function rather than being made in it.
    fn arrived(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Ident(name, ..) => self
                .locals
                .iter()
                .rev()
                .find(|l| l.name == name.as_str())
                .is_some_and(|l| l.arrived),
            Expr::Field { base, .. } | Expr::Index { base, .. } => self.arrived(base),
            Expr::Upcast { expr, .. } => self.arrived(expr),
            // What a traveling arm answers for an arrived value arrives too.
            Expr::App { head, args, .. } => match &**head {
                Expr::Ident(name, ..) => {
                    self.travels_to(name) && args.iter().any(|a| self.arrived(a))
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// A bare name nothing here declares: no local, no global this file can
    /// see, no builtin. Called on an arrived value, it names an arm the
    /// value's owner wrote, and the whole program finds it.
    fn travels_to(&self, name: &str) -> bool {
        !name.contains('/')
            && !self.globals.contains(name)
            && !name.starts_with("builtin_")
            && !self.locals.iter().any(|l| l.name == name)
    }

    /// A function the module declares, called on an arrived value: the call
    /// still reaches the module's own arms, and the arms the value's owner
    /// wrote join them unless one of the module's has the same shape.
    fn shades(&self, name: &str) -> bool {
        (self.declared.fn_arities.declares(name) || self.declared.sibling_fns.contains_key(name))
            && !self.locals.iter().any(|l| l.name == name)
    }

    fn resolve_name(&mut self, name: &str, span: Span) {
        if let Some(local) = self.locals.iter_mut().rev().find(|l| l.name == name) {
            local.used = true;
            return;
        }
        if let Some(stripped) = name.strip_prefix("builtin_") {
            // Bare only. `builtin_` is a prefix on a name a program writes for
            // itself, and a QUALIFIED name is a declaration in another module —
            // whose own name may perfectly well start with those bytes. Matching
            // the head of `builtin_shapes/circle` read it as a builtin nobody
            // has, so a module named for what it holds could be imported and
            // never used: every reference to it was refused.
            //
            // The slash is asked on the REFUSING arm rather than beside the
            // prefix, because that arm is the one a correct program never
            // reaches. Asked in front it scanned every builtin reference the
            // standard library makes, and the compile corpus read 6,347
            // instructions more for an answer only the refusal needs.
            match self.std_origin && BUILTINS.contains(&stripped) {
                true => return,
                false if BUILTINS.contains(&stripped) && in_shipped_library(self.file) => return,
                false if !name.contains('/') => {
                    self.diags.push(Diagnostic::new(
                        "name",
                        format!("`{name}` is internal to the standard library — import its module"),
                        span,
                    ));
                    return;
                }
                false => {}
            }
        }
        match self.globals.contains(name) {
            // The name resolves; nothing more to say about it here. A set of
            // which globals a file used was recorded at this line for an
            // unused-private check that has since moved to `lib::private_uses`,
            // and nothing read it after the move — a `String` per mention, for
            // a set that was dropped.
            true => {}
            false => {
                self.diags.push(Diagnostic::new(
                    "name",
                    format!("unknown name `{name}`{}", moved_name(name)),
                    span,
                ));
            }
        }
    }
}

/// A call on a value a function was handed: the name, where it stands, and for
/// a shaded call the index of its declaration.
pub type Travel = (crate::name::Name, Span, Option<usize>);

/// What a file's imports bring it: the bare names they enroll, and their types
/// under both spellings.
#[derive(Clone, Copy)]
pub struct Brought<'a> {
    pub bare: &'a HashSet<String>,
    pub types: &'a [crate::ast::TypeDecl],
}

/// Bare-enrolled imports (synthetic clones) are shadowable: a local binding
/// named like one is the local's to keep — the enrollment must never make
/// every stdlib export a forbidden binding name.
///
/// `travels` gets each call made on a value a function was handed: of a name
/// the file cannot see, which travels, or of a function the module declares,
/// which is shaded and carries the index of the declaration it sits in.
pub fn check_file_shadow(
    program: &Program,
    extern_globals: &HashSet<&str>,
    brought: Brought,
    sibling_types: &HashSet<String>,
    sibling_decls: &[&crate::ast::TypeDecl],
    sibling_fns: &HashMap<&str, (u32, bool)>,
    travels: &mut Vec<Travel>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    check_type_order(program, &mut diags);
    check_fn_order(program, &mut diags);
    check_constants(program, &mut diags);
    check_constant_cycles(program, sibling_types, &mut diags);
    check_retired_any(program, &mut diags);
    check_field_annotations(program, &mut diags);
    check_field_conflicts(program, &mut diags);
    // One set, read by the annotation walk and by the resolver. Built twice
    // it cost a second HashSet on every compile, which compile_allocs saw.
    let own_type_names: HashSet<&str> = program.types.iter().map(|t| t.name.as_str()).collect();
    // A module's files share their types, so a type the next file declares is
    // as declared as one this file does. Until 2026-09-28 only this file's
    // counted, and `p:pt` with `pt` declared beside it was refused. Asked of
    // both sets in turn rather than merged, which cost an allocation per name.
    let declared_type_names =
        TypeNames { own: &own_type_names, siblings: sibling_types, imported: brought.types };
    let imported = Imported { globals: extern_globals, enrolled: brought.bare };
    check_annotation_names(program, declared_type_names, sibling_decls, imported, &mut diags);
    let mut globals = collect_globals(program, &mut diags);
    globals.extend(extern_globals.iter().copied());
    let fn_arities = Arities::of(program);
    // A construction is positional and complete: `point 1` where `point`
    // declares two fields is the same mistake as calling a two-argument
    // function with one, and the compiler knows both counts. A typeset never
    // constructs and a subtype takes the one value it wraps, so neither is
    // entered here.
    let type_arity: crate::hash::Map<&str, (usize, Option<&str>)> = program
        .types
        .iter()
        .filter(|t| t.members.is_empty() && (t.parent.is_some() || !t.fields.is_empty()))
        .map(|t| (t.name.as_str(), (t.fields.len(), t.parent.as_deref())))
        .collect();
    let declared = Declared {
        fn_arities: &fn_arities,
        sibling_fns,
        type_arity: &type_arity,
        types: declared_type_names,
    };
    // One vector of locals for the whole file. Every body leaves it empty, and
    // a fresh one per declaration grew from nothing each time.
    let mut locals = Vec::new();
    for (index, decl) in program.fns.iter().enumerate() {
        check_fn_body_shadow(
            (index, decl),
            &globals,
            &mut diags,
            brought.bare,
            &declared,
            &mut locals,
            travels,
        );
    }
    // A binding refused for a name this file declares names the line it is
    // declared on (#2085). One declared in another file of the module is
    // named, with its file, where the module's files are checked together.
    for d in &mut diags {
        let Some(name) = d
            .message
            .strip_prefix('`')
            .and_then(|rest| rest.strip_suffix("` is already a declaration; rename the binding"))
        else {
            continue;
        };
        let at = program.fns.iter().find(|f| f.name == name).map(|f| f.span);
        let at = at.or_else(|| program.types.iter().find(|t| t.name == name).map(|t| t.span));
        if let Some(span) = at {
            d.message = format!(
                "`{name}` is already a declaration, at line {}; rename the binding",
                span.line
            );
        }
    }
    diags.sort_by_key(|d| (d.span.line, d.span.col));
    diags
}
