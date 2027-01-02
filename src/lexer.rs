use crate::diag::{Diagnostic, Span};
use crate::name::Name;
use num_bigint::BigInt;

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(Name),
    Int(BigInt),
    Float(f64),
    Str(Vec<StrPart>),
    LParen,
    RParen,
    /// The grouping the indented-argument form inserts around a continuation
    /// line. It parses exactly as a parenthesis and is written by nobody, so
    /// rules about what an author may write must not see it.
    LGroup,
    RGroup,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Colon,
    Dot,
    Bind,
    Arrow,
    Pipe,
    /// `>>`: wait for the left expression's I/O to finish, discard its data
    /// value, then evaluate and return the right expression.
    Seq,
    Op(&'static str),
    /// The `&` of `&name arg`, a function holding some of its arguments. It
    /// hugs the name after it and nothing before it, which is what tells it
    /// from the bitwise `a & b`.
    Held,
    Underscore,
    /// The as-pattern's sigil: `r@(rect w h)` binds the whole while its
    /// parts are destructured. It hugs both sides, so it can never be
    /// mistaken for anything else.
    At,
    /// The lines of a lambda whose `->` ended its line: its body, indented
    /// under the line that opened it and closed by a `)` alone. They are a
    /// `fn` body's lines, and the parser reads them as one.
    Body(Vec<Line>),
    KwFn,
    KwReturn,
    KwType,
    KwPub,
    KwImport,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StrPart {
    Lit(String),
    Interp(Vec<(Tok, Span, u32)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub number: usize,
    pub indent: usize,
    /// Each token, where it starts, and the column it ends at. One vector
    /// rather than a `Vec<(Tok, Span)>` beside a `Vec<usize>`: the two were
    /// always the same length and every one of the twelve places that sliced
    /// them sliced both the same way, which is a pair that has to be kept in
    /// step by hand. It cannot fall out of step now, and a line pays one
    /// header and one doubling sequence where it used to pay two.
    pub tokens: Vec<(Tok, Span, u32)>,
}

struct LexedLine {
    tokens: Vec<(Tok, Span, u32)>,
}

pub struct Lexed {
    pub lines: Vec<Line>,
    pub blank_lines: Vec<usize>,
    /// The last line of the comment block the file opens with, or 0 when its
    /// first line of content is not a comment.
    pub header: usize,
    /// Declarations were blanked out of the source before it was lexed, so
    /// the blank lines between what is left say nothing about its layout.
    pub pruned: bool,
}

const OPS: [&str; 14] = [">=", "<=", "==", "!=", "+", "-", "*", "/", "%", "<", ">", "&", "|", "^"];

pub const MAX_WIDTH: usize = 80;

/// `str::lines`, with each newline found a word at a time: the lines without
/// their `\n`, a `\r` before it taken off too, and no empty line after the
/// last newline.
fn source_lines(source: &str) -> Vec<&str> {
    let bytes = source.as_bytes();
    let mut lines = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let end = crate::compare::byte_from(bytes, at, b'\n');
        let line = &source[at..end];
        lines.push(match end < bytes.len() {
            true => line.strip_suffix('\r').unwrap_or(line),
            false => line,
        });
        at = end + 1;
    }
    lines
}

pub fn lex(source: &str) -> Result<Lexed, Vec<Diagnostic>> {
    let mut diags = Vec::new();
    let mut lines = Vec::new();
    let mut blank_lines = Vec::new();
    let mut header = 0;
    if !source.is_empty() && !source.ends_with('\n') {
        diags.push(Diagnostic::new(
            "formatting",
            "file must end with exactly one newline".to_string(),
            Span::at(source.lines().count(), 1),
        ));
    }
    let raws = source_lines(source);
    let mut idx = 0;
    while idx < raws.len() {
        let raw = raws[idx];
        let number = idx + 1;
        idx += 1;
        // `find` answers in bytes and a column is counted in characters, the
        // same parting of ways `block_opener` had: with `ééé` ahead of the
        // tab the caret used to land three columns right of it.
        if let Some(at) = crate::compare::find(raw.as_bytes(), b'\t') {
            diags.push(Diagnostic::new(
                "formatting",
                "tabs are not part of the canonical grammar; indent with spaces".to_string(),
                Span::at(number, raw[..at].chars().count() + 1),
            ));
            continue;
        }
        let trimmed = raw.trim_end();
        if trimmed.len() != raw.len() {
            diags.push(Diagnostic::new(
                "formatting",
                "trailing whitespace is not part of the canonical grammar".to_string(),
                Span::at(number, trimmed.len() + 1),
            ));
        }
        if trimmed.is_empty() {
            blank_lines.push(number);
            continue;
        }
        // A character is at least a byte, so only a line with more bytes than
        // the cap can have more characters than it, and only that one is
        // counted.
        let width = match trimmed.len() > MAX_WIDTH {
            true => trimmed.chars().count(),
            false => trimmed.len(),
        };
        if width > MAX_WIDTH {
            let hint = match holds_literal(trimmed) {
                true => "; a list or map that long spans lines, one element to a line",
                false => "",
            };
            diags.push(Diagnostic::new(
                "formatting",
                format!("a line holds at most {MAX_WIDTH} characters — this one has {width}{hint}"),
                Span::at(number, MAX_WIDTH + 1),
            ));
        }
        let indent = trimmed.len() - trimmed.trim_start().len();
        let content = &trimmed[indent..];
        // Both openers below read quoting and comments, and a line with no
        // quote and no `#` has neither: no text block opens on it, and the
        // byte its span opener would read is its last, since the line is
        // trimmed. One scan a word at a time answers that for most lines,
        // where each opener walked every byte.
        let plain = crate::compare::either_from(content.as_bytes(), 0, b'"', b'#') == content.len();
        // A text block opens at the end of a statement's line and its content
        // sits two spaces deeper, so the lines it holds are consumed here
        // rather than reaching the per-line rules: a blank line inside a block
        // is a newline in a value, not a statement break, and a content line
        // is data the width cap has no way to re-render.
        if let Some(at) = (!plain).then(|| block_opener(content)).flatten() {
            // `at` is a byte offset and a column is counted in characters, so
            // the two part company the moment the line holds anything outside
            // ASCII. Every column below is the character count of what
            // precedes the fence.
            let col = content[..at].chars().count();
            if content[at..].chars().count() != 3 {
                diags.push(Diagnostic::new(
                    "syntax",
                    "a text block opens at the end of its line — nothing follows `\"\"\"`"
                        .to_string(),
                    Span::at(number, indent + col + 4),
                ));
                continue;
            }
            let (body, consumed) = gather_block(&raws, idx, indent, number, &mut diags);
            idx = consumed;
            match lex_line_with_block(&content[..at], number, indent + 1, indent + 1 + col, &body) {
                Ok(lexed_line) => {
                    validate_spacing(&lexed_line, number, &mut diags);
                    lines.push(Line { number, indent, tokens: lexed_line.tokens });
                }
                Err(d) => diags.push(d),
            }
            continue;
        }
        // A line that ends by opening `[` or `{` holds a list or map that
        // spans lines (ruled 2026-10-13, #1882): its elements follow, one to
        // a line, and the closing bracket sits alone at this line's indent.
        // It is only legal when the literal would not fit on the one line.
        let dot_lead =
            content.starts_with(". ") || content.starts_with('.') || content.starts_with(">> ");
        let open = match plain {
            true => content.bytes().last().filter(|b| matches!(b, b'[' | b'{')),
            false => span_opener(content),
        };
        if let Some(open) = open.filter(|_| !dot_lead) {
            let lexed_line = match lex_line(content, number, indent + 1) {
                Ok(l) => l,
                Err(d) => {
                    diags.push(d);
                    continue;
                }
            };
            validate_spacing(&lexed_line, number, &mut diags);
            let span = gather_span(&raws, idx, indent, open, number, &mut diags);
            idx = span.next;
            let one_line =
                indent + content.chars().count() + span.one_line.chars().count() + 1 + braced(open);
            if span.whole && !span.commented && one_line <= MAX_WIDTH {
                let what = match (open, span.is_record) {
                    (b'[', _) => "list",
                    (_, true) => "record",
                    _ => "map",
                };
                diags.push(Diagnostic::new(
                    "formatting",
                    format!(
                        "this {what} fits on one line ({one_line} characters) — a {what} spans \
                         lines only when it does not"
                    ),
                    Span::at(number, indent + content.chars().count()),
                ));
            }
            let mut tokens = lexed_line.tokens;
            tokens.extend(span.tokens);
            lines.push(Line { number, indent, tokens });
            continue;
        }
        // A continuation line starts with a chain operator (`.` or `>>`) at the parent statement's indent plus two; its
        // tokens splice into the parent so the parser sees one wrapped
        // statement. Spans keep the source line, so diagnostics still point
        // home. Wrapping never changes how many statements there are — width
        // only breaks a statement's line.
        let cont_indent_ok = lines.last().is_some_and(|p: &Line| indent == p.indent + 2)
            && blank_lines.last() != Some(&(number - 1));
        // A retired `.>`, `.!` or `.?` leads one too, so that the line is lexed and
        // refused by name.
        let dot_cont = [". ", ">> ", ".> ", ".! ", ".? "].iter().any(|op| content.starts_with(op));
        if dot_cont {
            if !cont_indent_ok {
                let lead = if content.starts_with(">> ") { ">>" } else { "." };
                diags.push(Diagnostic::new(
                    "formatting",
                    format!(
                        "a `{lead}` continuation line sits directly under its statement, \
                         indented two spaces deeper"
                    ),
                    Span::at(number, 1),
                ));
                continue;
            }
            match lex_line(content, number, indent + 1) {
                Ok(lexed_line) => {
                    validate_spacing(&lexed_line, number, &mut diags);
                    let parent = lines.last_mut().expect("parent_ok checked");
                    parent.tokens.extend(lexed_line.tokens);
                }
                Err(d) => diags.push(d),
            }
            continue;
        }
        // An indented line under an argument-taking statement is one more
        // argument — the whole line, one expression, spliced in parens so
        // the parser sees an ordinary call. Headers (`fn`, `type`,
        // `import`, a `pub` form, a trailing `=`) hold bodies, not args —
        // and a block header (`if cond`, `x = if cond`, `else`) holds
        // branch lines, which stay real lines for the parser to group.
        let is_block_header = |p: &Line| {
            matches!(p.tokens.as_slice(), [(Tok::Ident(head), _, _), ..] if head == "if")
                || matches!(
                    p.tokens.as_slice(),
                    [(Tok::Ident(_), _, _), (Tok::Bind, _, _), (Tok::Ident(head), _, _), ..]
                        if head == "if"
                )
                || matches!(p.tokens.as_slice(), [(Tok::Ident(head), _, _)] if head == "else")
                || matches!(p.tokens.as_slice(), [(Tok::Ident(head), _, _)] if head == "build")
                // a lambda whose `->` ends the line holds the lines under it
                || matches!(p.tokens.last(), Some((Tok::Arrow, _, _)))
                || matches!(
                    p.tokens.as_slice(),
                    [(Tok::Ident(_), _, _), (Tok::Bind, _, _), (Tok::Ident(head), _, _)]
                        if head == "build"
                )
        };
        let block_child =
            lines.last().is_some_and(|p: &Line| is_block_header(p) && indent == p.indent + 2);
        let sibling_or_dedent = lines
            .last()
            .is_some_and(|p: &Line| indent > 2 && indent.is_multiple_of(2) && indent <= p.indent);
        // A comment among a block's lines, or under a statement taking its
        // arguments a line at a time, is dropped here as it is at the top
        // level; lexed, it was an empty line the parser read as a missing
        // expression.
        if content.starts_with('#') && (block_child || sibling_or_dedent || cont_indent_ok) {
            continue;
        }
        if block_child || sibling_or_dedent {
            match lex_line(content, number, indent + 1) {
                Ok(lexed_line) => {
                    validate_spacing(&lexed_line, number, &mut diags);
                    lines.push(Line { number, indent, tokens: lexed_line.tokens });
                }
                Err(d) => diags.push(d),
            }
            continue;
        }
        let arg_parent_ok = lines.last().is_some_and(|p: &Line| {
            !matches!(
                p.tokens.first(),
                Some((Tok::KwFn | Tok::KwType | Tok::KwImport | Tok::KwPub, _, _))
            ) && !matches!(p.tokens.last(), Some((Tok::Bind, _, _)))
        });
        if cont_indent_ok && arg_parent_ok {
            match lex_line(content, number, indent + 1) {
                Ok(lexed_line) => {
                    validate_spacing(&lexed_line, number, &mut diags);
                    let parent = lines.last_mut().expect("cont_indent_ok checked");
                    let open_span = Span::at(number, 1);
                    let close_span =
                        Span::at(number, lexed_line.tokens.last().map_or(1, |t| t.2 as usize));
                    parent.tokens.push((Tok::LGroup, open_span, 1));
                    parent.tokens.extend(lexed_line.tokens);
                    parent.tokens.push((Tok::RGroup, close_span, close_span.col));
                }
                Err(d) => diags.push(d),
            }
            continue;
        }
        if indent != 0 && indent != 2 {
            diags.push(Diagnostic::new(
                "formatting",
                format!("indentation must be 0 or 2 spaces, found {indent}"),
                Span::at(number, 1),
            ));
            continue;
        }
        if content.starts_with('#') {
            // the first comment block, if nothing but blanks stands above it
            let first_block = header == 0 && blank_lines.len() == number - 1;
            if first_block || (header > 0 && header == number - 1) {
                header = number;
            }
            continue;
        }
        match lex_line(content, number, indent + 1) {
            Ok(lexed_line) => {
                validate_spacing(&lexed_line, number, &mut diags);
                lines.push(Line { number, indent, tokens: lexed_line.tokens });
            }
            Err(d) => diags.push(d),
        }
    }
    // The line buffer is the length of the file's longest line, and nothing
    // else needs it once the file is lexed; kept, it sat under the front end's
    // peak for the rest of the compile.
    LINE.with(|line| drop(line.take()));
    // One buffer for the whole file. `check_needless_continuation` groups a
    // line's tokens by source line to measure what the statement would be one
    // line wide, and it wants a vector to do it; a fresh one per line was 702
    // allocation blocks for a scratch that dies at the end of the call.
    let mut pieces = Vec::new();
    for line in &lines {
        check_needless_continuation(line, &mut pieces, &mut diags);
    }
    let lines = fold_lambda_bodies(lines, &mut diags);
    if diags.is_empty() {
        Ok(Lexed { lines, blank_lines, header, pruned: false })
    } else {
        Err(diags)
    }
}

/// How far a scan steps at the `'` in `bytes[i]`: over a whole byte literal,
/// `','` or `'\\n'`, or one byte when it opens none. Every scan that tracks
/// quoting asks, because `'"'` opens no string and `'#'` no comment.
///
/// Inside a string only `'"'` is stepped over. It can only be a literal in an
/// interpolation there: a `"` that closed the string would have a space or a
/// closing bracket after it. Any other apostrophe may be the text's own.
pub(crate) fn past_apostrophe(bytes: &[u8], i: usize, in_str: bool) -> usize {
    match &bytes[i..] {
        [_, b'"', b'\'', ..] => 3,
        [_, b'\\', _, b'\'', ..] if !in_str => 4,
        [_, held, b'\'', ..] if !in_str && *held != b'\\' => 3,
        _ => 1,
    }
}

/// The column a text block opens at, when its line ends with one. A `"""`
/// inside a string is not an opener, so the scan tracks quoting the way the
/// lexer does; anything after the three quotes is refused where the block is
/// read, with a message about the shape rather than about an unclosed string.
/// The BYTE offset of the `"""` that opens a text block on this line, if it
/// has one. Byte, because every caller slices `content` with it. It used to
/// count characters, and a character index and a byte index agree only while
/// the line is ASCII: a line carrying `\u{e9}` before the fence sliced one byte
/// short and was refused as "nothing follows", and one carrying an emoji
/// panicked on a non-boundary.
///
/// Bytes also mean no `Vec<char>`, which was 2,172 of the front end's
/// allocations. The three bytes this scan tests for are ASCII, and every byte
/// inside a multi-byte character is >= 0x80, so those bytes match no arm and
/// are walked past one at a time. `i += 2` past an escape is right for the
/// same reason: it skips the backslash and the escaped character's first
/// byte, and whatever remains of that character matches nothing.
fn block_opener(content: &str) -> Option<usize> {
    let bytes = content.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => i += 2,
            b'"' if in_str => {
                in_str = false;
                i += 1;
            }
            b'"' if bytes[i..].starts_with(b"\"\"\"") => return Some(i),
            b'"' => {
                in_str = true;
                i += 1;
            }
            b'\'' => i += past_apostrophe(bytes, i, in_str),
            b'#' if !in_str => return None,
            _ => i += 1,
        }
    }
    None
}

/// The lines a text block holds, and the index of the first line after it.
/// Content sits at the opening indent plus two and is stripped of exactly
/// that; a line shallower than it ends the block, and if that line is not the
/// fence, saying so where it happens beats saying "unterminated" at the end.
fn gather_block(
    raws: &[&str],
    from: usize,
    indent: usize,
    open_line: usize,
    diags: &mut Vec<Diagnostic>,
) -> (Vec<(usize, String)>, usize) {
    let inner = indent + 2;
    let fence = format!("{}\"\"\"", " ".repeat(indent));
    let mut body = Vec::new();
    let mut at = from;
    while at < raws.len() {
        let raw = raws[at];
        let number = at + 1;
        at += 1;
        let trimmed = raw.trim_end();
        if trimmed == fence {
            return (body, at);
        }
        if trimmed.trim_start() == fence.trim_start() || trimmed.starts_with(&fence) {
            let said = match trimmed.starts_with(&fence) {
                true => "the closing `\"\"\"` sits alone on its line",
                false => "the closing `\"\"\"` sits at the column its opening line starts in",
            };
            diags.push(Diagnostic::new(
                "syntax",
                said.to_string(),
                Span::at(number, trimmed.len() - trimmed.trim_start().len() + 1),
            ));
            return (body, at);
        }
        if raw.trim_end() != raw {
            diags.push(Diagnostic::new(
                "formatting",
                "trailing whitespace is not part of the canonical grammar".to_string(),
                Span::at(number, raw.trim_end().len() + 1),
            ));
        }
        if let Some(at) = trimmed.find('\t') {
            diags.push(Diagnostic::new(
                "formatting",
                "tabs are not part of the canonical grammar; indent with spaces".to_string(),
                Span::at(number, trimmed[..at].chars().count() + 1),
            ));
            continue;
        }
        if trimmed.is_empty() {
            body.push((number, String::new()));
            continue;
        }
        let found = trimmed.len() - trimmed.trim_start().len();
        if found < inner {
            let said = format!(
                "a text block's lines sit {inner} spaces in, under the `\"\"\"` that opened \
                 it — this one is at column {}",
                found + 1
            );
            diags.push(Diagnostic::new("syntax", said, Span::at(number, found + 1)));
            return (body, at - 1);
        }
        body.push((number, trimmed[inner..].to_string()));
    }
    let said = format!(
        "unterminated text block — the closing `\"\"\"` sits alone at column {}",
        indent + 1
    );
    diags.push(Diagnostic::new("syntax", said, Span::at(open_line, indent + 1)));
    (body, at)
}

/// What a literal's one-line form adds beyond its elements joined by single
/// spaces and its two brackets: a map is written `{ a b }`, with a space
/// inside each brace, and a list `[a b]`, with none. Without the two, a map
/// whose one-line form is 81 characters was measured at 79 and refused as
/// fitting, while the line the refusal asked for was refused as too long.
fn braced(open: u8) -> usize {
    if open == b'{' {
        2
    } else {
        0
    }
}

/// The bracket a line ends by opening, when its last character outside a
/// string or comment is `[` or `{`. Such a line opens a list or map that
/// spans lines (ruled 2026-10-13, #1882). Bytes, for the reason
/// `block_opener` gives.
fn span_opener(content: &str) -> Option<u8> {
    let bytes = content.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    let mut last = 0u8;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => i += 2,
            b'"' => {
                in_str = !in_str;
                last = b'"';
                i += 1;
            }
            b'\'' => {
                last = b'\'';
                i += past_apostrophe(bytes, i, in_str);
            }
            b'#' if !in_str => break,
            b' ' if !in_str => i += 1,
            b => {
                last = if in_str { b'"' } else { b };
                i += 1;
            }
        }
    }
    matches!(last, b'[' | b'{').then_some(last)
}

/// Whether a line holds more than one expression side by side: a space
/// outside any string or bracket. One such line is a call, and the one-line
/// form of a list needs it in parentheses.
fn spaced_at_top(content: &str) -> bool {
    let bytes = content.as_bytes();
    let (mut i, mut depth, mut in_str) = (0, 0usize, false);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'\'' => i += past_apostrophe(bytes, i, in_str) - 1,
            b'(' | b'[' | b'{' if !in_str => depth += 1,
            b')' | b']' | b'}' if !in_str => depth = depth.saturating_sub(1),
            b' ' if !in_str && depth == 0 => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

/// Whether a line writes a list or map literal: a `[` or `{` outside any
/// string that does not follow a name, the way an index's bracket does.
fn holds_literal(content: &str) -> bool {
    let bytes = content.as_bytes();
    let (mut i, mut in_str) = (0, false);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'\'' => i += past_apostrophe(bytes, i, in_str) - 1,
            b'#' if !in_str => return false,
            b'[' | b'{'
                if !in_str && (i == 0 || matches!(bytes[i - 1], b' ' | b'(' | b'[' | b'{')) =>
            {
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Whether a line closes a bracket it never opened, as an element line does
/// when the span's closing bracket is written on the end of it.
fn closes_early(content: &str) -> bool {
    let bytes = content.as_bytes();
    let (mut i, mut depth, mut in_str) = (0, 0i32, false);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'\'' => i += past_apostrophe(bytes, i, in_str) - 1,
            b'#' if !in_str => break,
            b'(' | b'[' | b'{' if !in_str => depth += 1,
            b')' | b']' | b'}' if !in_str => {
                depth -= 1;
                if depth < 0 {
                    return true;
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// A list or map that spans lines: what follows the line ending in `[` or
/// `{`. Each element sits on a line of its own, two spaces deeper, and the
/// closing bracket sits alone at the opening line's indent. A list's element
/// line is one expression, grouped the way an indented argument line is; a
/// map's holds one `key:value` entry. An element line may itself open a span.
///
/// Answers the tokens to splice after the opening bracket, the closing one
/// included, the index of the first line after the span, and the literal as
/// it would be written on one line. The caller holds the line that opened
/// it and decides whether that one-line form would have fit.
struct Spanned {
    tokens: Vec<(Tok, Span, u32)>,
    next: usize,
    one_line: String,
    /// False once the span was refused for its shape; its one-line form is
    /// then a guess and nobody should be told it fits.
    whole: bool,
    /// True when a comment sits among the elements. A comment runs to the
    /// end of its line, so such a span cannot be written on one line.
    commented: bool,
    /// True when a `{ ... }` span contains record field entries (`field: value`).
    is_record: bool,
}

fn gather_span(
    raws: &[&str],
    from: usize,
    indent: usize,
    open: u8,
    open_line: usize,
    diags: &mut Vec<Diagnostic>,
) -> Spanned {
    let (close, closer, what) = match open {
        b'[' => (Tok::RBracket, "]", "list"),
        _ => (Tok::RBrace, "}", "map"),
    };
    let inner = indent + 2;
    let mut tokens = Vec::new();
    let mut parts: Vec<String> = Vec::new();
    let mut whole = true;
    let mut commented = false;
    let mut is_record = false;
    let mut at = from;
    while at < raws.len() {
        let raw = raws[at];
        let number = at + 1;
        let trimmed = raw.trim_end();
        let found = trimmed.len() - trimmed.trim_start().len();
        let content = &trimmed[found..];
        if trimmed.is_empty() {
            diags.push(Diagnostic::new(
                "formatting",
                format!("a {what} that spans lines holds no blank lines"),
                Span::at(number, 1),
            ));
            at += 1;
            continue;
        }
        if raw.trim_end() != raw {
            diags.push(Diagnostic::new(
                "formatting",
                "trailing whitespace is not part of the canonical grammar".to_string(),
                Span::at(number, trimmed.len() + 1),
            ));
        }
        let width = trimmed.chars().count();
        if width > MAX_WIDTH {
            diags.push(Diagnostic::new(
                "formatting",
                format!("a line holds at most {MAX_WIDTH} characters — this one has {width}"),
                Span::at(number, MAX_WIDTH + 1),
            ));
        }
        if content == closer && found == indent {
            tokens.push((close, Span::at(number, found + 1), (found + 2) as u32));
            return Spanned {
                tokens,
                next: at + 1,
                one_line: parts.join(" "),
                whole,
                commented,
                is_record,
            };
        }
        // Anything at or left of the opening indent ends the span, and so
        // does a closing bracket written deeper than it belongs.
        if found <= indent || content == closer {
            diags.push(Diagnostic::new(
                "syntax",
                format!(
                    "a {what} that spans lines closes with `{closer}` alone on a line, at the \
                     indent of the line that opened it"
                ),
                Span::at(number, found + 1),
            ));
            let next = if found <= indent && !content.starts_with(closer) { at } else { at + 1 };
            return Spanned {
                tokens,
                next,
                one_line: parts.join(" "),
                whole: false,
                commented,
                is_record,
            };
        }
        at += 1;
        if found != inner {
            diags.push(Diagnostic::new(
                "formatting",
                format!(
                    "each element of a {what} that spans lines sits on its own line, {inner} \
                     spaces in"
                ),
                Span::at(number, found + 1),
            ));
            continue;
        }
        if content.starts_with('#') {
            commented = true;
            continue;
        }
        if closes_early(content) {
            diags.push(Diagnostic::new(
                "syntax",
                format!(
                    "a {what} that spans lines closes with `{closer}` alone on a line, at the \
                     indent of the line that opened it"
                ),
                Span::at(number, found + content.chars().count()),
            ));
            return Spanned {
                tokens,
                next: at,
                one_line: parts.join(" "),
                whole: false,
                commented,
                is_record,
            };
        }
        // An element line that itself ends by opening a bracket spans too.
        let nested = span_opener(content);
        let lexed = match lex_line(content, number, found + 1) {
            Ok(l) => l,
            Err(d) => {
                diags.push(d);
                continue;
            }
        };
        validate_spacing(&lexed, number, diags);
        let mut text = content.to_string();
        let mut element = lexed.tokens;
        let is_rec_entry = open == b'{'
            && matches!(element.as_slice(), [(Tok::Ident(_), _, _), (Tok::Colon, _, _), ..]);
        if is_rec_entry {
            is_record = true;
        }
        if nested.is_none() && matches!(element.last(), Some((Tok::Arrow, _, _))) {
            let body = match gather_lambda_body(raws, at, inner, &element, diags, !is_rec_entry) {
                Ok(body) => body,
                Err(next) => {
                    let one_line = parts.join(" ");
                    return Spanned { tokens, next, one_line, whole: false, commented, is_record };
                }
            };
            at = body.next;
            whole = false;
            element.extend(body.tokens);
        }
        if let Some(inner_open) = nested {
            let span = gather_span(raws, at, inner, inner_open, number, diags);
            at = span.next;
            let fits = inner
                + content.chars().count()
                + span.one_line.chars().count()
                + 1
                + braced(inner_open);
            if span.whole && !span.commented && fits <= MAX_WIDTH {
                let what = match (inner_open, span.is_record) {
                    (b'[', _) => "list",
                    (_, true) => "record",
                    _ => "map",
                };
                diags.push(Diagnostic::new(
                    "formatting",
                    format!(
                        "this {what} fits on one line ({fits} characters) — a {what} spans \
                         lines only when it does not"
                    ),
                    Span::at(number, inner + content.chars().count()),
                ));
            }
            whole &= span.whole;
            commented |= span.commented;
            text.push_str(&span.one_line);
            text.push_str(if inner_open == b'[' { "]" } else { "}" });
            element.extend(span.tokens);
        }
        if open == b'{' {
            if is_rec_entry {
                if element[2..].iter().any(|(t, _, _)| matches!(t, Tok::Arrow)) {
                    whole = false;
                } else if let Some((k, rest)) = text.split_once(':') {
                    let val = rest.trim_start();
                    text = match nested.is_none() && spaced_at_top(val) {
                        true => format!("{k}:({val})"),
                        false => format!("{k}:{val}"),
                    };
                }
                let mut iter = element.into_iter();
                tokens.push(iter.next().expect("field ident"));
                tokens.push(iter.next().expect("field colon"));
                let value: Vec<_> = iter.collect();
                if !value.is_empty() {
                    let first = value[0].1;
                    let last = value.last().map_or(first.col, |t| t.2);
                    tokens.push((Tok::LGroup, first, first.col));
                    tokens.extend(value);
                    tokens.push((Tok::RGroup, Span::at(number, last as usize), last));
                }
            } else {
                if nested.is_none() && spaced_at_top(content) {
                    diags.push(Diagnostic::new(
                        "syntax",
                        "a map that spans lines holds one `key:value` entry to a line".to_string(),
                        Span::at(number, found + 1),
                    ));
                }
                tokens.extend(element);
            }
        } else {
            if nested.is_none() && spaced_at_top(content) {
                text = format!("({text})");
            }
            let first = element.first().map_or(Span::at(number, found + 1), |t| t.1);
            let last = element.last().map_or(first.col, |t| t.2);
            tokens.push((Tok::LGroup, first, first.col));
            tokens.extend(element);
            tokens.push((Tok::RGroup, Span::at(number, last as usize), last));
        }
        parts.push(text);
    }
    diags.push(Diagnostic::new(
        "syntax",
        format!(
            "this {what} is never closed — a {what} that spans lines closes with `{closer}` \
             alone at column {}",
            indent + 1
        ),
        Span::at(open_line, indent + 1),
    ));
    Spanned { tokens, next: at, one_line: parts.join(" "), whole: false, commented, is_record }
}

/// A lambda body held by an element of a list or record that spans lines: the
/// lines under the element's `->`, and (when `needs_close` is true) the `)`
/// that closes them at the element's indent. The lines are lexed as a file of
/// their own, moved left to the margin, so a body may hold anything a body at
/// the top level holds, and their spans are moved back.
struct LambdaBody {
    /// The body as one token, then the closing line's tokens (if any).
    tokens: Vec<(Tok, Span, u32)>,
    next: usize,
}

fn gather_lambda_body(
    raws: &[&str],
    from: usize,
    indent: usize,
    head: &[(Tok, Span, u32)],
    diags: &mut Vec<Diagnostic>,
    needs_close: bool,
) -> Result<LambdaBody, usize> {
    let arrow = head.last().map(|t| t.1).unwrap_or(Span::at(from, indent + 1));
    let margin = indent + 2;
    let depth = |raw: &str| raw.len() - raw.trim_start().len();
    let mut end = from;
    while end < raws.len() && (raws[end].trim().is_empty() || depth(raws[end]) > indent) {
        end += 1;
    }
    if !needs_close {
        while end > from && raws[end - 1].trim().is_empty() {
            end -= 1;
        }
    }
    if end == from {
        diags.push(Diagnostic::new(
            "syntax",
            "a lambda whose `->` ends the line takes the lines indented under it as its body, \
             and there are none"
                .to_string(),
            arrow,
        ));
        return Err(from);
    }
    let close = if needs_close {
        let close = raws.get(end).map(|raw| raw.trim_end());
        let Some(close) = close.filter(|c| depth(c) == indent && c[indent..].starts_with(')'))
        else {
            diags.push(Diagnostic::new(
                "syntax",
                format!(
                    "a lambda that spans lines closes with `)` at column {}, under the line that \
                     opened it",
                    indent + 1
                ),
                Span::at(end + 1, indent + 1),
            ));
            return Err(end);
        };
        Some(close)
    } else {
        None
    };
    let mut source = String::new();
    for (k, raw) in raws[from..end].iter().enumerate() {
        if !raw.trim().is_empty() && depth(raw) < margin {
            diags.push(Diagnostic::new(
                "formatting",
                format!("a lambda's body sits {margin} spaces in, two deeper than its `->` line"),
                Span::at(from + k + 1, depth(raw) + 1),
            ));
            return Err(end);
        }
        source.push_str(raw.get(margin..).unwrap_or(""));
        source.push('\n');
    }
    let body = match lex(&source) {
        Ok(lexed) => lexed.lines,
        Err(found) => {
            diags.extend(found.into_iter().map(|mut d| {
                d.span = moved(d.span, from, margin);
                d
            }));
            return Err(end);
        }
    };
    let mut body: Vec<Line> = body.into_iter().map(|l| moved_line(l, from, margin)).collect();
    if let Some(close) = close {
        let closing = match lex_line(&close[indent..], end + 1, indent + 1) {
            Ok(l) => l.tokens,
            Err(d) => {
                diags.push(d);
                return Err(end);
            }
        };
        let head_line = Line { number: from, indent, tokens: head.to_vec() };
        let close_line = Line { number: end + 1, indent, tokens: closing.clone() };
        if let Some(fits) = lambda_fits(&head_line, &body, &close_line) {
            diags.push(Diagnostic::new(
                "formatting",
                format!(
                    "this lambda fits on one line ({fits} characters) — a lambda spans lines only \
                     when it does not"
                ),
                arrow,
            ));
        }
        let mut tokens = vec![(Tok::Body(std::mem::take(&mut body)), arrow, arrow.col)];
        tokens.extend(closing);
        Ok(LambdaBody { tokens, next: end + 1 })
    } else {
        Ok(LambdaBody {
            tokens: vec![(Tok::Body(std::mem::take(&mut body)), arrow, arrow.col)],
            next: end,
        })
    }
}

/// A span lexed from lines moved `cols` left and starting `lines` down, put
/// back where the source has it.
fn moved(span: Span, lines: usize, cols: usize) -> Span {
    Span::at(span.line as usize + lines, span.col as usize + cols)
}

fn moved_line(line: Line, lines: usize, cols: usize) -> Line {
    let tokens = line
        .tokens
        .into_iter()
        .map(|(tok, span, end)| {
            let tok = match tok {
                Tok::Body(inner) => {
                    Tok::Body(inner.into_iter().map(|l| moved_line(l, lines, cols)).collect())
                }
                tok => tok,
            };
            (tok, moved(span, lines, cols), end + cols as u32)
        })
        .collect();
    Line { number: line.number + lines, indent: line.indent + cols, tokens }
}

/// One meaning, one rendering: a statement split across `.` continuation
/// lines is only legal when the spliced one-line form would not fit.
fn check_needless_continuation(
    line: &Line,
    pieces: &mut Vec<(usize, usize, Span)>,
    diags: &mut Vec<Diagnostic>,
) {
    pieces.clear();
    for (_, span, end) in &line.tokens {
        let end = *end as usize;
        match pieces.last_mut() {
            Some(piece) if piece.2.line == span.line => piece.1 = end,
            _ => pieces.push((span.col as usize, end, *span)),
        }
    }
    if pieces.len() < 2 {
        return;
    }
    // A list or map that spans lines measures its own one-line form.
    let spans = line
        .tokens
        .windows(2)
        .any(|w| matches!(w[0].0, Tok::LBracket | Tok::LBrace) && w[1].1.line > w[0].1.line);
    if spans {
        return;
    }
    let mut width = pieces[0].1 - 1;
    for piece in &pieces[1..] {
        width += 1 + (piece.1 - piece.0);
    }
    if width > MAX_WIDTH {
        return;
    }
    // A statement that opens an indented block is read as one long line, so
    // somebody who wrote `for x in xs` and indented under it is told their
    // statement fits on one line — true of the tokens, and nothing to do with
    // what they meant. kanso has no form that opens a block this way.
    if let Some((Tok::Ident(head), span, _)) = line.tokens.first() {
        if let Some(instead) = kanso_form_for(head) {
            diags.push(Diagnostic::new(
                "syntax",
                format!("kanso has no `{head}` — {instead}"),
                *span,
            ));
            return;
        }
    }
    diags.push(Diagnostic::new(
        "formatting",
        format!("needless continuation: this statement fits on one line ({width} characters)"),
        pieces[1].2,
    ));
}

/// What kanso uses instead of a keyword the reader brought with them. Only
/// the ones that open a block reach here, because only those are mistaken for
/// a continued statement.
fn kanso_form_for(head: &str) -> Option<&'static str> {
    match head {
        "for" | "while" | "loop" | "repeat" | "until" => {
            Some("repetition is recursion, and a chain of list verbs covers most of it")
        }
        "def" | "func" | "function" | "define" => Some("a function is `fn name params`"),
        "class" | "struct" | "record" | "data" => {
            Some("a record is `type name` with its fields indented under it")
        }
        "switch" | "match" | "case" | "when" => {
            Some("dispatch is one arm per shape, written as separate `fn` clauses")
        }
        "try" | "catch" | "except" | "rescue" => {
            Some("what went wrong is a value like any other, and an arm takes it")
        }
        _ => None,
    }
}

/// The annotation an IO box took, `<int>effect`, before lines ran in the order
/// they are written (#2574).
pub const NO_EFFECT_TYPE: &str = "there is no effect type: a function that does IO answers what \
                                  its last line answers, so write that one's type";

/// `.>` ran an effect and handed its answer on, and lines do that now, in the
/// order they are written (#2574). `.?` caught a failure and `.!` said more
/// about one, when a failure was a second way out of a function (#2570).
#[cold]
fn retired_chain(mark: char, span: Span) -> Diagnostic {
    let instead = match mark {
        '>' => {
            "a line that does IO runs where it stands, so name its answer and use it on the \
             next line, `text = os/read_file path`"
        }
        _ => "what went wrong is a value, so give the function it is handed to an arm for it",
    };
    Diagnostic::new("syntax", format!("there is no `.{mark}`: {instead}"), span)
}

struct Scanner<'a> {
    chars: Vec<char>,
    /// The line as it was written. `pos` indexes characters, so this is only
    /// safe to slice with when the two agree — which `ascii` records.
    src: &'a str,
    /// Every byte of the line is one character wide, so a character index is
    /// a byte index and a word can be copied rather than re-encoded.
    ascii: bool,
    pos: usize,
    line: usize,
    col_offset: usize,
}

thread_local! {
    /// Character buffers a `Scanner` borrows and gives back.
    ///
    /// `pos` is the column a caret goes under, so the scanner indexes
    /// characters rather than bytes and has to have the line as a `Vec<char>`
    /// to do it. Collecting a fresh one per line was 1,997 of the front end's
    /// allocation blocks, for a vector that dies at the end of the line it was
    /// built for.
    ///
    /// A pool rather than one buffer, because scanners nest: an interpolation
    /// lexes its inner text with a scanner of its own while the outer scanner
    /// still holds the line the interpolation is written on. The pool ends up
    /// holding one buffer per level of nesting reached, each grown to the
    /// longest line it ever took.
    static CHAR_BUFS: std::cell::RefCell<Vec<Vec<char>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

impl<'a> Scanner<'a> {
    fn new(content: &'a str, line: usize, col_offset: usize) -> Scanner<'a> {
        let mut chars = CHAR_BUFS.with(|pool| pool.borrow_mut().pop()).unwrap_or_default();
        // On an ascii line every byte is a character, so the bytes are widened
        // rather than decoded.
        let ascii = content.is_ascii();
        match ascii {
            true => chars.extend(content.bytes().map(char::from)),
            false => chars.extend(content.chars()),
        }
        Scanner { chars, src: content, ascii, pos: 0, line, col_offset }
    }
}

impl Drop for Scanner<'_> {
    fn drop(&mut self) {
        let mut chars = std::mem::take(&mut self.chars);
        chars.clear();
        CHAR_BUFS.with(|pool| pool.borrow_mut().push(chars));
    }
}

/// A statement whose last token is a text block: the part before the `"""`
/// lexes as an ordinary line, and the block's lines become one string token
/// spanning them. The token's own span stays on the opening line, where the
/// reader's eye is, while an interpolation inside the block reports against
/// the line it was written on.
fn lex_line_with_block(
    prefix: &str,
    line: usize,
    col_offset: usize,
    open_col: usize,
    body: &[(usize, String)],
) -> Result<LexedLine, Diagnostic> {
    let mut lexed = lex_line(prefix, line, col_offset)?;
    let mut parts = Vec::new();
    let mut lit = String::new();
    for (number, text) in body {
        let mut s = Scanner::new(text, *number, 1);
        s.block_text(&mut parts, &mut lit)?;
        lit.push('\n');
    }
    if !lit.is_empty() {
        parts.push(StrPart::Lit(lit));
    }
    if body.len() < 2 {
        return Err(Diagnostic::new(
            "formatting",
            "a text block holds two or more lines; one line is written `\"...\"`".to_string(),
            Span::at(line, open_col),
        ));
    }
    lexed.tokens.push((Tok::Str(parts), Span::at(line, open_col), (open_col + 3) as u32));
    Ok(lexed)
}

fn lex_line(content: &str, line: usize, col_offset: usize) -> Result<LexedLine, Diagnostic> {
    let mut s = Scanner::new(content, line, col_offset);
    // A line's tokens are gathered in a buffer kept between lines and moved out
    // at the end into a vector of exactly their length. The vector is kept for
    // the whole parse, so its spare capacity was resident at the front end's
    // peak, and growing it by doubling was an allocation per step besides. A
    // nested call, for an interpolation, finds the buffer taken and starts an
    // empty one.
    let mut tokens = LINE.with(std::cell::Cell::take);
    while s.pos < s.chars.len() {
        let c = s.chars[s.pos];
        let span = s.span();
        if c == ' ' {
            s.pos += 1;
            continue;
        }
        if c == '#' {
            break;
        }
        if c == '/' && s.peek(1) == Some('/') {
            return Err(Diagnostic::new("formatting", "comments are `#`".to_string(), span));
        }
        if c.is_ascii_digit() {
            let tok = s.lex_int()?;
            tokens.push((tok, span, s.span().col));
            continue;
        }
        // A minus touching a digit folds into the literal, and spacing decides
        // which minus that is (ruled 2026-09-30): binary minus takes a space on
        // each side, so a `-` with a space before it and a digit after it is a
        // negative number. `f -3` passes -3 and `[1 -3 4]` holds three. With no
        // space before it the `-` is binary after anything a value ends with,
        // and the spacing check names `3 - 3` when that is `3-3`.
        if c == '-' && s.peek(1).is_some_and(|d| d.is_ascii_digit()) {
            let spaced =
                tokens.last().is_some_and(|(_, _, end): &(Tok, Span, u32)| span.col > *end);
            let prefix = spaced
                || !matches!(
                    tokens.last(),
                    Some((
                        Tok::Ident(_)
                            | Tok::Int(_)
                            | Tok::Float(_)
                            | Tok::Str(_)
                            | Tok::RParen
                            | Tok::RGroup
                            | Tok::RBracket,
                        _,
                        _
                    ))
                );
            if prefix {
                s.pos += 1;
                let tok = match s.lex_int()? {
                    Tok::Int(n) => Tok::Int(-n),
                    Tok::Float(x) => Tok::Float(-x),
                    other => other,
                };
                tokens.push((tok, span, s.span().col));
                continue;
            }
        }
        if c.is_ascii_lowercase() || c == '_' {
            let tok = s.lex_word()?;
            tokens.push((tok, span, s.span().col));
            continue;
        }
        if c.is_ascii_uppercase() {
            return Err(Diagnostic::new(
                "formatting",
                "identifiers are snake_case, all lowercase, always".to_string(),
                span,
            ));
        }
        if c == '"' {
            let tok = s.lex_string()?;
            tokens.push((tok, span, s.span().col));
            continue;
        }
        if c == '\'' {
            let tok = s.lex_byte()?;
            tokens.push((tok, span, s.span().col));
            continue;
        }
        if c == ',' {
            return Err(Diagnostic::new(
                "formatting",
                "kanso has no commas; enumerations are space-separated".to_string(),
                span,
            ));
        }
        if c == '.' {
            if let Some(retired @ ('>' | '!' | '?')) = s.peek(1) {
                return Err(retired_chain(retired, span));
            }
        }
        if c == ':' && s.peek(1) == Some('<') {
            return Err(Diagnostic::new("syntax", NO_EFFECT_TYPE.to_string(), s.span()));
        }
        let tok = match c {
            '(' => Some(Tok::LParen),
            ')' => Some(Tok::RParen),
            '[' => Some(Tok::LBracket),
            ']' => Some(Tok::RBracket),
            '@' => Some(Tok::At),
            '{' => Some(Tok::LBrace),
            '}' => Some(Tok::RBrace),
            ':' => Some(Tok::Colon),
            '.' => {
                // a dot pressed tight against both neighbors reads a field
                // (u.name); with air around it, it is the pipe
                let tight_left = s.pos > 0
                    && s.chars.get(s.pos - 1).is_some_and(|p| {
                        p.is_ascii_alphanumeric() || *p == '_' || *p == ')' || *p == ']'
                    });
                let tight_right =
                    s.chars.get(s.pos + 1).is_some_and(|n| n.is_ascii_lowercase() || *n == '_');
                Some(if tight_left && tight_right { Tok::Dot } else { Tok::Pipe })
            }
            _ => None,
        };
        if let Some(tok) = tok {
            s.pos += 1;
            tokens.push((tok, span, s.span().col));
            continue;
        }
        if c == '-' && s.peek(1) == Some('>') {
            s.pos += 2;
            tokens.push((Tok::Arrow, span, s.span().col));
            continue;
        }
        if c == '>' && s.peek(1) == Some('>') {
            s.pos += 2;
            tokens.push((Tok::Seq, span, s.span().col));
            continue;
        }
        if c == '=' && s.peek(1) != Some('=') {
            s.pos += 1;
            tokens.push((Tok::Bind, span, s.span().col));
            continue;
        }
        if c == '&' && s.peek(1).is_some_and(|n| n.is_ascii_alphabetic() || n == '_') {
            let hugs = tokens.last().is_some_and(|(t, _, end)| ends_value(t) && *end == span.col);
            if !hugs {
                s.pos += 1;
                tokens.push((Tok::Held, span, s.span().col));
                continue;
            }
        }
        // The two-character spellings come first in OPS, so `>=` is found
        // before `>`. Compared a character at a time: building the pair as a
        // `String` to compare against was an allocation per operator.
        let next = s.peek(1);
        if let Some(op) = OPS.iter().find(|op| match op.as_bytes() {
            [a, b] => c == *a as char && next == Some(*b as char),
            [a] => c == *a as char,
            _ => false,
        }) {
            s.pos += op.len();
            tokens.push((Tok::Op(op), span, s.span().col));
            continue;
        }
        // `xs[i]!` was a read that failed where the plain one answers `none`,
        // and it went with the failures (#2570).
        if c == '!' && matches!(tokens.last(), Some((Tok::RBracket, ..))) {
            return Err(Diagnostic::new(
                "syntax",
                "an index takes no `!`: a read that finds nothing answers `none`, and an \
                 arm takes it"
                    .to_string(),
                span,
            ));
        }
        return Err(Diagnostic::new("syntax", format!("unexpected character `{c}`"), span));
    }
    let mut exact = Vec::with_capacity(tokens.len());
    exact.append(&mut tokens);
    LINE.with(|line| line.set(tokens));
    Ok(LexedLine { tokens: exact })
}

thread_local! {
    static LINE: std::cell::Cell<Vec<(Tok, Span, u32)>> = const { std::cell::Cell::new(Vec::new()) };
}

impl Scanner<'_> {
    fn span(&self) -> Span {
        Span::at(self.line, self.col_offset + self.pos)
    }

    /// `past_apostrophe` over the scanner's characters.
    fn past_apostrophe(&self) -> usize {
        match (self.peek(1), self.peek(2), self.peek(3)) {
            (Some('\\'), Some(_), Some('\'')) => 4,
            (Some(held), Some('\''), _) if held != '\\' => 3,
            _ => 1,
        }
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.pos + ahead).copied()
    }

    fn lex_int(&mut self) -> Result<Tok, Diagnostic> {
        let start = self.pos;
        // `0x` and `0b` spell an integer in base sixteen or two (ruled
        // 2026-10-13). The prefix is lower case; hex digits may be either.
        if self.chars[start] == '0' && matches!(self.peek(1), Some('x') | Some('b')) {
            return self.lex_radix(start);
        }
        while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        let is_float =
            self.peek(0) == Some('.') && self.peek(1).is_some_and(|c| c.is_ascii_digit());
        if is_float {
            self.pos += 1;
            while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        }
        // An exponent makes a float: `1e-8`, `6.02e23`.
        if self.peek(0) == Some('e') {
            return self.lex_exponent(start);
        }
        if is_float {
            let text: String = self.chars[start..self.pos].iter().collect();
            let value = text.parse::<f64>().expect("digit-dot-digit parses as f64");
            return Ok(Tok::Float(value));
        }
        // Eighteen digits always fit a u64, so a literal that short is summed
        // where it lies. Collecting it into a `String` and handing that to
        // `BigInt`'s parser was an allocation and a general radix conversion
        // per integer literal.
        if self.pos - start <= 18 {
            let value = self.chars[start..self.pos]
                .iter()
                .fold(0u64, |n, c| n * 10 + u64::from(*c as u8 - b'0'));
            return Ok(Tok::Int(BigInt::from(value)));
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        let value = text.parse::<BigInt>().expect("digits parse as BigInt");
        Ok(Tok::Int(value))
    }

    /// `','` is the int 44: a byte written as the character it stands for
    /// (ruled 2026-12-25). It is an int token, so nothing past the lexer
    /// knows how it was spelled.
    #[cold]
    fn lex_byte(&mut self) -> Result<Tok, Diagnostic> {
        let span = self.span();
        let refused = |said: String| Err(Diagnostic::new("syntax", said, span));
        let rest = &self.chars[self.pos + 1..];
        let (byte, wide) = match rest {
            ['\\', escaped, '\'', ..] => match escaped {
                '\'' | '\\' => (*escaped, 4),
                'n' => ('\n', 4),
                'r' => ('\r', 4),
                't' => ('\t', 4),
                other => return refused(format!("unknown escape `\\{other}`")),
            },
            ['\'', '\'', ..] => {
                return refused("the byte of a single quote is written `'\\''`".to_string());
            }
            ['\'', ..] => {
                return refused(
                    "a byte literal holds one character, and `''` has none".to_string(),
                );
            }
            [held, '\'', ..] if *held != '\\' => (*held, 3),
            _ => return refused(self.more_than_a_byte(rest)),
        };
        if !byte.is_ascii() {
            let bytes = byte.len_utf8();
            return refused(format!(
                "`{byte}` is {bytes} bytes of utf-8, and a byte literal holds one"
            ));
        }
        self.pos += wide;
        Ok(Tok::Int(BigInt::from(u32::from(byte))))
    }

    /// What to say of a `'` that no single character and `'` follow: a string
    /// in the wrong quotes when it closes further on, or one left open.
    fn more_than_a_byte(&self, rest: &[char]) -> String {
        match rest.iter().position(|c| *c == '\'') {
            Some(end) => {
                let held: String = rest[..end].iter().collect();
                format!("single quotes hold one byte; a string is written `\"{held}\"`")
            }
            None => "a byte literal closes with a `'` after its one character".to_string(),
        }
    }

    fn lex_radix(&mut self, start: usize) -> Result<Tok, Diagnostic> {
        let (radix, name) = match self.chars[start + 1] {
            'x' => (16, "hex"),
            _ => (2, "binary"),
        };
        self.pos = start + 2;
        let digits = self.pos;
        while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_alphanumeric() {
            self.pos += 1;
        }
        let text: String = self.chars[digits..self.pos].iter().collect();
        let span = Span::at(self.line, self.col_offset + start);
        let written: String = self.chars[start..self.pos].iter().collect();
        if text.is_empty() {
            return Err(Diagnostic::new(
                "syntax",
                format!("`{written}` has no digits; a {name} literal needs at least one"),
                span,
            ));
        }
        if let Some(bad) = text.chars().find(|c| !c.is_digit(radix)) {
            return Err(Diagnostic::new(
                "syntax",
                format!("`{bad}` is not a {name} digit in `{written}`"),
                span,
            ));
        }
        let value = BigInt::parse_bytes(text.as_bytes(), radix).expect("checked digits parse");
        Ok(Tok::Int(value))
    }

    fn lex_exponent(&mut self, start: usize) -> Result<Tok, Diagnostic> {
        self.pos += 1;
        if matches!(self.peek(0), Some('-') | Some('+')) {
            self.pos += 1;
        }
        let digits = self.pos;
        while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        let written: String = self.chars[start..self.pos].iter().collect();
        if self.pos == digits {
            return Err(Diagnostic::new(
                "syntax",
                format!(
                    "`{written}` has no exponent digits; write it as `{written}1` or drop the `e`"
                ),
                Span::at(self.line, self.col_offset + start),
            ));
        }
        let value = written.parse::<f64>().expect("digits with an exponent parse as f64");
        Ok(Tok::Float(value))
    }

    /// The word from `start`, refused for the `!` after it. The mark named a
    /// function that failed where its plain twin answered `none`, and there
    /// is no failure left for it to name (#2570).
    #[cold]
    fn banged_name(&self, start: usize) -> Diagnostic {
        let word: String = self.chars[start..self.pos].iter().collect();
        Diagnostic::new(
            "naming",
            format!(
                "a name takes no `!`: `{word}` answers what went wrong as a value, and an \
                 arm takes it"
            ),
            self.span(),
        )
    }

    fn lex_word(&mut self) -> Result<Tok, Diagnostic> {
        let start = self.pos;
        while self.pos < self.chars.len()
            && (self.chars[self.pos].is_ascii_lowercase()
                || self.chars[self.pos].is_ascii_digit()
                || self.chars[self.pos] == '_')
        {
            self.pos += 1;
            // a slash pressed tight between word characters qualifies a name
            // (json/decode); division between named values breathes, like the
            // pipe and unlike nothing else
            if self.chars.get(self.pos) == Some(&'/')
                && self.chars.get(self.pos + 1).is_some_and(|n| n.is_ascii_lowercase() || *n == '_')
            {
                self.pos += 1;
            }
        }
        // the one naming sigil, terminal only: `?` marks a predicate
        match self.peek(0) {
            Some('?') => self.pos += 1,
            Some('!') if self.peek(1) != Some('=') => return Err(self.banged_name(start)),
            _ => {}
        }
        // A word is built from ascii characters by the loop above, so on a
        // line that is ascii throughout, `start` and `pos` are byte offsets
        // into `src` and the word is one copy rather than a re-encode per
        // character. `String::from_iter<&char>` under `lex_line` was 361,176
        // instructions before this.
        // Borrowed rather than copied: `Name::new` keeps its own copy, so the
        // `String` this used to build lived for one match and was freed, an
        // allocation per identifier.
        let src = self.src;
        let owned: String;
        let word: &str = match self.ascii {
            true => &src[start..self.pos],
            false => {
                owned = self.chars[start..self.pos].iter().collect();
                &owned
            }
        };
        if word.len() > 1 && word.starts_with('_') {
            return Err(Diagnostic::new(
                "naming",
                "leading underscores are retired: privacy is `pub`'s absence, \
                 and `_` alone is the wildcard"
                    .to_string(),
                self.span(),
            ));
        }
        Ok(match word {
            "_" => Tok::Underscore,
            // `and` and `or` are spelled, not punctuated: a reader says them
            // aloud the way they mean them, and `&` `|` stay with the bits
            "and" => Tok::Op("and"),
            "or" => Tok::Op("or"),
            "not" => Tok::Op("not"),
            "fn" => Tok::KwFn,
            "return" => Tok::KwReturn,
            "type" => Tok::KwType,
            "pub" => Tok::KwPub,
            "import" => Tok::KwImport,
            _ => Tok::Ident(Name::new(word)),
        })
    }

    /// `{expr}` in either string form: the braces wrap the expression exactly
    /// and it is lexed as a line of its own, so what it reports points at the
    /// column it was written in.
    fn interpolation(&mut self) -> Result<StrPart, Diagnostic> {
        let interp_span = self.span();
        self.pos += 1;
        let start = self.pos;
        let mut depth = 1;
        while depth > 0 {
            match self.peek(0) {
                Some('{') => depth += 1,
                Some('}') => depth -= 1,
                Some('\'') => self.pos += self.past_apostrophe() - 1,
                Some(_) => {}
                None => {
                    let msg = "unterminated interpolation".to_string();
                    return Err(Diagnostic::new("syntax", msg, interp_span));
                }
            }
            self.pos += 1;
        }
        let inner: String = self.chars[start..self.pos - 1].iter().collect();
        if inner != inner.trim() || inner.is_empty() {
            let msg = "interpolation braces wrap the expression exactly, with no padding";
            return Err(Diagnostic::new("formatting", msg.to_string(), interp_span));
        }
        let col = self.col_offset + start;
        let lexed = lex_line(&inner, self.line, col)?;
        Ok(StrPart::Interp(lexed.tokens))
    }

    /// One line of a text block. The quoting a one-line literal needs is
    /// gone — a quote is a quote and the line ends where it ends — so the
    /// escapes that spell those two things are refused rather than merely
    /// unnecessary: one value, one spelling, and no formatter to choose.
    fn block_text(&mut self, parts: &mut Vec<StrPart>, lit: &mut String) -> Result<(), Diagnostic> {
        while let Some(c) = self.peek(0) {
            match c {
                '\\' => {
                    let escaped = self.peek(1).ok_or_else(|| {
                        Diagnostic::new("syntax", "unterminated escape".to_string(), self.span())
                    })?;
                    let resolved = match escaped {
                        '\\' => '\\',
                        '{' => '{',
                        'r' => '\r',
                        't' => '\t',
                        'n' => {
                            let said = "a newline inside a text block is a line break, not `\\n`";
                            return Err(Diagnostic::new(
                                "formatting",
                                said.to_string(),
                                self.span(),
                            ));
                        }
                        '"' => {
                            let said = "a quote inside a text block is written plainly";
                            return Err(Diagnostic::new(
                                "formatting",
                                said.to_string(),
                                self.span(),
                            ));
                        }
                        other => {
                            let msg = format!("unknown escape `\\{other}`");
                            return Err(Diagnostic::new("syntax", msg, self.span()));
                        }
                    };
                    lit.push(resolved);
                    self.pos += 2;
                }
                '{' => {
                    if !lit.is_empty() {
                        parts.push(StrPart::Lit(std::mem::take(lit)));
                    }
                    parts.push(self.interpolation()?);
                }
                other => {
                    lit.push(other);
                    self.pos += 1;
                }
            }
        }
        Ok(())
    }

    fn lex_string(&mut self) -> Result<Tok, Diagnostic> {
        let open_span = self.span();
        self.pos += 1;
        let mut parts = Vec::new();
        let mut lit = String::new();
        loop {
            let Some(c) = self.peek(0) else {
                return Err(Diagnostic::new(
                    "syntax",
                    "unterminated string".to_string(),
                    open_span,
                ));
            };
            match c {
                '"' => {
                    self.pos += 1;
                    if !lit.is_empty() {
                        parts.push(StrPart::Lit(lit));
                    }
                    return Ok(Tok::Str(parts));
                }
                '\\' => {
                    let escaped = self.peek(1).ok_or_else(|| {
                        Diagnostic::new("syntax", "unterminated escape".to_string(), self.span())
                    })?;
                    let resolved = match escaped {
                        '"' => '"',
                        '\\' => '\\',
                        '{' => '{',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        other => {
                            let msg = format!("unknown escape `\\{other}`");
                            return Err(Diagnostic::new("syntax", msg, self.span()));
                        }
                    };
                    lit.push(resolved);
                    self.pos += 2;
                }
                '{' => {
                    if !lit.is_empty() {
                        parts.push(StrPart::Lit(std::mem::take(&mut lit)));
                    }
                    parts.push(self.interpolation()?);
                }
                other => {
                    lit.push(other);
                    self.pos += 1;
                }
            }
        }
    }
}

/// Whether a value can end at this token, so that what comes next may be an
/// operator on it.
fn ends_value(t: &Tok) -> bool {
    matches!(
        t,
        Tok::Ident(_)
            | Tok::Int(_)
            | Tok::Float(_)
            | Tok::Str(_)
            | Tok::RParen
            | Tok::RGroup
            | Tok::RBracket
    )
}

/// Whether the token at `at` begins a type: an annotation's colon stands
/// before it, or it is the key or the value of a `map[K V]` that is a type
/// itself, whatever slices it is held in. A brace on the line leaves the map
/// alone, since `{ "k":map[f [] x] }` reads a value by that name.
fn begins_a_type(tokens: &[(Tok, Span, u32)], at: usize) -> bool {
    let unsliced = |mut at: usize| {
        while at >= 2
            && matches!((&tokens[at - 2].0, &tokens[at - 1].0), (Tok::LBracket, Tok::RBracket))
        {
            at -= 2;
        }
        at
    };
    let of_a_map = |at: usize| {
        at >= 2
            && matches!((&tokens[at - 2].0, &tokens[at - 1].0), (Tok::Ident(n), Tok::LBracket) if n == "map")
            && begins_a_type(tokens, at - 2)
            && !tokens[..at].iter().any(|(t, ..)| matches!(t, Tok::LBrace))
    };
    let at = unsliced(at);
    match at.checked_sub(1).map(|before| &tokens[before].0) {
        Some(Tok::Colon) => true,
        Some(Tok::LBracket) => of_a_map(at),
        Some(Tok::Ident(_)) => of_a_map(unsliced(at - 1)),
        _ => false,
    }
}

fn required_gap(prev: &Tok, next: &Tok) -> usize {
    match (prev, next) {
        (_, Tok::RParen) | (_, Tok::RGroup) | (_, Tok::RBracket) => 0,
        (Tok::LParen, _) | (Tok::LGroup, _) | (Tok::LBracket, _) => 0,
        (_, Tok::Colon) => 0,
        // field access hugs both neighbors: u.age
        (_, Tok::Dot) | (Tok::Dot, _) => 0,
        // the partial sigil hugs its name: &add 2
        (Tok::Held, Tok::Ident(_)) => 0,
        // the as-pattern's sigil hugs both sides: r@(rect w h)
        (_, Tok::At) | (Tok::At, _) => 0,
        // A map's braces hold their contents apart — `{ "a":1 "b":2 }` — but
        // the empty pair has no contents to hold, so it closes on itself and
        // `{ }` is the non-canonical spelling of it.
        (Tok::LBrace, Tok::RBrace) => 0,
        _ => 1,
    }
}

fn validate_spacing(lexed_line: &LexedLine, line: usize, diags: &mut Vec<Diagnostic>) {
    for (at, pair) in lexed_line.tokens.windows(2).enumerate() {
        let (prev, _, prev_end) = &pair[0];
        let (next, next_span, _) = &pair[1];
        let gap = (next_span.col as usize).saturating_sub(*prev_end as usize);
        if matches!(prev, Tok::Colon) {
            if gap > 1 {
                diags.push(Diagnostic::new(
                    "formatting",
                    "canonical form requires at most one space here".to_string(),
                    Span::at(line, next_span.col as usize),
                ));
            }
            continue;
        }
        if matches!(
            (prev, next),
            (Tok::Ident(_) | Tok::RParen | Tok::RGroup | Tok::RBracket, Tok::LBracket)
        ) {
            if gap > 1 {
                diags.push(Diagnostic::new(
                    "formatting",
                    "canonical form requires at most one space here".to_string(),
                    Span::at(line, next_span.col as usize),
                ));
            }
            continue;
        }
        // `f(x)` is how every C-shaped language spells a call, so it is the
        // first thing somebody writes here, and the general spacing rule
        // answers it by talking about spaces. Application is a space.
        if let (Tok::Ident(name), Tok::LParen) = (prev, next) {
            if gap == 0 {
                let empty = matches!(lexed_line.tokens.get(at + 2), Some((Tok::RParen, _, _)));
                diags.push(Diagnostic::new(
                    "formatting",
                    match empty {
                        true => format!("application is a space: `{name} ()`"),
                        false => format!(
                            "application is a space, so `{name} x` calls `{name}` — \
                             `{name}(x)` reads as `{name}` applied to nothing, then a \
                             parenthesised `x`"
                        ),
                    },
                    Span::at(line, next_span.col as usize),
                ));
                continue;
            }
        }
        // `&(f 1)` has no name for the sigil to hug, which no spacing fixes.
        // The parser says what `&` wants, so this check leaves it alone.
        let amp = matches!(prev, Tok::Op("&"));
        if amp && !(at > 0 && ends_value(&lexed_line.tokens[at - 1].0)) {
            continue;
        }
        // The ratified slice is prefix — `[]int`, not `int[]` — so an empty
        // bracket pair hugs the type it slices. The pair alone cannot say so:
        // `merge [] left right` passes an empty list and then an argument.
        // What decides is that the pair begins a type (`begins_a_type`).
        let slice_marker = matches!((prev, next), (Tok::RBracket, Tok::Ident(_)))
            && at > 0
            && matches!(lexed_line.tokens[at - 1].0, Tok::LBracket)
            && begins_a_type(&lexed_line.tokens, at - 1);
        let required = match slice_marker {
            true => 0,
            false => required_gap(prev, next),
        };
        // A binary minus is spaced on both sides, and a `-` touching a digit
        // is part of the number, so `3-3` is the one shape that reaches here
        // as a minus with no room around it. Say which spelling is meant.
        let minus = matches!(prev, Tok::Op("-")) || matches!(next, Tok::Op("-"));
        if minus && gap == 0 && required == 1 {
            let side = |k: usize| match lexed_line.tokens.get(k).map(|(t, _, _)| t) {
                Some(Tok::Int(n)) => Some(n.to_string()),
                Some(Tok::Float(x)) => Some(x.to_string()),
                Some(Tok::Ident(name)) => Some(name.to_string()),
                _ => None,
            };
            let (left, right) = match matches!(next, Tok::Op("-")) {
                true => (side(at), side(at + 2)),
                false => (at.checked_sub(1).and_then(side), side(at + 1)),
            };
            let spelled = match (left, right) {
                (Some(l), Some(r)) => format!("`{l} - {r}`"),
                _ => "`a - b`".to_string(),
            };
            diags.push(Diagnostic::new(
                "formatting",
                format!(
                    "binary minus takes a space on each side, {spelled}; a `-` touching \
                     a digit is part of the number"
                ),
                Span::at(line, next_span.col as usize),
            ));
            continue;
        }
        if gap != required {
            let wanted = match required {
                0 => "no space".to_string(),
                _ => "exactly one space".to_string(),
            };
            diags.push(Diagnostic::new(
                "formatting",
                format!("canonical form requires {wanted} here"),
                Span::at(line, next_span.col as usize),
            ));
        }
    }
}

/// Folds each lambda whose `->` ends its line into that line: the lines
/// indented under it become one `Body` token, and the `)` that closes it,
/// alone at the opening line's indent, follows. The last opener is folded
/// first, so a lambda inside another's body is already one token by the time
/// the outer one gathers its lines.
/// The width of a spanning lambda written on one line, when it fits: a body of
/// one line with nothing between it and the lines around it, so a comment or a
/// blank line under the arrow keeps the spanning form. The list rule above
/// measures its one-line form the same way.
fn lambda_fits(head: &Line, body: &[Line], closing: &Line) -> Option<usize> {
    let [line] = body else { return None };
    let on_its_own = line.number == head.number + 1
        && closing.number == line.number + 1
        && line
            .tokens
            .iter()
            .all(|t| t.1.line as usize == line.number && !matches!(t.0, Tok::Body(_)))
        && closing.tokens.iter().all(|t| t.1.line as usize == closing.number);
    if !on_its_own {
        return None;
    }
    let width = |l: &Line| match (l.tokens.first(), l.tokens.last()) {
        (Some(a), Some(z)) => z.2 as usize - a.1.col as usize,
        _ => 0,
    };
    let head_end = head.tokens.last().map(|t| t.2 as usize - 1)?;
    let fits = head_end + 1 + width(line) + width(closing);
    (fits <= MAX_WIDTH).then_some(fits)
}

fn fold_lambda_bodies(mut lines: Vec<Line>, diags: &mut Vec<Diagnostic>) -> Vec<Line> {
    let mut i = lines.len();
    while i > 0 {
        i -= 1;
        if !matches!(lines[i].tokens.last(), Some((Tok::Arrow, _, _))) {
            continue;
        }
        let indent = lines[i].indent;
        let mut end = i + 1;
        while end < lines.len() && lines[end].indent > indent {
            end += 1;
        }
        let arrow = lines[i].tokens.last().map(|t| t.1).unwrap_or(Span::at(lines[i].number, 1));
        if end == i + 1 {
            diags.push(Diagnostic::new(
                "syntax",
                "a lambda whose `->` ends the line takes the lines indented under it as \
                 its body, and there are none"
                    .to_string(),
                arrow,
            ));
            continue;
        }
        let closes = end < lines.len()
            && lines[end].indent == indent
            && matches!(lines[end].tokens.first(), Some((Tok::RParen, _, _)));
        if !closes {
            let at = lines.get(end).map(|l| Span::at(l.number, l.indent + 1)).unwrap_or(arrow);
            diags.push(Diagnostic::new(
                "syntax",
                format!(
                    "a lambda that spans lines closes with `)` at column {}, under the line \
                     that opened it",
                    indent + 1
                ),
                at,
            ));
            continue;
        }
        if let Some(fits) = lambda_fits(&lines[i], &lines[i + 1..end], &lines[end]) {
            diags.push(Diagnostic::new(
                "formatting",
                format!(
                    "this lambda fits on one line ({fits} characters) — a lambda spans lines \
                     only when it does not"
                ),
                arrow,
            ));
        }
        let closing = lines.remove(end);
        let body: Vec<Line> = lines.drain(i + 1..end).collect();
        let head = &mut lines[i];
        head.tokens.push((Tok::Body(body), arrow, arrow.col));
        head.tokens.extend(closing.tokens);
    }
    lines
}
