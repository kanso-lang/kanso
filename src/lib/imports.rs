// Imports: loading a program's dependencies, the qualified names and doors
// they open, and the checks on what an import brings in (unused imports,
// destructures of a foreign type, private uses). lib.rs reads this file with
// include!, so the items stay in the crate root and the compiler builds to
// the same instructions it did when they sat in lib.rs (kanso#1867). cargo
// fmt does not reach an included file, so CI's format job checks the files
// under src/'s subdirectories itself.

/// A shipped module: its short name and its files.
type Embedded = (&'static str, &'static [(&'static str, &'static str)]);

/// Embedded std modules load where no filesystem exists (the browser)
/// and where no lib/ ships beside the binary (installs). include_str!
/// of the same files keeps the embedded copies incapable of drifting.
/// the shipped library, embedded so the browser (no filesystem) and
/// an installed binary (no lib/ beside it) resolve the same sources
/// the checkout does. A module is its whole file set, so a
/// multi-file module lists every file.
fn embedded_module(path: &str) -> Option<Embedded> {
    match path {
        "std/render" => {
            Some(("render", &[("render.kso", include_str!("../../lib/render/render.kso"))]))
        }
        "std/list" => Some(("list", &[("list.kso", include_str!("../../lib/list/list.kso"))])),
        "std/time" => Some(("time", &[("time.kso", include_str!("../../lib/time/time.kso"))])),
        "std/io" => Some(("io", &[("io.kso", include_str!("../../lib/io/io.kso"))])),
        "std/os" => Some(("os", &[("os.kso", include_str!("../../lib/os/os.kso"))])),
        "std/text" => Some((
            "text",
            &[
                ("span.kso", include_str!("../../lib/text/span.kso")),
                ("text.kso", include_str!("../../lib/text/text.kso")),
            ],
        )),
        "std/math" => Some(("math", &[("math.kso", include_str!("../../lib/math/math.kso"))])),
        "std/bits" => Some(("bits", &[("bits.kso", include_str!("../../lib/bits/bits.kso"))])),
        "std/expect" => {
            Some(("expect", &[("expect.kso", include_str!("../../lib/expect/expect.kso"))]))
        }
        "std/spec" => Some(("spec", &[("spec.kso", include_str!("../../lib/spec/spec.kso"))])),
        "std/net" => Some(("net", &[("net.kso", include_str!("../../lib/net/net.kso"))])),
        "std/net/http" => {
            Some(("http", &[("http.kso", include_str!("../../lib/net/http/http.kso"))]))
        }
        "std/path" => Some(("path", &[("path.kso", include_str!("../../lib/path/path.kso"))])),
        "std/fiber" => Some(("fiber", &[("fiber.kso", include_str!("../../lib/fiber/fiber.kso"))])),
        "std/pool" => Some(("pool", &[("pool.kso", include_str!("../../lib/pool/pool.kso"))])),
        "std/sha256" => {
            Some(("sha256", &[("sha256.kso", include_str!("../../lib/sha256/sha256.kso"))]))
        }
        "std/p256" => Some(("p256", &[("p256.kso", include_str!("../../lib/p256/p256.kso"))])),
        "std/decimal" => {
            Some(("decimal", &[("decimal.kso", include_str!("../../lib/decimal/decimal.kso"))]))
        }
        "std/debug" => Some(("debug", &[("debug.kso", include_str!("../../lib/debug/debug.kso"))])),
        "std/base64" => {
            Some(("base64", &[("base64.kso", include_str!("../../lib/base64/base64.kso"))]))
        }
        "std/derive" => {
            Some(("derive", &[("derive.kso", include_str!("../../lib/derive/derive.kso"))]))
        }
        "std/regexp" => {
            Some(("regexp", &[("regexp.kso", include_str!("../../lib/regexp/regexp.kso"))]))
        }
        "std/json" => Some((
            "json",
            &[
                ("json.kso", include_str!("../../lib/json/json.kso")),
                ("number.kso", include_str!("../../lib/json/number.kso")),
                ("scan.kso", include_str!("../../lib/json/scan.kso")),
                ("text.kso", include_str!("../../lib/json/text.kso")),
                ("value.kso", include_str!("../../lib/json/value.kso")),
            ],
        )),
        "./hako" if HAKO_EMBEDDED.with(|c| c.get()) => Some(("hako", HAKO_FILES)),
        _ => None,
    }
}

/// Load and qualify every imported module, recursively.
///
/// Each import comes back saying what its module is known by.
fn load_dependencies(
    base: &std::path::Path,
    imports: &mut [ast::Import],
    visited: &mut crate::hash::Set<std::path::PathBuf>,
) -> Result<Loaded, String> {
    LOAD_DEPTH.with(|d| d.set(d.get() + 1));
    if LOAD_DEPTH.with(|d| d.get() == 1) {
        FILES.with(|f| f.borrow_mut().clear());
        PLACES.with(|p| p.borrow_mut().clear());
    }
    let loaded = load_dependencies_inner(base, imports, visited);
    let outermost = LOAD_DEPTH.with(|d| {
        d.set(d.get() - 1);
        d.get() == 0
    });
    if outermost {
        MODULE_CACHE.with(|c| c.borrow_mut().clear());
        MODULE_SEEN.with(|s| s.borrow_mut().clear());
        PRUNINGS.with(|p| p.borrow_mut().clear());
    }
    loaded
}

fn load_dependencies_inner(
    base: &std::path::Path,
    imports: &mut [ast::Import],
    visited: &mut crate::hash::Set<std::path::PathBuf>,
) -> Result<Loaded, String> {
    let mut dep_program = ast::Program {
        fns: Vec::new(),
        types: Vec::new(),
        imports: Vec::new(),
        reexports: Vec::new(),
        derives: Vec::new(),
        root: String::new(),
    };
    let mut exports = crate::hash::Map::default();
    let mut claims: crate::hash::Map<String, u32> = crate::hash::Map::default();
    let mut surfaced: Surfaced = crate::hash::Map::default();
    for import in imports.iter_mut() {
        let path = &import.path;
        let embedded = embedded_module(path);
        // A handed-in module: the browser has no filesystem, so a program
        // that is a library plus the entry that runs it arrives as sources
        // rather than as files. The canon's `./` is how the entry SPELLS a
        // local import; what it hands over is keyed by the module's name, so
        // the prefix comes off before the lookup.
        let local = path.strip_prefix("./").unwrap_or(path);
        let handed = HANDED_SOURCES.with(|c| c.borrow().get(local).cloned());
        if let Some(files) = handed {
            LOADED_ELSEWHERE.with(|c| c.set(true));
            import.known = known_as(import, std::path::Path::new(local));
            let qual = import.qual();
            if let (Some(_), [(name, held)]) = (ast::file_named(path), files.as_slice()) {
                let mut dep = file_module(import, name, held.as_bytes().to_vec());
                qualify(&mut dep, qual, &mut exports, &mut claims, &mut surfaced);
                dep_program.fns.extend(dep.fns);
                continue;
            }
            let borrowed: Vec<(&str, &str)> =
                files.iter().map(|(n, s)| (n.as_str(), s.as_str())).collect();
            let mut dep =
                compile_module_inner(std::path::Path::new(local), false, visited, Some(&borrowed))?;
            qualify(&mut dep, qual, &mut exports, &mut claims, &mut surfaced);
            dep_program.types.extend(dep.types);
            dep_program.fns.extend(dep.fns);
            continue;
        }
        if let Some((short, files)) = embedded {
            // a module importing itself compiles a second copy, so every type
            // gets a twin and a constructor pattern stops matching values the
            // other half built — a confusing failure a long way from here.
            // An entry file is not a member, so its import of the module
            // beside it is the ordinary case.
            if !ENTRY_COMPILE.with(|c| c.get()) && base.file_name().is_some_and(|n| n == short) {
                return Err(format!(
                    "error: a module cannot import itself — `{path}` is this \
                     module, and the second copy's types would not match this \
                     one's\n"
                ));
            }
            let qualified: Vec<(String, String)> =
                files.iter().map(|(n, s)| (format!("{path}/{n}"), s.to_string())).collect();
            let borrowed: Vec<(&str, &str)> =
                qualified.iter().map(|(n, s)| (n.as_str(), s.as_str())).collect();
            let shipped = path.starts_with("std/");
            let outer = SHIPPED_STD.with(|c| c.replace(shipped));
            let compiled =
                compile_module_inner(std::path::Path::new(path), false, visited, Some(&borrowed));
            SHIPPED_STD.with(|c| c.set(outer));
            let mut dep = compiled?;
            import.known = known_as(import, std::path::Path::new(path));
            qualify(&mut dep, import.qual(), &mut exports, &mut claims, &mut surfaced);
            dep_program.types.extend(dep.types);
            dep_program.fns.extend(dep.fns);
            continue;
        }
        if path == "std/random" {
            return Err("error: `std/random` moved — `random` lives in `std/math`
"
            .to_string());
        }
        LOADED_ELSEWHERE.with(|c| c.set(true));
        let dep_dir = resolve_import(base, path)?;
        let place = std::fs::canonicalize(&dep_dir).ok();
        import.known = known_as(import, place.as_deref().unwrap_or(&dep_dir));
        let qual = import.qual();
        if ast::file_named(path).is_some() && dep_dir.is_file() && names_a_file(&dep_dir) {
            let name = shown(&dep_dir);
            let held = std::fs::read(&dep_dir)
                .map_err(|io| format!("error: cannot read {name}: {io}\n"))?;
            let mut dep = file_module(import, &name, held);
            qualify(&mut dep, qual, &mut exports, &mut claims, &mut surfaced);
            dep_program.fns.extend(dep.fns);
            continue;
        }
        // importing one's own module compiles a second copy of it, so every
        // type gets a twin and a constructor pattern stops matching values
        // built by the other half — a confusing failure a long way from here
        let same = !ENTRY_COMPILE.with(|c| c.get())
            && place.zip(std::fs::canonicalize(base).ok()).is_some_and(|(a, b)| a == b);
        if same {
            return Err(format!(
                "error: a module cannot import itself — `{path}` resolves to \
                 this module, and the second copy's types would not match \
                 this one's\n"
            ));
        }
        let mut dep = compile_module_inner(&dep_dir, false, visited, None)?;
        qualify(&mut dep, qual, &mut exports, &mut claims, &mut surfaced);
        dep_program.types.extend(dep.types);
        dep_program.fns.extend(dep.fns);
    }
    // a rename replaces that token's spellings: bare `yours` and
    // `qual/yours` enroll, bare `theirs` never does — the qualified
    // original stays, because the qualified spelling is permanent identity
    let renamed: crate::hash::Set<String> = imports
        .iter()
        .flat_map(|import| {
            let qual = import.qual().to_string();
            import
                .renames
                .iter()
                .filter(|(theirs, _)| {
                    let too = |i: &ast::Import| i.renames.iter().any(|(t, _)| t == theirs);
                    imports.iter().filter(|i| i.qual() == qual).all(too)
                })
                .map(|(theirs, _)| ast::qualified(&qual, theirs))
                .collect::<Vec<_>>()
        })
        .collect();
    enroll_bare(&mut dep_program, &exports, &renamed);
    for import in imports.iter() {
        let qual = import.qual().to_string();
        for (theirs, yours) in &import.renames {
            let qualified = ast::qualified(&qual, theirs);
            let mut found = false;
            let mut clones = Vec::new();
            for f in &dep_program.fns {
                if f.name == qualified {
                    for spelling in [yours.clone(), ast::qualified(&qual, yours)] {
                        let mut c = f.clone();
                        c.name = spelling;
                        c.synthetic = true;
                        clones.push(c);
                    }
                    found = true;
                }
            }
            dep_program.fns.extend(clones);
            let mut tclones = Vec::new();
            for t in &dep_program.types {
                if t.name == qualified {
                    for spelling in [yours.clone(), ast::qualified(&qual, yours)] {
                        let mut c = t.clone();
                        c.name = spelling;
                        c.synthetic = true;
                        c.origin = Some(t.origin.clone().unwrap_or_else(|| t.name.clone()));
                        tclones.push(c);
                    }
                    found = true;
                }
            }
            dep_program.types.extend(tclones);
            if !found {
                let why = not_text(&qualified);
                return Err(format!(
                    "error: `{}` exports no `{theirs}` to rename{why}\n",
                    import.path
                ));
            }
        }
    }
    collapse_diamonds(&mut dep_program);
    Ok((dep_program, exports, surfaced))
}

/// The modules of this load, by where each lives, with the name each is known
/// by, and how many there are of each name.
#[derive(Default)]
struct Places {
    known: crate::hash::Map<std::path::PathBuf, String>,
    of_a_name: crate::hash::Map<String, u32>,
}

impl Places {
    fn clear(&mut self) {
        self.known.clear();
        self.of_a_name.clear();
    }

    /// The name of the module at `place`: the last word of its path, which
    /// the first module of a name has to itself. The compiler writes calls
    /// into the shipped library by name, so a shipped module's is its own
    /// whether or not the program imports it.
    fn name(&mut self, last: &str, place: &std::path::Path) -> &str {
        if !self.known.contains_key(place) {
            let shipped = SHIPPED_MODULES.iter().any(|path| ast::bare_name(path) == last);
            let n = self.of_a_name.entry(last.to_string()).or_insert(u32::from(shipped));
            *n += 1;
            self.known.insert(place.to_path_buf(), ast::numbered(last, *n));
        }
        &self.known[place]
    }
}

thread_local! {
    static PLACES: std::cell::RefCell<Places> = std::cell::RefCell::new(Places::default());
}

/// What the module an import reaches is known by, or `None` where that is the
/// word the import writes already.
///
/// A module used to be known by whatever word its importer wrote. Two folders
/// called `sub` were one module, whose functions answered for each other, and
/// one folder imported under an alias was two, whose types did not match
/// (#2636).
fn known_as(import: &ast::Import, place: &std::path::Path) -> Option<String> {
    if import.path.starts_with("std/") {
        let last = import.path_name();
        return (last != import.word()).then(|| last.to_string());
    }
    // A folder or a file may be called what no name in a program can be, and a
    // character `used_quals` reads as the end of a name is put aside.
    let named = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.');
    let plain = |c: char| if named(c) { c } else { '_' };
    let last: String = import.path_name().chars().map(plain).collect();
    PLACES.with(|p| {
        let mut places = p.borrow_mut();
        let known = places.name(&last, place);
        (known != import.word()).then(|| known.to_string())
    })
}

/// Whether a resolved import is a file that is not kanso source.
fn names_a_file(at: &std::path::Path) -> bool {
    at.extension().is_none_or(|e| e != "kso")
}

/// The module a file is imported as (#2624): `text`, where the file is UTF-8,
/// and `bytes`. Both are constants, and the emitter writes a run of bytes
/// once, so a program that uses the two holds the file once.
fn file_module(import: &ast::Import, file: &str, held: Vec<u8>) -> ast::Program {
    let constant = |name: &str, value: ast::Expr| ast::FnDecl {
        name: name.to_string(),
        is_pub: true,
        written_pub: true,
        span: diag::Span::at(1, 1),
        params: Vec::new(),
        body: vec![ast::Stmt::Expr(value)],
        file: ast::unstamped(),
        synthetic: false,
        shades: None,
    };
    let mut fns = Vec::new();
    let text = std::str::from_utf8(&held);
    FILES.with(|f| {
        f.borrow_mut().push(ImportedFile {
            word: import.qual().to_string(),
            path: import.path.clone(),
            is_text: text.is_ok(),
        })
    });
    if let Ok(text) = text {
        let parts = vec![ast::TemplatePart::Lit(text.to_string())];
        fns.push(constant("text", ast::Expr::Str(parts, import.span)));
    }
    fns.push(constant("bytes", ast::Expr::Bytes(held.into(), import.span)));
    let mut program = ast::Program {
        fns,
        types: Vec::new(),
        imports: Vec::new(),
        reexports: Vec::new(),
        derives: Vec::new(),
        root: String::new(),
    };
    stamp_file(&mut program, file);
    program
}

/// A file some module of this load imports.
struct ImportedFile {
    /// The word its names are written after.
    word: String,
    /// The path it was imported by.
    path: String,
    is_text: bool,
}

thread_local! {
    static FILES: std::cell::RefCell<Vec<ImportedFile>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Why a name an imported file would have had is missing, or nothing.
fn not_text(name: &str) -> String {
    let (word, base) = ast::split_qual(name).map_or((None, name), |(w, b)| (Some(w), b));
    if base != "text" {
        return String::new();
    }
    FILES.with(|f| {
        let files = f.borrow();
        let asked = files.iter().find(|f| !f.is_text && word.is_none_or(|w| w == f.word));
        asked.map_or_else(String::new, |f| {
            format!(" — `{}` is not UTF-8 text, so it has `bytes` and no `text`", f.path)
        })
    })
}

/// A re-export is a use of the import it names.
///
/// A module whose only reason for an import is putting its names back on the
/// surface had that import read as unused, and no spelling would have
/// satisfied the check — the re-export line is the use, and it names the
/// export rather than the module.
fn mark_reexport_quals(
    program: &ast::Program,
    surfaces: impl Fn(&str) -> bool,
    quals: &mut crate::hash::Set<String>,
) {
    for import in &program.imports {
        let qual = import.qual().to_string();
        let named = program
            .reexports
            .iter()
            .any(|re| re.name == qual || surfaces(&ast::qualified(&qual, &re.name)));
        if named {
            quals.insert(qual);
        }
    }
}

/// The qualified door onto a re-exported name.
///
/// A re-export keeps the spelling its owner gave it — geo's rename of list's
/// `sort` is `list/order` — so `order` resolves where `geo/order` names
/// nothing, and a module's own pub gets both doors. The door is a second
/// spelling for one declaration, resolved to the name its owner gave it. A
/// clone would mint a second instance, which gavel 51 forbids.
///
/// Opened only where the qualified spelling is free and one declaration
/// answers it. A module that declares its own `select` beside an import's
/// already owns `mod/select`, and two re-exports landing on one bare name
/// leave the caller nothing to choose between.
fn open_qualified_doors(
    program: &mut ast::Program,
    surfaced: &Surfaced,
    exports: &crate::hash::Map<String, bool>,
) {
    let mut doors = crate::hash::Map::default();
    for (bare, by_qual) in surfaced {
        for (qual, owners) in by_qual {
            let door = ast::qualified(qual, bare);
            // Only a name that answers blocks the door. A dependency's bare
            // enrolment demotes when the module's own surface is drawn, so
            // `mid/blank` exists and is private long before `mid` re-exports
            // `blank` — and what the module published is what the caller
            // asked for.
            if exports.get(&door) == Some(&true) {
                continue;
            }
            let mut answering = owners.iter();
            let (Some(owner), None) = (answering.next(), answering.next()) else {
                continue;
            };
            doors.insert(door, format!("{owner}/{bare}"));
        }
    }
    if doors.is_empty() {
        return;
    }
    for ty in &mut program.types {
        if let Some(parent) = &mut ty.parent {
            door_type(parent, &doors);
        }
        for member in &mut ty.members {
            door_type(member, &doors);
        }
        for (_, members, _) in &mut ty.fields {
            for member in members {
                door_type(member, &doors);
            }
        }
    }
    for decl in &mut program.fns {
        for p in &mut decl.params {
            door_pattern(p, &doors);
        }
        for stmt in &mut decl.body {
            if let ast::Stmt::Bind { pattern, .. } = stmt {
                door_pattern(pattern, &doors);
            }
            door_stmt(stmt, &doors);
            alias_stmt(stmt, &Aliasing { to: &doors, except: &[] }, &mut Rewrites::default());
        }
    }
}

fn door_type(ty: &mut String, doors: &crate::hash::Map<String, String>) {
    if let Some(owner) = doors.get(ty.as_str()) {
        *ty = owner.clone();
    }
}

/// `(v):ty` names a type where nothing else in an expression does.
fn door_stmt(stmt: &mut ast::Stmt, doors: &crate::hash::Map<String, String>) {
    match stmt {
        ast::Stmt::Bind { expr, .. } | ast::Stmt::Expr(expr) => door_expr(expr, doors),
    }
}

fn door_expr(e: &mut ast::Expr, doors: &crate::hash::Map<String, String>) {
    if let ast::Expr::Upcast { ty, .. } = e {
        door_type(ty, doors);
    }
    for_each_child_mut(e, &mut |child| door_expr(child, doors));
}

/// A type is named in patterns as well as in expressions, and the door has to
/// answer in both or an arm matches a spelling its caller cannot write.
fn door_pattern(p: &mut ast::Pattern, doors: &crate::hash::Map<String, String>) {
    match p {
        // A user's nullary type parses as a binding — the parser reserves
        // `Nullary` for the built-in names — and only a type can carry a
        // qualifier, because a bound name is always bare.
        ast::Pattern::Var(ty, _) => {
            if let Some(owner) = doors.get(ty.as_str()) {
                *ty = Name::new(owner);
            }
        }
        ast::Pattern::Ctor { ty, fields, .. } => {
            if let Some(owner) = doors.get(ty.as_str()) {
                *ty = Name::new(owner);
            }
            for f in fields {
                door_pattern(f, doors);
            }
        }
        ast::Pattern::Annotated { ty, .. } => {
            if let Some(owner) = doors.get(ty.as_str()) {
                *ty = Name::new(owner);
            }
        }
        _ => {}
    }
}

/// Bare uses count too: a bare `select` that any import exports marks that
/// import used — the bare overload space makes spelling optional, not the
/// dependency.
fn mark_bare_quals(
    program: &ast::Program,
    surfaced: &Surfaced,
    quals: &mut crate::hash::Set<String>,
) {
    // An import the program already names by its qualifier needs no second
    // use, and in most files every import is one.
    let qual_of = |i: &ast::Import| i.qual().to_string();
    let open: crate::hash::Set<String> =
        program.imports.iter().map(qual_of).filter(|qual| !quals.contains(qual)).collect();
    if open.is_empty() {
        return;
    }
    // The walk marks the names one of those imports exports and its renames,
    // and skips every other name it meets.
    let mut asked: crate::hash::Set<&str> = crate::hash::Set::default();
    for (name, quals_for) in surfaced {
        if quals_for.keys().any(|qual| open.contains(qual)) {
            asked.insert(name.as_str());
        }
    }
    for import in &program.imports {
        for (_, yours) in &import.renames {
            asked.insert(yours.as_str());
        }
    }
    // Borrowed from the program: this walks every expression of every
    // declaration and used to keep a `String` per bare identifier OCCURRENCE,
    // for a set that is asked two questions below and dropped.
    let mut bare: crate::hash::Set<&str> = crate::hash::Set::default();
    // A name bound where it is said is that binding and no import's, whatever
    // it is spelled, so `bound` holds the asked names in reach.
    fn bind<'a>(p: &'a ast::Pattern, asked: &crate::hash::Set<&str>, bound: &mut Vec<&'a str>) {
        check::for_each_param_name(p, &mut |name| {
            if asked.contains(name) {
                bound.push(name);
            }
        });
    }
    fn stmts<'a>(
        body: &'a [ast::Stmt],
        asked: &crate::hash::Set<&str>,
        bound: &mut Vec<&'a str>,
        bare: &mut crate::hash::Set<&'a str>,
    ) {
        for stmt in body {
            let (ast::Stmt::Bind { expr, .. } | ast::Stmt::Expr(expr)) = stmt;
            collect(expr, asked, bound, bare);
            if let ast::Stmt::Bind { pattern, .. } = stmt {
                typed(pattern, asked, bare);
                bind(pattern, asked, bound);
            }
        }
    }
    fn collect<'a>(
        e: &'a ast::Expr,
        asked: &crate::hash::Set<&str>,
        bound: &mut Vec<&'a str>,
        bare: &mut crate::hash::Set<&'a str>,
    ) {
        // `&select` names the import the way `select` does; the sigil holds
        // the name rather than changing it. Left out, a file whose only use of
        // an import was a held name could not be written at all: drop the
        // import and the name does not resolve, keep it and this reads it as
        // unused.
        if let ast::Expr::Ident(name, _, _) | ast::Expr::Partial(name, _) = e {
            let name = name.as_str();
            if !ast::has_slash(name) && asked.contains(name) && !bound.contains(&name) {
                bare.insert(name);
            }
        }
        let outside = bound.len();
        match e {
            ast::Expr::Lambda { params, body, .. } => {
                let names = params.iter().map(|(name, _)| name.as_str());
                bound.extend(names.filter(|name| asked.contains(name)));
                collect(body, asked, bound, bare);
            }
            ast::Expr::Block(body, _) => stmts(body, asked, bound, bare),
            ast::Expr::Guard { cond, early, rest, .. } => {
                collect(cond, asked, bound, bare);
                collect(early, asked, bound, bare);
                stmts(rest, asked, bound, bare);
            }
            _ => for_each_child(e, |child| collect(child, asked, bound, bare)),
        }
        bound.truncate(outside);
    }
    // A type in a pattern names its import as a call of a function does.
    fn typed<'a>(
        p: &'a ast::Pattern,
        asked: &crate::hash::Set<&str>,
        bare: &mut crate::hash::Set<&'a str>,
    ) {
        let (ast::Pattern::Annotated { ty, .. } | ast::Pattern::Ctor { ty, .. }) = p else {
            return;
        };
        bare.extend(ty.split(['[', ']', ' ']).filter(|name| asked.contains(name)));
        if let ast::Pattern::Ctor { fields, .. } = p {
            fields.iter().for_each(|f| typed(f, asked, bare));
        }
    }
    let mut bound = Vec::new();
    for decl in &program.fns {
        decl.params.iter().for_each(|p| {
            typed(p, &asked, &mut bare);
            bind(p, &asked, &mut bound);
        });
        stmts(&decl.body, &asked, &mut bound, &mut bare);
        bound.clear();
    }
    // The qualifier is asked for, never parsed out of the name. A re-export
    // keeps the spelling its owner gave it — geo's rename of list's `sort` is
    // `list/order` — so reading the first segment credits `list` for an import
    // the caller wrote as `geo`, and the caller's import then reads as unused.
    for (name, quals_for) in surfaced {
        if bare.contains(name.as_str()) {
            quals.extend(quals_for.keys().cloned());
        }
    }
    for import in &program.imports {
        if import.renames.iter().any(|(_, yours)| bare.contains(yours.as_str())) {
            quals.insert(qual_of(import));
        }
    }
}

/// Every module qualifier the program references: `json/decode` marks
/// `json` as used, in expressions, patterns, and typeset members alike.
fn used_quals(program: &ast::Program, quals: &mut crate::hash::Set<String>) {
    // A TYPE NAME IS NOT ALWAYS ONE NAME. `<os/process>effect`, `map[string
    // os/process]` and `[]os/process` each carry a qualified name inside a
    // shell, and splitting the whole spelling at its first slash reads `<os`
    // or `map[string os` as the qualifier -- a name no import can match, so
    // the file is refused for borrowing an import it wrote and the import
    // itself reads as unused. Every run of name characters is a name, and the
    // ones holding a slash are the qualified ones.
    fn mark(name: &str, quals: &mut crate::hash::Set<String>) {
        // Every identifier in every body reaches this, so the common name --
        // one holding no slash, and so no qualifier anywhere inside it --
        // answers on one scan and never builds the iterator below.
        if !name.contains('/') {
            return;
        }
        for part in name.split(|c: char| {
            !(c.is_ascii_alphanumeric() || matches!(c, '_' | '/' | '-' | '.' | ast::BARE_MARK))
        }) {
            if let Some((qual, _)) = ast::split_module(part) {
                quals.insert(qual.to_string());
            }
        }
    }
    fn walk_pattern(p: &ast::Pattern, quals: &mut crate::hash::Set<String>) {
        match p {
            ast::Pattern::Ctor { ty, fields, .. } => {
                mark(ty, quals);
                for f in fields {
                    walk_pattern(f, quals);
                }
            }
            ast::Pattern::Annotated { ty, .. } => mark(ty, quals),
            _ => {}
        }
    }
    fn walk_expr(e: &ast::Expr, quals: &mut crate::hash::Set<String>) {
        match e {
            // `&shapes/make` names the module the way a call does: the sigil
            // holds the name rather than changing it.
            ast::Expr::Ident(name, _, _) | ast::Expr::Partial(name, _) => mark(name, quals),
            // `(x):shapes/num` names `shapes` exactly the way an annotation
            // does. Left out, an import whose only use is a widening target
            // reads as unused and the file cannot be written at all: drop the
            // import and the type does not resolve, keep it and this refuses.
            ast::Expr::Upcast { ty, .. } => mark(ty, quals),
            _ => {}
        }
        for_each_child(e, |child| walk_expr(child, quals));
    }
    for ty in &program.types {
        for named in ty.parent.iter().chain(&ty.members) {
            mark(named, quals);
        }
        for (_, members, _) in &ty.fields {
            for member in members {
                mark(member, quals);
            }
        }
    }
    for f in &program.fns {
        for p in &f.params {
            walk_pattern(p, quals);
        }
        for stmt in &f.body {
            match stmt {
                ast::Stmt::Bind { expr, pattern } => {
                    walk_pattern(pattern, quals);
                    walk_expr(expr, quals);
                }
                ast::Stmt::Expr(e) => walk_expr(e, quals),
            }
        }
    }
}

/// An import no qualified name ever touches.
fn unused_imports(
    imports: &[ast::Import],
    quals: &crate::hash::Set<String>,
) -> Vec<diag::Diagnostic> {
    imports
        .iter()
        .filter(|i| {
            let qual = i.qual().to_string();
            !quals.contains(&qual)
        })
        .map(|i| diag::Diagnostic::new("unused", format!("unused import \"{}\"", i.path), i.span))
        .collect()
}

/// A positional read into a foreign type. Naming a foreign type (annotation,
/// nullary arm) is free; opening its structure is the owner's privilege.
fn foreign_destructures(program: &ast::Program, diags: &mut Vec<diag::Diagnostic>) {
    fn walk(p: &ast::Pattern, diags: &mut Vec<diag::Diagnostic>, span: diag::Span) {
        if let ast::Pattern::Ctor { ty, fields, .. } = p {
            if ast::has_slash(ty) && !fields.is_empty() {
                diags.push(diag::Diagnostic::new(
                    "opacity",
                    format!(
                        "`{ty}` is foreign — its structure does not cross an \
                         import; use its module's pub operations"
                    ),
                    span,
                ));
                return;
            }
            for f in fields {
                walk(f, diags, span);
            }
        }
    }
    for decl in &program.fns {
        for p in &decl.params {
            walk(p, diags, decl.span);
        }
        for stmt in &decl.body {
            if let ast::Stmt::Bind { pattern, expr } = stmt {
                walk(pattern, diags, *expr_span(expr));
            }
        }
    }
}

fn expr_span(e: &ast::Expr) -> &diag::Span {
    match e {
        ast::Expr::Partial(_, s) => s,
        ast::Expr::Guard { span: s, .. }
        | ast::Expr::Ident(_, s, _)
        | ast::Expr::App { span: s, .. }
        | ast::Expr::Index { span: s, .. }
        | ast::Expr::BinOp { span: s, .. }
        | ast::Expr::Join { span: s, .. }
        | ast::Expr::Block(_, s)
        | ast::Expr::Lambda { span: s, .. }
        | ast::Expr::List(_, s)
        | ast::Expr::MapLit(_, s)
        | ast::Expr::Str(_, s)
        | ast::Expr::Int(_, s)
        | ast::Expr::Float(_, s)
        | ast::Expr::Bytes(_, s) => s,
        ast::Expr::Field { span: s, .. } => s,
        ast::Expr::Upcast { span: s, .. } => s,
    }
}

/// What a file's imports brought it: which of their names are `pub`, and the
/// bare names their surfaces hand over.
#[derive(Clone, Copy)]
struct Dependencies<'a> {
    exports: &'a crate::hash::Map<String, bool>,
    surfaced: &'a Surfaced,
}

/// Reads a file's words for its modules as the modules they name.
///
/// A file writes `b/made` after `import b "../box"`, and `sub/made` for
/// whichever `sub` it imported. Every reader after this one compares names,
/// so each reference is given the name its module has in the program, and the
/// file's imports remember both. Two modules one file calls by one word are
/// refused, because nothing in the file says which of them it means.
fn speak_as_loaded(
    program: &mut ast::Program,
    loaded: &[ast::Import],
    file: &str,
    source: &str,
) -> Result<(), String> {
    for import in &mut program.imports {
        if let Some(theirs) = loaded.iter().find(|i| i.path == import.path) {
            let known = theirs.qual();
            import.known = (known != import.word()).then(|| known.to_string());
        }
    }
    let mut clashes = Vec::new();
    let mut named: crate::hash::Map<String, String> = crate::hash::Map::default();
    for (at, import) in program.imports.iter().enumerate() {
        let earlier = program.imports[..at]
            .iter()
            .find(|i| i.word() == import.word() && i.qual() != import.qual());
        if let Some(earlier) = earlier {
            clashes.push(one_word_for_two(earlier, import));
        }
        if let Some(known) = &import.known {
            named.insert(import.word().to_string(), known.clone());
        }
    }
    // A test file is loaded with the module beside it, which it never wrote an
    // import for and calls by its folder's name. Its own imports come first.
    for import in loaded {
        let Some(known) = &import.known else { continue };
        if !program.imports.iter().any(|i| i.word() == import.word()) {
            named.insert(import.word().to_string(), known.clone());
        }
    }
    if !clashes.is_empty() {
        return Err(diag::render(&clashes, file, source));
    }
    if !named.is_empty() {
        rename_modules(program, &named);
    }
    Ok(())
}

/// Two imports whose names would be written after one word. `index.html`
/// beside `index.css` is an ordinary pair, and so are two folders called
/// `sub`; each needs a word of its own in the file that has both.
fn one_word_for_two(earlier: &ast::Import, import: &ast::Import) -> diag::Diagnostic {
    let extension = ast::file_named(&import.path).or_else(|| ast::file_named(&earlier.path));
    let folder = || {
        let mut above = import.path.rsplit('/').skip(1);
        above.find(|part| part.starts_with(|c: char| c.is_ascii_lowercase()))
    };
    let word = match (extension, folder()) {
        (Some(kind), _) if kind != import.word() => kind.to_string(),
        (None, Some(folder)) => format!("{folder}_{}", import.word()),
        _ => format!("my_{}", import.word()),
    };
    let message = format!(
        "`{}` names both \"{}\" and \"{}\" — give one a word of its own: `import {word} \"{}\"`",
        import.word(),
        earlier.path,
        import.path,
        import.path
    );
    diag::Diagnostic::new("import", message, import.span)
}

/// Rewrites the module every qualified name in `program` is written after,
/// where `named` gives it another. The program's own declarations are bare.
fn rename_modules(program: &mut ast::Program, named: &crate::hash::Map<String, String>) {
    for re in &mut program.reexports {
        if let Some(known) = named.get(&re.name) {
            re.name = known.clone();
        }
    }
    for d in &mut program.derives {
        rename_module(&mut d.name, named);
    }
    for ty in &mut program.types {
        rename_module(&mut ty.name, named);
        ty.origin.iter_mut().chain(&mut ty.parent).for_each(|n| rename_module(n, named));
        ty.members.iter_mut().for_each(|n| rename_module(n, named));
        for (_, members, _) in &mut ty.fields {
            members.iter_mut().for_each(|n| rename_module(n, named));
        }
    }
    for f in &mut program.fns {
        rename_module(&mut f.name, named);
        f.params.iter_mut().for_each(|p| rename_in_pattern(p, named));
        f.body.iter_mut().for_each(|st| rename_in_stmt(st, named));
        for (_, name) in f.shades.iter_mut().flat_map(|s| s.iter_mut()) {
            rename_name(name, named);
        }
    }
}

/// One name, or each one inside a shape such as `[]b/box`.
fn rename_module(name: &mut String, named: &crate::hash::Map<String, String>) {
    if !ast::has_slash(name) {
        return;
    }
    let mut out = String::with_capacity(name.len());
    for part in name.split_inclusive(['[', ']', ' ', '<', '>']) {
        let known = ast::split_module(part).and_then(|(module, _)| named.get(module));
        match (known, ast::split_module(part)) {
            (Some(known), Some((_, rest))) => out.push_str(&ast::qualified(known, rest)),
            _ => out.push_str(part),
        }
    }
    *name = out;
}

fn rename_name(name: &mut Name, named: &crate::hash::Map<String, String>) {
    if ast::has_slash(name.as_str()) {
        let mut written = name.to_string();
        rename_module(&mut written, named);
        *name = Name::new(&written);
    }
}

fn rename_in_stmt(stmt: &mut ast::Stmt, named: &crate::hash::Map<String, String>) {
    match stmt {
        ast::Stmt::Bind { pattern, expr } => {
            rename_in_pattern(pattern, named);
            rename_in_expr(expr, named);
        }
        ast::Stmt::Expr(expr) => rename_in_expr(expr, named),
    }
}

fn rename_in_expr(e: &mut ast::Expr, named: &crate::hash::Map<String, String>) {
    match e {
        ast::Expr::Ident(name, _, _) | ast::Expr::Partial(name, _) => rename_name(name, named),
        ast::Expr::Upcast { ty, .. } => rename_module(ty, named),
        ast::Expr::Guard { rest, .. } => rest.iter_mut().for_each(|st| rename_patterns(st, named)),
        ast::Expr::Block(body, _) => body.iter_mut().for_each(|st| rename_patterns(st, named)),
        _ => {}
    }
    for_each_child_mut(e, &mut |child| rename_in_expr(child, named));
}

/// The pattern a statement inside an expression binds: the walk over an
/// expression's children reaches the value and leaves the pattern.
fn rename_patterns(stmt: &mut ast::Stmt, named: &crate::hash::Map<String, String>) {
    if let ast::Stmt::Bind { pattern, .. } = stmt {
        rename_in_pattern(pattern, named);
    }
}

fn rename_in_pattern(p: &mut ast::Pattern, named: &crate::hash::Map<String, String>) {
    match p {
        ast::Pattern::Var(name, _) | ast::Pattern::Nullary(name, _) => rename_name(name, named),
        ast::Pattern::Annotated { ty, .. } => rename_name(ty, named),
        ast::Pattern::Ctor { ty, fields, .. } => {
            rename_name(ty, named);
            fields.iter_mut().for_each(|f| rename_in_pattern(f, named));
        }
        _ => {}
    }
}

/// The dependencies as the entry's own words name them, for its derivations,
/// which write kanso from the names they are shown. `None` where every module
/// is known by the entry's word already.
fn in_the_entrys_words(
    deps: &ast::Program,
    exports: &crate::hash::Map<String, bool>,
    loaded: &[ast::Import],
) -> Option<(ast::Program, crate::hash::Map<String, bool>)> {
    let mut named = crate::hash::Map::default();
    for import in loaded {
        if let Some(known) = &import.known {
            // Another module may be known by that word, and takes this one's.
            named.insert(known.clone(), import.word().to_string());
            named.entry(import.word().to_string()).or_insert_with(|| known.clone());
        }
    }
    if named.is_empty() {
        return None;
    }
    let mut deps = deps.clone();
    rename_modules(&mut deps, &named);
    let mut spelled = crate::hash::Map::default();
    for (name, open) in exports {
        let mut name = name.clone();
        rename_module(&mut name, &named);
        spelled.insert(name, *open);
    }
    Some((deps, spelled))
}

/// Complaints about a file, in the words the file has for its modules.
fn in_the_files_words(diags: &mut [diag::Diagnostic], imports: &[ast::Import], file: &str) {
    for import in imports {
        let Some(known) = import.known.as_deref().map(ast::spoken) else { continue };
        let taken = imports.iter().any(|i| i.word() == known);
        if taken || known == import.word() {
            continue;
        }
        let here = |d: &&mut diag::Diagnostic| d.file.as_deref().is_none_or(|f| f == file);
        for d in diags.iter_mut().filter(here) {
            for end in ["/", "`"] {
                let theirs = format!("`{known}{end}");
                if d.message.contains(&theirs) {
                    d.message = d.message.replace(&theirs, &format!("`{}{end}", import.word()));
                }
            }
        }
    }
}

/// Whether a file uses every import it wrote, and only the names each one
/// offers. `written` is the import list to hold the file to where it is not
/// the program's own, and `quals` the qualifiers its text already used.
fn check_imports(
    program: &mut ast::Program,
    written: Option<&[ast::Import]>,
    mut quals: crate::hash::Set<String>,
    brought: Dependencies<'_>,
    drop_unused: bool,
    file: &str,
    source: &str,
) -> Result<(), String> {
    let Dependencies { exports, surfaced } = brought;
    mark_bare_quals(program, surfaced, &mut quals);
    mark_reexport_quals(program, |name| exports.contains_key(name), &mut quals);
    let mut diags = unused_imports(written.unwrap_or(&program.imports), &quals);
    // After the import is credited and before the surface is judged: the door
    // resolves to the owner's spelling, so crediting that owner would leave
    // the import the caller wrote reading as unused, and asking whether
    // `geo/order` is pub would ask it of a name nothing declares.
    open_qualified_doors(program, surfaced, exports);
    for decl in &program.fns {
        private_uses(decl, exports, &mut diags);
    }
    foreign_destructures(program, &mut diags);
    refuse(diags, &program.imports, drop_unused, file, source)
}

/// One file's rules, held against the names its dependencies declare. The
/// merged checks come after, once the two programs are one: a rule about the
/// order of a file never reaches across a module boundary.
fn check_beside(
    program: &mut ast::Program,
    deps: &ast::Program,
    drop_unused: bool,
    file: &str,
    source: &str,
) -> Result<(), String> {
    let extern_globals = check::declared_names(deps);
    let shadowable: crate::hash::Set<String> = deps
        .fns
        .iter()
        .filter(|d| d.synthetic)
        .map(|d| d.name.clone())
        .chain(deps.types.iter().filter(|t| t.synthetic).map(|t| t.name.clone()))
        .collect();
    let mut all_markers = check::marker_names(program);
    let own = check::declared_names(program);
    all_markers.extend(check::marker_names(deps).into_iter().filter(|m| !own.contains(m.as_str())));
    let mut all_type_names: crate::hash::Set<String> =
        program.types.iter().map(|t| t.name.clone()).collect();
    all_type_names.extend(deps.types.iter().map(|t| t.name.clone()));
    let mut diags = check::resolve_markers(program, &all_markers);
    diags.extend(check::check_typesets(program, &all_type_names, &Default::default()));
    let mut travels = Vec::new();
    diags.extend(check::check_file_shadow(
        program,
        &extern_globals,
        check::Brought { bare: &shadowable, types: &deps.types },
        &Default::default(),
        &[],
        &Default::default(),
        &mut travels,
    ));
    refuse(diags, &program.imports, drop_unused, file, source)?;
    rename_travels(program, &travels);
    Ok(())
}

/// The complaints in the order of the file, or nothing to say. A prompt drops
/// the ones about a name nobody used: its next line may use it.
fn refuse(
    mut diags: Vec<diag::Diagnostic>,
    imports: &[ast::Import],
    drop_unused: bool,
    file: &str,
    source: &str,
) -> Result<(), String> {
    if drop_unused {
        diags.retain(|d| d.kind != "unused");
    }
    if diags.is_empty() {
        return Ok(());
    }
    in_the_files_words(&mut diags, imports, file);
    diags.sort_by_key(|d| (d.span.line, d.span.col));
    Err(diag::render(&diags, file, source))
}

/// A qualified reference to a name its module did not mark pub, in a body or
/// as the type an arm is written for.
fn private_uses(
    decl: &ast::FnDecl,
    exports: &crate::hash::Map<String, bool>,
    diags: &mut Vec<diag::Diagnostic>,
) {
    fn ask(
        name: &str,
        span: diag::Span,
        exports: &crate::hash::Map<String, bool>,
        diags: &mut Vec<diag::Diagnostic>,
    ) {
        if let Some(false) = exports.get(name) {
            let (module, base) = ast::split_qual(name).unwrap_or(("", name));
            let private = format!(
                "`{base}` is private to module `{module}` — only pub names cross an import"
            );
            diags.push(diag::Diagnostic::new("opacity", private, span));
        }
    }
    fn walk(
        e: &ast::Expr,
        exports: &crate::hash::Map<String, bool>,
        diags: &mut Vec<diag::Diagnostic>,
    ) {
        if let ast::Expr::Ident(name, span, _) = e {
            ask(name, *span, exports, diags);
        }
        for_each_child(e, |child| walk(child, exports, diags));
    }
    for param in &decl.params {
        if let ast::Pattern::Annotated { ty, span, .. } = param {
            ty.split(['[', ']', ' ']).for_each(|name| ask(name, *span, exports, diags));
        }
    }
    for stmt in &decl.body {
        let (ast::Stmt::Bind { expr, .. } | ast::Stmt::Expr(expr)) = stmt;
        walk(expr, exports, diags);
    }
}
