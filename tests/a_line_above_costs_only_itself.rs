//! A line that does IO costs the lines below it nothing.
//!
//! The lines below one are compiled as a function the program did not write,
//! and an analysis that stops at a function loses all of them. One did: a
//! record's list grown by a helper was copied at every step when a `print`
//! stood above the call, 1 MB of storage become 9 GB, and every golden agreed,
//! because no program in the memory corpus had printed first.
//!
//! So each program in that corpus is run again with a line above everything
//! `play` does. The line itself takes two blocks and 96 bytes. A program that
//! takes more than that has lost something, or is named here with what it takes.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What a program takes beyond its golden, where that is more than the line:
/// blocks, then bytes.
const TAKES: [(&str, i64, i64); 8] = [
    ("a_fold_files_each_item_in_place", 11, 11504),
    ("a_lazy_binding_under_two_holders_outlives_the_first", 8, 87616),
    ("a_printing_loop_drops_its_old_lists", 3, 279536),
    ("a_printing_loop_grows_a_list_of_strings", 6220, 1721584),
    ("an_unasked_equality_stays_a_cell", 6, 256),
    ("fresh_builder", 2, 324),
    ("fresh_cycle", 2, 324),
    ("skipped_binding", 4, 144),
];

const LINE: (i64, i64) = (2, 96);

/// The program with a line sequenced above the rest of `play`, or nothing
/// where `play` is written some other way.
fn with_a_line_above(source: &str) -> Option<String> {
    let (above, play) = source.split_once("\npub play =")?;
    let (first, below) = play.split_once('\n').unwrap_or((play, ""));
    let trimmed = first.trim();
    if !trimmed.is_empty() {
        let inline = format!("pub play = print \"a line\" >> {trimmed}");
        let head = if inline.len() <= 80 {
            inline
        } else {
            format!("pub play = print \"a line\"\n  >> {trimmed}")
        };
        return Some(format!("{above}\n{head}\n{below}"));
    }
    let mut out = format!("{above}\npub play =\n  l_ = print \"a line\"\n");
    let mut in_play = true;
    for line in below.split_inclusive('\n') {
        let body = line.trim_end_matches('\n');
        let nl = if line.ends_with('\n') { "\n" } else { "" };
        if in_play && !body.is_empty() && !body.starts_with(' ') {
            in_play = false;
        }
        if !in_play || body.is_empty() || !body.starts_with("  ") || body.starts_with("   ") {
            out.push_str(line);
            continue;
        }
        let stmt = &body[2..];
        if stmt.starts_with('#') || stmt.starts_with(">>") {
            out.push_str(line);
            continue;
        }
        let chained = if let Some((lhs, rhs)) = stmt.split_once(" = ") {
            let one = format!("  {lhs} = l_ >> {rhs}");
            if one.len() <= 80 {
                one
            } else {
                format!("  {lhs} = l_\n    >> {rhs}")
            }
        } else {
            let one = format!("  l_ >> {stmt}");
            if one.len() <= 80 {
                one
            } else {
                format!("  l_\n    >> {stmt}")
            }
        };
        out.push_str(&chained);
        out.push_str(nl);
    }
    Some(out)
}

fn counter(said: &str, name: &str) -> i64 {
    let value = said.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('='));
    value.and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("no {name} in {said}"))
}

/// What is wrong with one program, or nothing.
fn asked(program: &Path, dir: &Path) -> Option<String> {
    let name = program.file_stem()?.to_str()?;
    let golden = std::fs::read_to_string(program.with_extension("mem")).expect("a mem golden");
    let source = with_a_line_above(&std::fs::read_to_string(program).expect("reads"))?;
    std::fs::write(dir.join(format!("{name}.kso")), source).expect("writes");
    let entry = format!("run_{name}.kso");
    std::fs::write(dir.join(&entry), format!("import \"./{name}\"\n\n{name}/play\n"))
        .expect("writes");
    // By name, from its own directory: a crash report holds the path it was
    // given, and a machine's temporary directory may be any length.
    let out = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["run", &entry])
        .current_dir(dir)
        .env("KANSO_COUNTERS", "1")
        .env("KANSO_SEED", "1")
        .output()
        .expect("kanso runs");
    let said = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Some(format!("{name} did not run: {said}"));
    }
    let more = |what| counter(&said, what) - counter(&golden, what);
    let (blocks, bytes) = (more("allocs"), more("alloc_bytes"));
    let named = TAKES.iter().find(|(n, ..)| *n == name);
    let right = match named {
        Some(&(_, b, n)) => (blocks, bytes) == (b, n),
        None => blocks <= LINE.0 && bytes <= LINE.1,
    };
    (!right).then(|| format!("{name} takes {blocks} blocks and {bytes} bytes more"))
}

#[test]
fn a_line_above_costs_only_itself() {
    let dir = std::env::temp_dir().join(format!("kanso-line-above-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/mem");
    let programs: Vec<_> = std::fs::read_dir(corpus)
        .expect("the mem corpus")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "kso"))
        .collect();
    assert!(programs.len() > 100, "the mem corpus has {} programs", programs.len());
    let next = AtomicUsize::new(0);
    let work = || {
        let mut wrong = Vec::new();
        while let Some(p) = programs.get(next.fetch_add(1, Ordering::Relaxed)) {
            wrong.extend(asked(p, &dir));
        }
        wrong
    };
    let mut wrong: Vec<String> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        hands.into_iter().flat_map(|h| h.join().expect("a worker")).collect()
    });
    std::fs::remove_dir_all(&dir).expect("removed");
    wrong.sort();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
