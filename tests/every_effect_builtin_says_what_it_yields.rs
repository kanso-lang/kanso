//! Every builtin that answers a description says what running it hands over.
//!
//! `desc_yield` decides what a bound continuation receives. For a std wrapper
//! whose body pipes through a declaration — `builtin_listen at . held` — the
//! per-declaration yield answers, because `held` is a group the fixpoint has
//! walked. For a wrapper whose body is a bare builtin call — `net/read c` is
//! `builtin_net_read c.handle`, and nothing follows it — there is no
//! declaration to ask, and the answer comes from a table of builtin names.
//!
//! A name missing from that table falls to the top set. `beat.rs` reads the
//! set to decide whether a loop's carried slot may cross a rewind, so a
//! missing name means the loop keeps the grow-only arena: for a document-sized
//! value that was 248 arena blocks against 2, and a 260 MB peak against 2 MB.
//! Five names were missing — `kill`, `listen`, `accept`, `net_port` and
//! `net_read` — and nothing in the tree could see it, because a table is only
//! as good as whoever last remembered to add to it.
//!
//! So this reads both tables out of the source rather than restating either.
//! Add a builtin that answers a description and forget its yield, and this
//! goes red naming it.
//!
//! Watched red by deleting `net_read`'s arm: `these builtins answer a
//! description and desc_yield does not say what they yield: ["net_read"]`.

/// The inference pass, and the part of it that holds the builtins.
const SOURCE: &str =
    concat!(include_str!("../src/infer.rs"), include_str!("../src/infer/builtins.rs"));

/// The names whose call answers a description: `builtin_set`'s arm answers it for
/// every name `is_effect_builtin` matches, so the list is read off that
/// function's body. The checker asks the same function when it decides
/// whether a declaration's tail answers a box, which is why the names live
/// in one place and not in the arm.
fn answer_a_description(source: &str) -> Vec<String> {
    assert!(
        source.contains("n if is_effect_builtin(n) => EFFECT,"),
        "builtin_set no longer answers EFFECT through is_effect_builtin"
    );
    let at = source.find("pub fn is_effect_builtin").expect("is_effect_builtin is there");
    let rest = &source[at..];
    // the body strips the `builtin_` prefix before it matches, and that
    // literal is not a name; the names start where the match does
    let rest = &rest[rest.find(".unwrap_or(name),").expect("the body is a matches!")..];
    let end = rest.find("\n}\n").map(|e| e + 2).unwrap_or(rest.len());
    let mut names = literals(&rest[..end]);
    // `print` is typed on its own, beside `if`.
    assert!(
        source.contains(r#"if name == "print" {"#),
        "print is no longer typed where this expects it"
    );
    names.push("print".to_string());
    names.sort();
    names
}

/// Every string literal in a stretch of source.
fn literals(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('"') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('"') else { break };
        out.push(rest[..close].to_string());
        rest = &rest[close + 1..];
    }
    out
}

/// The body of `fn desc_yield`, up to the next item.
fn the_yield_table(source: &str) -> &str {
    let at = source.find("fn desc_yield<'a>").expect("desc_yield is there");
    let rest = &source[at..];
    let end = rest.find("\n}\n").map(|e| e + 2).unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn a_builtin_that_answers_a_description_says_what_it_yields() {
    let source = SOURCE;
    let table = the_yield_table(source);
    let named: Vec<String> = literals(table);
    let missing: Vec<String> = answer_a_description(source)
        .into_iter()
        .filter(|n| !named.iter().any(|m| m == n))
        .collect();
    assert!(
        missing.is_empty(),
        "these builtins answer a description and desc_yield does not say what \
         they yield: {missing:?}"
    );
}

/// And the reading is not vacuous: every effect builtin's name is found.
#[test]
fn the_reading_finds_every_effect_builtin() {
    let source = SOURCE;
    let found = answer_a_description(source);
    assert_eq!(
        found,
        [
            "accept",
            "args",
            "concur",
            "contain",
            "dial",
            "env",
            "exists",
            "exit",
            "is_dir",
            "kill",
            "list_dir",
            "listen",
            "make_dir",
            "modified",
            "net_close",
            "net_peer",
            "net_port",
            "net_read",
            "net_read_bytes",
            "net_secure",
            "net_write",
            "now",
            "pool_give",
            "pool_make",
            "pool_take",
            "print",
            "random",
            "random_bytes",
            "read_bytes",
            "read_file",
            "read_line",
            "run",
            "sleep",
            "start",
            "stdin",
            "write",
            "write_err",
            "write_file",
        ],
        "the effect builtins moved"
    );
}
