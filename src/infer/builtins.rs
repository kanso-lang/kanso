//! What each builtin takes and answers.

use super::*;

/// What a parameter annotated `ty` holds once its arm is chosen.
pub fn annotated_set(ty: &str) -> Set {
    match ty {
        "int" => ANY_INT,
        "float64" => FLOAT,
        "string" => STR,
        "bool" => BOOL,
        t if t.ends_with("[]") => LIST,
        t if t.contains('[') => MAP,
        _ => REC,
    }
}

pub fn builtin_set(name: &str, args: &[Set]) -> Set {
    builtin_answer(name, args) & !(KNOWN | RUN)
}

/// Whether a builtin's answer may hold a function it was handed: its answer
/// is, or may hold, a value of any kind.
pub fn may_hand_on(name: &str) -> bool {
    let holds = LIST | MAP | REC | FN | THUNK | DESC;
    let of_text = matches!(name, "builtin_chars" | "builtin_split" | "builtin_keys");
    !of_text && builtin_set(name, &[TOP; 3]) & holds != 0
}

/// `builtin_set`, with a none the builtin can answer marked as known.
pub(super) fn builtin_answer(name: &str, args: &[Set]) -> Set {
    let name = name.strip_prefix("builtin_").unwrap_or(name);
    let arg = |at: usize| args.get(at).copied().unwrap_or(TOP);
    match name {
        "at" => {
            let mut out = MISSING;
            if args[0] & BYTES != 0 {
                out |= INT;
            }
            if args[0] & (LIST | MAP) != 0 {
                out |= TOP;
            }
            if args[0] & STR != 0 {
                out |= STR;
            }
            out
        }
        "append" => BYTES,
        "bytes" => BYTES,
        "to_bytes" => BYTES | MISSING,
        "see" => NONE,
        "base64_spell" => STR,
        "base64_read" => BYTES | MISSING,
        "find2" => INT,
        "find2_below" => INT,
        "number_span" => INT,
        "plain_string" => STR | INT | MISSING,
        "unescape" => STR | MISSING,
        "append_escaped" => BYTES,
        "append_key" => BYTES,
        "append_string" => BYTES,
        // a map's entry at a position: its key, an int or a string, or
        // what it holds; past the last entry, none
        "entry_count" => INT,
        // Only std reaches these two, at positions it has counted, so the
        // none past the end is possible and never known to arrive.
        "key_at" => ANY_INT | STR | NONE,
        "value_at" => TOP | NONE,
        "slice" => (args[0] & (BYTES | LIST | STR)) | MISSING,
        // std/list's rest after a drop: a list from a position on, or none
        // for anything that is not a list
        "rest_from" => LIST | MISSING,
        // std's own measured ranges (#1890): a range the library took from a
        // scan of the same value never leaves it, so it answers no none.
        "slice_in" => args[0] & (BYTES | LIST | STR),
        "utf8" => STR | MISSING,
        "built_text" => STR,
        "render_value" => STR,
        "length" => INT,
        "push" | "concat" | "chars" | "split" | "entries" | "keys" | "values" | "sort"
        | "filter" => LIST,
        "map" => LIST,
        // a list written at a position answers none outside it (kanso#2086),
        // and only an int is a position: a list handed any other key is
        // refused at run time on every engine, so it never answers none
        "put" => {
            let outside = match args.get(1).is_none_or(|k| k & ANY_INT != 0) {
                true => MISSING,
                false => 0,
            };
            match args[0] & (MAP | LIST) {
                LIST => LIST | outside,
                0 | MAP => MAP,
                // Which of the two it is, nobody knows, and a map holds any
                // key: the none is possible and not known to arrive.
                _ => MAP | LIST | (outside & !MISS),
            }
        }
        "delete" => MAP,
        "merge" => REC,
        "join" => STR,
        "replace" => STR,
        "to_int" => ANY_INT | MISSING,
        "to_float" => FLOAT | MISSING,
        "from_code" => STR | MISSING,
        "char_code" => INT,
        "sum" => ANY_INT,
        // A right shift by the zero to sixty-three places the runtime allows
        // makes a non-negative word no larger, so it keeps its bound.
        "bit_shr" => WORD | widths(arg(0)),
        "bit_and" => WORD | bitwise_widths("&", arg(0), arg(1)),
        "bit_or" | "bit_xor" => WORD | bitwise_widths("|", arg(0), arg(1)),
        "bit_not" | "bit_shl" => INT,
        "sqrt" => FLOAT,
        // a float may be NaN or infinite, which rounds to `none`; an int
        // passes through as itself
        "round" => match args[0] & FLOAT != 0 {
            true => ANY_INT | MISSING,
            false => args[0] & ANY_INT,
        },
        n if is_effect_builtin(n) => EFFECT,
        _ => TOP,
    }
}

/// What each builtin takes at each position, by bare name: the tags the
/// interpreter runs it on. `builtin_set` above says what a builtin answers;
/// this says what it is handed, and the two are the compiler's whole account
/// of a builtin's type. At the positions a row counts as checked, the literal
/// check refuses a literal the row leaves out and the none check refuses a
/// none. At every position, the language server narrows a parameter handed
/// straight to a builtin.
///
/// The number after a row is how many of its leading positions the
/// compile-time checks enforce; the language server reads every position.
///
/// A row is a claim about the interpreter, the oracle, and
/// `tests/a_builtin_refuses_what_its_row_leaves_out.rs` checks every one by
/// running each tag a row leaves out and reading the refusal. Its fillers
/// for the other positions are fixed, so a row says what a position refuses
/// when the others hold ordinary values: `put` takes a list at 0 when the
/// key is an int. A position past a row's end, a position holding `TOP`,
/// and a builtin with no row are unconstrained.
///
/// Builtins without a row: the ones whose positions take anything (`print`
/// renders what it is handed, `push` stores it), the chain words and
/// `effect`, which read the box itself, and the ones only std reaches, with
/// a value the program cannot supply. `net/read` and `pool/take` hand their
/// builtin a record's `handle`, and only their own module builds the record.
pub const BUILTIN_TAKES: &[(&str, &[Set], usize)] = &[
    ("append", &[BYTES, ANY_INT | STR | BYTES], 0),
    ("bytes", &[STR], 1),
    ("to_bytes", &[LIST], 1),
    ("base64_spell", &[LIST | BYTES], 1),
    ("base64_read", &[STR], 1),
    ("char_code", &[STR], 1),
    ("chars", &[STR], 1),
    ("concat", &[LIST | BYTES, LIST | BYTES], 2),
    ("entries", &[MAP], 1),
    ("keys", &[MAP], 1),
    ("values", &[MAP], 1),
    ("find2", &[BYTES, ANY_INT, ANY_INT, ANY_INT], 0),
    ("find2_below", &[BYTES, ANY_INT, ANY_INT, ANY_INT, ANY_INT], 0),
    ("number_span", &[BYTES, ANY_INT], 0),
    ("from_code", &[ANY_INT], 1),
    ("join", &[LIST, STR], 2),
    ("length", &[STR | BYTES | LIST | MAP], 1),
    ("push", &[LIST | BYTES], 1),
    ("put", &[MAP | LIST, ANY_INT | STR], 1),
    ("delete", &[MAP, ANY_INT | STR], 1),
    ("slice", &[STR | BYTES | LIST, ANY_INT, ANY_INT], 0),
    ("replace", &[STR, STR, STR], 3),
    ("split", &[STR, STR], 2),
    ("to_float", &[ANY_INT | FLOAT | STR | BYTES], 0),
    ("to_int", &[ANY_INT | STR | BYTES], 0),
    ("utf8", &[BYTES | LIST], 0),
    ("sqrt", &[ANY_INT | FLOAT], 1),
    ("round", &[ANY_INT | FLOAT], 1),
    ("bit_and", &[INT, INT], 2),
    ("bit_or", &[INT, INT], 2),
    ("bit_xor", &[INT, INT], 2),
    ("bit_not", &[INT], 1),
    ("bit_shl", &[INT, INT], 2),
    ("bit_shr", &[INT, INT], 2),
    ("random", &[ANY_INT], 1),
    ("random_bytes", &[INT], 1),
    ("sleep", &[ANY_INT], 1),
    ("write", &[STR], 1),
    ("write_err", &[STR], 1),
    ("exit", &[ANY_INT], 1),
    ("env", &[STR], 1),
    ("exists", &[STR], 1),
    ("is_dir", &[STR], 1),
    ("modified", &[STR], 1),
    ("list_dir", &[STR], 1),
    ("read_bytes", &[STR], 1),
    ("read_file", &[STR], 1),
    ("make_dir", &[STR], 1),
    ("write_file", &[STR, STR | BYTES], 2),
    ("run", &[STR, LIST], 2),
    ("start", &[STR, LIST], 2),
    ("kill", &[ANY_INT], 1),
    ("listen", &[ANY_INT], 1),
    ("dial", &[STR, ANY_INT], 2),
    ("net_write", &[TOP, STR | BYTES], 2),
    ("net_secure", &[TOP, STR], 2),
    ("pool_make", &[ANY_INT], 1),
    ("contain", &[FN], 1),
];

/// What a builtin takes at a position, by its bare name or its `builtin_`
/// spelling, when its row constrains it.
pub fn builtin_takes(name: &str, at: usize) -> Option<Set> {
    let name = name.strip_prefix("builtin_").unwrap_or(name);
    let (_, row, _) = BUILTIN_TAKES.iter().find(|(n, _, _)| *n == name)?;
    row.get(at).copied().filter(|&s| s != TOP)
}

/// What a builtin takes at a position the compile-time checks enforce: the
/// first `checked` positions of its row. The rest are refused at run time
/// alone, because refusing a value that may be none there would refuse
/// programs that run, which is a change to the language rather than to its
/// account of a builtin.
pub fn builtin_checked(name: &str, at: usize) -> Option<Set> {
    let bare = name.strip_prefix("builtin_").unwrap_or(name);
    let (_, _, checked) = BUILTIN_TAKES.iter().find(|(n, _, _)| *n == bare)?;
    match at < *checked {
        true => builtin_takes(bare, at),
        false => None,
    }
}

/// The builtins that answer a description: the effects, by their bare name
/// or with the `builtin_` prefix the standard library calls them by. The
/// four nullary ones — `args`, `stdin`, `read_line`, `now` — are read as
/// mentions.
pub fn is_effect_builtin(name: &str) -> bool {
    matches!(
        name.strip_prefix("builtin_").unwrap_or(name),
        "read_file"
            | "read_bytes"
            | "random_bytes"
            | "write"
            | "write_err"
            | "exit"
            | "write_file"
            | "make_dir"
            | "sleep"
            | "random"
            | "env"
            | "exists"
            | "is_dir"
            | "modified"
            | "list_dir"
            | "now"
            | "run"
            | "start"
            | "kill"
            | "listen"
            | "net_port"
            | "net_peer"
            | "accept"
            | "net_read"
            | "net_read_bytes"
            | "dial"
            | "net_secure"
            | "net_write"
            | "net_close"
            | "pool_make"
            | "pool_take"
            | "pool_give"
            | "contain"
            | "concur"
            | "args"
            | "stdin"
            | "read_line"
    )
}
