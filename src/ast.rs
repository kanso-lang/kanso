use crate::diag::Span;
use crate::name::Name;
use num_bigint::BigInt;

/// Whether a name, at one place in the text, finds a local when it runs, and
/// for a global, where the running interpreter keeps what it resolved to.
///
/// 0 not yet known, 1 local, 2 global with no slot for the running
/// interpreter; from 3 to 32,770, a local kept at the place its binding sat,
/// as 3 plus the frames above the innermost times 256 plus the slot in that
/// frame; from 65,536 up, a global stamped with an interpreter's
/// generation in the high sixteen bits and its slot in that interpreter's
/// table in the low sixteen. The interpreter learns it on the node's first
/// execution and keeps it, which is sound because the environment a node sees
/// is fixed by where the node sits -- kanso#1575 found no node among 1,214
/// that both found a local and missed. A slot means something only to the
/// interpreter that stamped it, and an AST can outlive that interpreter, so a
/// stamp from another generation is read as plain global and the name is
/// resolved again. A clone of a node copies what it knows, since the clone
/// sits in the same place. Atomic because an `Expr` may be read from the
/// interpreter's own stack thread; every access is `Relaxed`, and on this
/// target that is an ordinary load or store.
#[derive(Default)]
pub struct Resolution(std::sync::atomic::AtomicU32);

impl Resolution {
    pub const UNKNOWN: u32 = 0;
    pub const LOCAL: u32 = 1;
    pub const GLOBAL: u32 = 2;
    #[inline]
    pub fn get(&self) -> u32 {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
    #[inline]
    pub fn set(&self, v: u32) {
        self.0.store(v, std::sync::atomic::Ordering::Relaxed)
    }
    /// Whether a raw value is a global, stamped or not.
    #[inline]
    pub fn is_global(v: u32) -> bool {
        v == Self::GLOBAL || v >= 1 << 16
    }
    /// The slot a raw value names for `generation`, if it was stamped by it.
    #[inline]
    pub fn slot_for(v: u32, generation: u16) -> Option<usize> {
        match v >> 16 {
            g if g != 0 && g == generation as u32 => Some((v & 0xffff) as usize),
            _ => None,
        }
    }
    /// The raw value for a global kept in `slot` by `generation`, or plain
    /// global when either does not fit.
    #[inline]
    pub fn stamped(generation: u16, slot: usize) -> u32 {
        match (generation, slot) {
            (0, _) => Self::GLOBAL,
            (_, s) if s > 0xffff => Self::GLOBAL,
            (g, s) => ((g as u32) << 16) | s as u32,
        }
    }
}

impl Clone for Resolution {
    fn clone(&self) -> Self {
        Resolution(std::sync::atomic::AtomicU32::new(self.get()))
    }
}

/// Printed as nothing, so that a node's debug form reads the same before and
/// after it has run.
impl std::fmt::Debug for Resolution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("_")
    }
}

/// On a 64-bit target the tag is a byte of its own. Left to the compiler, a
/// 48-byte `Expr` kept its tag in a spare range of one of its fields, and every
/// `match` over an expression decoded it: 2.7 million more instructions to
/// check the entry corpus than the same enum at 56 bytes with a plain tag. With
/// the tag explicit, `App` lists `piped` first so the byte beside the tag holds
/// it and the variant still fits 48 bytes. On wasm32 the explicit tag costs
/// the browser engine instructions, so it is left to the compiler there.
#[derive(Clone, Debug)]
#[cfg_attr(target_pointer_width = "64", repr(u8))]
pub enum Expr {
    Int(BigInt, Span),
    Float(f64, Span),
    MapLit(Vec<(Expr, Expr)>, Span),
    Str(Vec<TemplatePart>, Span),
    /// What an imported file holds. No source spells one: the loader writes
    /// it as the whole body of the file's `bytes`.
    Bytes(std::sync::Arc<[u8]>, Span),
    Ident(Name, Span, Resolution),
    /// `&name` — the head of a partial application. Bare, it is superfluous
    /// (a name already denotes the function); applied to fewer arguments than
    /// any arm takes, it is the only spelling for a partial.
    Partial(Name, Span),
    List(Vec<Expr>, Span),
    App {
        /// Whether this is a line that does IO with the lines below it: the
        /// head is a lambda of one parameter, the line's answer, and the one
        /// argument is the line. Only `order::bound` writes one.
        piped: bool,
        head: Box<Expr>,
        args: Vec<Expr>,
        span: Span,
    },
    Field {
        base: Box<Expr>,
        name: String,
        span: Span,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },
    Lambda {
        params: Vec<(String, Span)>,
        body: Box<Expr>,
        span: Span,
    },
    BinOp {
        op: &'static str,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    Join {
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        silenced: bool,
        span: Span,
    },
    /// `a >> b`: run `a`'s I/O to completion, discard its data value, then
    /// evaluate and return `b`. Lowered away by `order.rs`.
    Seq {
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    /// A bind-bearing branch body — fn-body statements in expression
    /// position. Exists only where evaluation is deferred (an `if` arm),
    /// so sequencing never braids into ordinary application.
    Block(Vec<Stmt>, Span),
    /// `(expr):type` — the upcast: strips a subtype value to the named
    /// ancestor. Widening only; construction is the downward direction.
    Upcast {
        expr: Box<Expr>,
        ty: String,
        span: Span,
    },
    /// Everything below a fired guard is folded into the untaken branch,
    /// so first-return-wins holds by unreachability.
    Guard {
        cond: Box<Expr>,
        early: Box<Expr>,
        rest: Rest,
        span: Span,
    },
}

/// The statements below a guard. On a 64-bit target they are boxed, because
/// `Guard` was the one variant that held a vector inline and the largest
/// variant sets the size of every `Expr`: inline, it made each of them 56
/// bytes where 48 hold the rest. On wasm32 a pointer is four bytes, `Guard`
/// was never the largest variant, and the box would only add a hop.
#[cfg(target_pointer_width = "64")]
#[derive(Clone, Debug)]
#[allow(clippy::box_collection)]
pub struct Rest(Box<Vec<Stmt>>);

#[cfg(target_pointer_width = "64")]
impl Rest {
    pub fn new(stmts: Vec<Stmt>) -> Rest {
        Rest(Box::new(stmts))
    }
}

#[cfg(not(target_pointer_width = "64"))]
#[derive(Clone, Debug)]
pub struct Rest(Vec<Stmt>);

#[cfg(not(target_pointer_width = "64"))]
impl Rest {
    pub fn new(stmts: Vec<Stmt>) -> Rest {
        Rest(stmts)
    }
}

impl std::ops::Deref for Rest {
    type Target = Vec<Stmt>;
    fn deref(&self) -> &Vec<Stmt> {
        &self.0
    }
}

impl std::ops::DerefMut for Rest {
    fn deref_mut(&mut self) -> &mut Vec<Stmt> {
        &mut self.0
    }
}

#[derive(Clone, Debug)]
pub enum TemplatePart {
    Lit(String),
    Interp(Expr),
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Int(_, s)
            | Expr::Field { span: s, .. }
            | Expr::Float(_, s)
            | Expr::MapLit(_, s)
            | Expr::Str(_, s)
            | Expr::Bytes(_, s)
            | Expr::Ident(_, s, _)
            | Expr::Partial(_, s)
            | Expr::List(_, s)
            | Expr::App { span: s, .. }
            | Expr::Index { span: s, .. }
            | Expr::Lambda { span: s, .. }
            | Expr::BinOp { span: s, .. }
            | Expr::Join { span: s, .. }
            | Expr::Seq { span: s, .. }
            | Expr::Block(_, s)
            | Expr::Upcast { span: s, .. }
            | Expr::Guard { span: s, .. } => *s,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Pattern {
    IntLit(BigInt, Span),
    StrLit(String, Span),
    Nullary(Name, Span),
    Var(Name, Span),
    Wildcard(Span),
    Annotated {
        name: Name,
        ty: Name,
        span: Span,
    },
    /// `whole` is the as-pattern's name: `r@(rect w h)` destructures into `w`
    /// and `h` and binds `r` to the value that matched, so an arm can answer
    /// what it was given without building it again.
    Ctor {
        ty: Name,
        fields: Vec<Pattern>,
        whole: Option<Box<(Name, Span)>>,
    },
    Keyed {
        entries: Vec<KeyedEntry>,
        span: Span,
    },
}

impl Pattern {
    /// The name the whole argument arrives under, whether or not the pattern
    /// says its type.
    pub fn bound(&self) -> Option<&str> {
        match self {
            Pattern::Var(name, _) | Pattern::Annotated { name, .. } => Some(name.as_str()),
            _ => None,
        }
    }

    /// Whether the pattern says the argument is a number, which nothing can
    /// grow or write into.
    pub fn is_number(&self) -> bool {
        matches!(self, Pattern::Annotated { ty, .. } if matches!(ty.as_str(), "int" | "float64"))
    }
}

#[derive(Clone, Debug)]
pub struct KeyedEntry {
    pub field: String,
    pub bind_name: String,
    pub span: Span,
}

impl Pattern {
    /// Every name the pattern binds, the as-pattern's included.
    pub fn each_name<'a>(&'a self, f: &mut impl FnMut(&'a str)) {
        match self {
            Pattern::Var(n, _) => f(n.as_str()),
            Pattern::Annotated { name, .. } => f(name.as_str()),
            Pattern::Ctor { fields, whole, .. } => {
                for field in fields {
                    field.each_name(f);
                }
                if let Some(w) = whole {
                    f(w.0.as_str());
                }
            }
            Pattern::Keyed { entries, .. } => {
                for e in entries {
                    f(e.bind_name.as_str());
                }
            }
            Pattern::IntLit(..)
            | Pattern::StrLit(..)
            | Pattern::Nullary(..)
            | Pattern::Wildcard(..) => {}
        }
    }

    /// Whether the two patterns take the same arguments, whatever they name
    /// them. A record taken apart is never said to: its fields may differ.
    pub fn takes_what(&self, other: &Pattern) -> bool {
        match (self, other) {
            (
                Pattern::Var(..) | Pattern::Wildcard(..),
                Pattern::Var(..) | Pattern::Wildcard(..),
            ) => true,
            (Pattern::IntLit(a, _), Pattern::IntLit(b, _)) => a == b,
            (Pattern::StrLit(a, _), Pattern::StrLit(b, _)) => a == b,
            (Pattern::Nullary(a, _), Pattern::Nullary(b, _)) => a == b,
            (Pattern::Annotated { ty: a, .. }, Pattern::Annotated { ty: b, .. }) => a == b,
            _ => false,
        }
    }

    pub fn rank(&self) -> u8 {
        match self {
            Pattern::IntLit(..) | Pattern::StrLit(..) | Pattern::Nullary(..) => 0,
            // `any` accepts whatever an unnamed parameter accepts, so it ranks
            // where one does; ranking it as a concrete type would let a
            // catch-all sit above the arms it swallows
            Pattern::Annotated { .. } | Pattern::Ctor { .. } => 1,
            Pattern::Var(..) | Pattern::Wildcard(..) | Pattern::Keyed { .. } => 2,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Bind { pattern: Pattern, expr: Expr },
    Expr(Expr),
}

impl Stmt {
    /// The expression a statement runs, bound to a name or not.
    pub fn expr(&self) -> &Expr {
        match self {
            Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expr,
        }
    }

    pub fn expr_mut(&mut self) -> &mut Expr {
        match self {
            Stmt::Bind { expr, .. } | Stmt::Expr(expr) => expr,
        }
    }
}

/// The binder inside a synthesised field getter. Source identifiers are
/// lowercase, so this collides with nothing a program can write.
pub const GETTER_BINDER: &str = "Read";

/// A field getter's name. Reading a field is applying this function, but the
/// name it is applied under is not one a program can spell, so a field never
/// takes a name away from a type, a local or anything else. `x.name` and the
/// section `_.name` are the two ways to reach it.
///
/// Every type declaring the same field lands in one group, and it is never
/// module-qualified: reading a field is structural, so it needs nothing
/// brought into scope.
/// The declaration a directory's `main.kso`, or a file's `pub play`, is
/// compiled into. Source identifiers are lowercase, so no program can spell
/// this — which is the point. The entry belongs to the compiler, and `main`
/// stays an ordinary name a program may use for whatever it likes.
pub const ENTRY: &str = "Entry";

/// How a declaration names itself in a report. The entry is the
/// compiler's, so a reader shown its internal name would be shown a
/// declaration they never wrote.
pub fn frame_name(name: &str) -> std::borrow::Cow<'_, str> {
    match name == ENTRY {
        true => std::borrow::Cow::Borrowed("the entry"),
        false => spoken(name),
    }
}

/// The byte index of the last `/` in a name, by a plain backward byte scan.
///
/// `str::rsplit_once('/')` and `str::rfind('/')` go through `CharSearcher`,
/// which lands in `memrchr`'s vector path — and that path's setup is most of
/// the cost when the average identifier in a kanso program is five bytes long.
/// callgrind put 794,000 instructions on three callers of it, 1.6% of a check.
/// A `/` is one byte and cannot appear inside a multi-byte character, so the
/// scan is over bytes and the index it returns is a character boundary.
pub fn last_slash(name: &str) -> Option<usize> {
    let bytes = name.as_bytes();
    let mut at = bytes.len();
    while at > 0 {
        at -= 1;
        if bytes[at] == b'/' {
            return Some(at);
        }
    }
    None
}

/// The owner and the bare half of a qualified name, or `None` when it is bare.
pub fn split_qual(name: &str) -> Option<(&str, &str)> {
    last_slash(name).map(|at| (&name[..at], &name[at + 1..]))
}

/// The byte index of the first `/` in a name, by a plain forward byte scan.
///
/// The forward half of `last_slash`, and for the same reason: `contains('/')`
/// and `split_once('/')` go through `memchr`, which is built to scan kilobytes
/// and spends most of a five-byte name setting itself up.
pub fn first_slash(name: &str) -> Option<usize> {
    let bytes = name.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'/' {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// Is this name qualified at all?
pub fn has_slash(name: &str) -> bool {
    first_slash(name).is_some()
}

/// The MODULE a qualified name names, and the rest: `json/decode` is
/// `("json", "decode")`, and `std/net/http/get` is `("std", "net/http/get")`.
/// A qualifier is the first segment where an owner is everything before the
/// last slash, which is why this is not `split_qual`.
pub fn split_module(name: &str) -> Option<(&str, &str)> {
    first_slash(name).map(|at| (&name[..at], &name[at + 1..]))
}

/// The last segment of a name: the bare half of a qualified one, or the whole
/// of a bare one.
pub fn bare_name(name: &str) -> &str {
    match last_slash(name) {
        Some(at) => &name[at + 1..],
        None => name,
    }
}

pub fn getter_name(field: &str) -> String {
    format!("Get_{field}")
}

/// Canonical internal type name for an anonymous record literal whose sorted
/// fields are `fields`: `Rec_3eat_4move`. Starts with uppercase `R` so no
/// user-declared type name can collide, stays pure ASCII identifier bytes for
/// every backend, and encodes each field length so names with underscores stay
/// bijective.
pub fn anon_record_name(fields: &[&str]) -> String {
    fields.iter().fold("Rec".to_string(), |acc, f| format!("{acc}_{}{f}", f.len()))
}

pub fn is_anon_record(name: &str) -> bool {
    name.starts_with("Rec_")
}

/// Decode `Rec_3eat_4move` back into its field names `["eat", "move"]`.
pub fn anon_record_fields(name: &str) -> Option<Vec<&str>> {
    let mut rest = name.strip_prefix("Rec_")?;
    let mut out = Vec::new();
    loop {
        let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        let len: usize = rest[..digits].parse().ok()?;
        rest = &rest[digits..];
        if rest.len() < len {
            return None;
        }
        out.push(&rest[..len]);
        rest = &rest[len..];
        if rest.is_empty() {
            return Some(out);
        }
        rest = rest.strip_prefix('_')?;
    }
}

/// The mark that puts a name in a module's bare overload space, where a bare
/// call inside the module dispatches over its own arms and its imports'
/// together (RULED 2026-08-29, "a qualified name is its module's
/// declaration"). The lexer never makes `~` part of a name, so no consumer
/// can write `dep/~join`, and `dep/join` stays the module's own arms.
pub const BARE_MARK: char = '~';

/// `dep/join`: the canonical spelling of `name` under module `qual`.
///
/// Every qualified name the loader mints is this join, and `format!` is an
/// expensive way to write it: a `{}` on a `&str` goes out through
/// `Display::fmt`, `Formatter::pad` and `write_str`, and the string it writes
/// into starts empty and grows. Qualifying the compile corpus makes 712 of
/// these calls at 860 instructions each; the pieces' lengths are known before
/// a byte is written, so one exact allocation and three copies do the same
/// work.
pub fn qualified(qual: &str, name: &str) -> String {
    let mut joined = String::with_capacity(qual.len() + 1 + name.len());
    joined.push_str(qual);
    joined.push('/');
    joined.push_str(name);
    joined
}

/// `dep/~join`: the bare overload space of `join` inside module `dep`.
pub fn bare_space(qual: &str, name: &str) -> String {
    let mut joined = String::with_capacity(qual.len() + 1 + BARE_MARK.len_utf8() + name.len());
    joined.push_str(qual);
    joined.push('/');
    joined.push(BARE_MARK);
    joined.push_str(name);
    joined
}

/// Whether a group is a module's bare overload space, or one that travels to
/// its importer.
pub fn in_bare_space(name: &str) -> bool {
    bare_name(name).starts_with(BARE_MARK)
}

/// A name as a reader may see it: the bare-space mark comes off, so a
/// sentence about `dep/~join` says `dep/join`, which is what the author
/// wrote at the call site the sentence points at. A traveling group, `~area`
/// or a module's `~geo~area`, is spoken as the `area` its calls wrote.
pub fn spoken(text: &str) -> std::borrow::Cow<'_, str> {
    if let Some(fields) = anon_record_fields(text) {
        return std::borrow::Cow::Owned(format!("{{{}}}", fields.join(" ")));
    }
    if let Some(named) = without_numbers(text) {
        return std::borrow::Cow::Owned(spoken(&named).into_owned());
    }
    // a `merge` runs as a group the compiler made for the fields it names, and
    // a value none of its arms takes is a miss of the `merge` the author wrote
    if split_qual(text).map_or(text, |(_, bare)| bare).starts_with("Merge_") {
        return std::borrow::Cow::Borrowed(crate::MERGE);
    }
    // a group the compiler copied to carry a span's fields is the group the
    // author wrote
    let (owner, bare) = split_qual(text).unwrap_or(("", text));
    if let Some(original) = crate::flat::twin_of(bare) {
        return match owner.is_empty() {
            true => std::borrow::Cow::Borrowed(original),
            false => std::borrow::Cow::Owned(format!("{owner}/{original}")),
        };
    }
    if let Some(group) = text.strip_prefix(BARE_MARK) {
        let short = group.rsplit(BARE_MARK).next().unwrap_or(group);
        return std::borrow::Cow::Borrowed(short);
    }
    match text.contains(BARE_MARK) {
        true => std::borrow::Cow::Owned(text.replace(&format!("/{BARE_MARK}"), "/")),
        false => std::borrow::Cow::Borrowed(text),
    }
}

/// What the `n`th module of one name is called inside the compiler: `sub` is
/// the first, and `sub~2~` the second. Two folders may share a name, and a
/// reader is shown the name.
pub fn numbered(name: &str, n: u32) -> String {
    match n {
        1 => name.to_string(),
        _ => format!("{name}{BARE_MARK}{n}{BARE_MARK}"),
    }
}

/// `text` with the numbers `numbered` writes taken off, or `None` where it
/// has none.
fn without_numbers(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(BARE_MARK) {
        let after = &rest[at + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        match digits > 0 && after[digits..].starts_with(BARE_MARK) {
            true => {
                out.push_str(&rest[..at]);
                rest = &after[digits + 1..];
            }
            false => {
                out.push_str(&rest[..=at]);
                rest = after;
            }
        }
    }
    if out.len() + rest.len() == text.len() {
        return None;
    }
    out.push_str(rest);
    Some(out)
}

/// The field a getter reads, for diagnostics: a dispatch failure on `Get_name`
/// is a reader's field error, and must never show them the internal name.
pub fn getter_field(name: &str) -> Option<&str> {
    name.strip_prefix("Get_")
}

/// The type an effect's refusal has: the one a shipped library arm takes apart
/// to name what the system would not do. A builtin cannot name a type declared
/// in kanso, and no program can write this one.
pub const REFUSED: &str = "builtin_refused";

/// The two fields of the `entry` a map's `entries` answers, read by name on
/// every engine like any record's. Ruled 2026-10-26 on #2163.
pub const ENTRY_FIELDS: [&str; 2] = ["key", "value"];

/// The file a declaration has before `stamp_file` gives it a real one. An
/// `Arc<str>` always allocates, even for the empty string, and the parser
/// builds every declaration with an unstamped file — so this is made once and
/// handed out, where a fresh `Arc::from("")` apiece would cost one allocation
/// per declaration to hold nothing.
pub fn unstamped() -> std::sync::Arc<str> {
    thread_local! {
        static EMPTY: std::sync::Arc<str> = std::sync::Arc::from("");
    }
    EMPTY.with(std::sync::Arc::clone)
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub name: String,
    pub is_pub: bool,
    /// Whether the source wrote `pub` on it. `is_pub` is demoted at each
    /// module boundary, so a dependency's dependency reads private by the
    /// time the program is whole; an arm travels with its owner's value on
    /// what its own module said.
    pub written_pub: bool,
    pub span: Span,
    pub params: Vec<Pattern>,
    pub body: Vec<Stmt>,
    /// Source file, stamped after parsing; err origins are "{name} at {file}:{line}".
    pub file: std::sync::Arc<str>,
    /// True for bare-enrollment clones of imported decls (the import
    /// incarnation): real for dispatch, invisible to provenance analyses.
    pub synthetic: bool,
}

impl FnDecl {
    /// A field getter, recognised by the binder no source can spell. It
    /// carries its field's span, so checks that read declaration order have
    /// to leave it out — it was never placed by an author.
    pub fn is_getter(&self) -> bool {
        matches!(self.body.as_slice(), [Stmt::Expr(Expr::Ident(name, _, _))] if name == GETTER_BINDER)
    }
}

#[derive(Clone, Debug)]
pub struct TypeDecl {
    pub name: String,
    pub is_pub: bool,
    pub span: Span,
    pub synthetic: bool,
    /// For an enrollment clone: the declaring module's qualified name. A
    /// record's identity is the canonical name; clones alias, never fork.
    pub origin: Option<String>,
    /// `type post_body string` — a nominal subtype of the named parent.
    /// Mutually exclusive with fields; values construct with one argument
    /// and flow transparently wherever the parent flows.
    pub parent: Option<String>,
    /// `type num float64 int` — a named typeset: annotation-only
    /// vocabulary for a union of types. Never constructs, never carries
    /// dispatch identity; an annotated param matches any member.
    pub members: Vec<String>,
    /// Field name, permitted types (a typeset: one or more members), span.
    pub fields: Vec<(String, Vec<String>, Span)>,
    /// The file that declared it, stamped as `FnDecl::file` is, so a module
    /// checked as one merged program can say where a type was refused.
    pub file: std::sync::Arc<str>,
}

/// A derivation an entry asks for, by the name its module exports it under.
#[derive(Clone, Debug)]
pub struct Derive {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub fns: Vec<FnDecl>,
    pub types: Vec<TypeDecl>,
    pub imports: Vec<Import>,
    pub reexports: Vec<Reexport>,
    /// `derive conventions/routes` lines, in the order written: each names a
    /// pub function the compiler runs over a description of the program
    /// before checking it (#2186).
    pub derives: Vec<Derive>,
    /// The root module's name, the one an importer would write for it: a
    /// file's stem, a directory's name. RULED 2026-08-29, "records print
    /// qualified, everywhere": a record prints `{module}/{type}` whatever the
    /// entry path, so the root's own types render under this name, the way
    /// they already did when the same file was reached through an import.
    /// Empty when nothing named the root, and a bare type then prints bare.
    pub root: String,
}

impl Program {
    /// Each typeset's members with any member that is itself a typeset
    /// replaced by that typeset's own members, in first-seen order. The
    /// interpreter asks the members one at a time and so reads a nested
    /// typeset through; a compiled check ORs a test per member, and a
    /// typeset has no test of its own. A member already reached is skipped,
    /// so the walk ends even where the checker has refused a cycle.
    pub fn flat_typesets(&self) -> crate::hash::Map<String, Vec<String>> {
        let sets: crate::hash::Map<&str, &Vec<String>> = self
            .types
            .iter()
            .filter(|t| !t.members.is_empty())
            .map(|t| (t.name.as_str(), &t.members))
            .collect();
        fn walk<'a>(
            name: &'a str,
            sets: &crate::hash::Map<&'a str, &'a Vec<String>>,
            seen: &mut Vec<&'a str>,
            out: &mut Vec<String>,
        ) {
            for member in sets[name].iter() {
                if seen.contains(&member.as_str()) {
                    continue;
                }
                seen.push(member);
                if sets.contains_key(member.as_str()) {
                    walk(member, sets, seen, out);
                } else {
                    out.push(member.clone());
                }
            }
        }
        sets.keys()
            .map(|&name| {
                let (mut seen, mut out) = (vec![name], Vec::new());
                walk(name, &sets, &mut seen, &mut out);
                (name.to_string(), out)
            })
            .collect()
    }
}

/// `pub name` re-exports an imported pub (or, when `name` is an import's
/// qualifier, that module's whole surface); `pub theirs:yours` renames on
/// the way out. Re-exported names join this module's own surface.
#[derive(Clone, Debug)]
pub struct Reexport {
    pub name: String,
    pub rename: Option<String>,
    pub span: crate::diag::Span,
}

#[derive(Clone, Debug)]
pub struct Import {
    pub path: String,
    pub span: Span,
    /// `import t "path"` — replaces the qualifier for this file.
    pub alias: Option<String>,
    /// `import { theirs:yours } "path"` — bare renames on the way in.
    pub renames: Vec<(String, String)>,
    /// What the loader calls the module, once it has loaded it, where that
    /// is another word than this file's. A module has one name in a program
    /// however many files import it and whatever each calls it.
    pub known: Option<String>,
}

impl Import {
    /// The word this file writes the import's names after: its alias, or the
    /// name the path gives.
    pub fn word(&self) -> &str {
        self.alias.as_deref().unwrap_or_else(|| self.path_name())
    }

    /// The last segment of the path. `import "std/json"` qualifies as
    /// `json/...`, and an imported file as its name without the extension.
    pub fn path_name(&self) -> &str {
        let last = bare_name(&self.path);
        match file_named(&self.path) {
            Some(_) => last.rsplit_once('.').map_or(last, |(stem, _)| stem),
            None => last,
        }
    }

    /// The word the module's names carry in the program: what the loader
    /// calls it once it is loaded, and this file's word until then.
    pub fn qual(&self) -> &str {
        self.known.as_deref().unwrap_or_else(|| self.word())
    }
}

/// The extension of the file a path names, where it names one rather than a
/// module: a path beside the importing file whose last segment ends in an
/// extension that is not `.kso`.
pub fn file_named(path: &str) -> Option<&str> {
    let beside = path.starts_with("./") || path.starts_with("../");
    let (stem, extension) = bare_name(path).rsplit_once('.').filter(|_| beside)?;
    (!stem.is_empty() && !extension.is_empty() && extension != "kso").then_some(extension)
}

pub const NULLARY: [&str; 4] = ["done", "false", "none", "true"];

/// The last line of a program written as a chain, where each step hands its
/// answer to a function of the lines after it.
pub fn last_line(mut line: &Expr) -> &Expr {
    loop {
        line = match line {
            Expr::App { head, piped: true, .. } => match head.as_ref() {
                Expr::Lambda { body, .. } => body,
                _ => return line,
            },
            Expr::App { head, args, .. }
                if args.len() == 2
                    && matches!(head.as_ref(), Expr::Ident(n, ..) if n.as_str() == "builtin_concur") =>
            {
                if matches!(&args[1], Expr::Ident(n, ..) if matches!(n.as_str(), "none" | "done")) {
                    match &args[0] {
                        Expr::List(items, _) => match items.last() {
                            Some(last) => last,
                            None => return line,
                        },
                        _ => return line,
                    }
                } else {
                    let mut cur = &args[1];
                    while let Expr::Lambda { body, .. } = cur {
                        cur = body;
                    }
                    cur
                }
            }
            Expr::Join { rhs, .. } => match rhs.as_ref() {
                Expr::Lambda { params, body, .. } if params.is_empty() => body,
                other => other,
            },
            Expr::Block(stmts, _) => match stmts.last() {
                Some(Stmt::Expr(last)) => last,
                _ => return line,
            },
            _ => return line,
        };
    }
}
