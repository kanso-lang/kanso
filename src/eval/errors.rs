// Where a run-time error happened: the frame an expression runs in and the
// place an error names.
// eval.rs reads this file with include!, so the items stay in the eval
// module, as the other files under src/eval/ do (kanso#1867). cargo fmt does
// not reach an included file, so CI's format job checks the files under src/'s
// subdirectories itself.

/// The evaluation frame an expression runs in: the "{fn} at {file}" an error
/// raised in it is placed at. Absent where no source frame exists (the wasm
/// host).
#[derive(Debug)]
pub struct Site {
    pub prefix: Rc<str>,
    /// The declaration's own file, kept whole rather than read back out of
    /// `prefix`. `linear::in_place_pushes` keys its sites by (file, line,
    /// column) and so does the emitter at `codegen.rs`'s push arm, so the
    /// interpreter needs the same three to ask the same question. The `Arc`
    /// is cloned once per declaration, which is what this struct already
    /// costs: it is built by `frame_of` and memoized by pointer.
    pub file: std::sync::Arc<str>,
    /// Whether the file is the standard library's or a fetched hako's, asked
    /// at every tail call that might cross into the library (#2099), so it is
    /// read off the path once here rather than scanned for at each call.
    pub library: bool,
    /// The (line, column) of every push in this file that writes in place,
    /// gathered on the first question; see `Interp::writes_in_place`.
    in_place: std::cell::OnceCell<Set<(usize, usize)>>,
    /// The same for `linear::moved_writes`; see `Interp::moved_here`.
    moved: std::cell::OnceCell<Set<(usize, usize)>>,
    /// The same for the joins `linear::string_builders` finds; see
    /// `Interp::joins_here`.
    joins: std::cell::OnceCell<Set<(usize, usize)>>,
}

pub type Frame = Option<Rc<Site>>;

fn frame_of(decl: &FnDecl) -> Frame {
    Some(Rc::new(Site {
        prefix: Rc::from(format!("{} at {}", crate::ast::frame_name(&decl.name), decl.file)),
        file: decl.file.clone(),
        library: crate::library::is_library_file(&decl.file),
        in_place: std::cell::OnceCell::new(),
        moved: std::cell::OnceCell::new(),
        joins: std::cell::OnceCell::new(),
    }))
}

/// The line of `frame`'s declaration at `span`, as an error prints it.
pub fn place_at(frame: &Frame, span: Span) -> Option<Rc<str>> {
    frame.as_ref().map(|site| Rc::from(format!("{}:{}", site.prefix, span.line)))
}

/// A failure raised outside any expression's evaluation, at a statement of
/// the body `frame` runs, takes that frame as its place unless it has one.
fn placed(mut e: RuntimeError, frame: &Frame) -> RuntimeError {
    // a span at line 0 was made where no source position was known
    if e.at.is_none() && e.span.line > 0 {
        e.at = place_at(frame, e.span);
    }
    e
}

/// The place a failure that left the library through a call this program
/// wrote by name prints: the library's own line, and under it the program's
/// line that called in (ruled on #2099). `RuntimeError::place` prints `at`
/// after "failed in", so the second line rides in the same string. Only the
/// innermost such call names itself; a failure that already carries one, or
/// whose place is not a library's, passes through unchanged.
fn called_from(mut e: RuntimeError, frame: &Frame, span: Span) -> RuntimeError {
    let Some(site) = frame else { return e };
    if site.library {
        return e;
    }
    if let Some(at) = &e.at {
        let file = at.rsplit_once(" at ").and_then(|(_, rest)| rest.rsplit_once(':'));
        let library = file.is_some_and(|(file, _)| crate::library::is_library_file(file));
        if library && !at.contains("\n  called from ") {
            e.at = Some(Rc::from(format!("{at}\n  called from {}:{}", site.file, span.line)));
        }
    }
    e
}

/// A byte list (the scanner's `bytes`/`slice` view) as its utf-8 text, so a
/// number can be parsed straight from bytes without first materializing a
/// string. None when the bytes aren't valid utf-8 byte values.
fn bytes_to_str(raw: &[u8]) -> Option<String> {
    String::from_utf8(raw.to_vec()).ok()
}

/// The low byte of a number, which is what the compiled engine reads where a
/// byte is wanted: `payload & 0xff`. Every engine has to truncate the same
/// way or the same program answers two things.
///
/// The byte is read off the magnitude's lowest word. `to_bytes_le` answered
/// the same byte by writing out every byte of the number first, an
/// allocation and a copy on each of 52,806 calls in the interpreted corpus,
/// 1.2% of it.
fn low_byte(n: &Int) -> u8 {
    match n {
        Int::Small(n) => n.unsigned_abs() as u8,
        Int::Big(n) => n.magnitude().iter_u64_digits().next().map_or(0, |word| word as u8),
    }
}
