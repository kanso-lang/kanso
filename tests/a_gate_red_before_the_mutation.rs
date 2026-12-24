//! A row is proof only if the gate it reddened was green to begin with.
//!
//! `prove` read a non-zero exit from a mutated worktree as the mutation's
//! doing and never asked what the gate said before it. A gate already red on
//! HEAD would therefore have been credited to every mutation that shares it:
//! the rows pass, the table says "every row turned its gate red", and none of
//! them proved anything. That is the exact defect the table exists to catch,
//! sitting inside the table's own harness — and it is not hypothetical, since
//! `prove` builds in a worktree with a shared target directory and scratch
//! paths ci.yml never uses, any of which can redden a gate on its own.
//!
//! Both fixtures run the real `prove` over one row: the first on a HEAD whose
//! gate is already red, the second on a clean HEAD. The first is the defect;
//! the second is what says the baseline pass did not break proving.
//!
//! `python-free` is the row they use because it is the cheapest end-to-end
//! one in the table: no setup, and a gate that is two git greps. Each fixture
//! is about two seconds.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;

/// `prove` names its scratch worktrees by fixed paths, so two of these at
/// once would fight over the same directories and over git's worktree
/// metadata.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git").args(args).current_dir(dir).output().expect("git runs");
    assert!(
        done.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn discarded(tree: &PathBuf) {
    let _ = Command::new("git")
        .args(["worktree", "remove", "--force"])
        .arg(tree)
        .current_dir(root())
        .output();
    let _ = std::fs::remove_dir_all(tree);
}

/// Ask the ratchet to prove the python-free row on a worktree of HEAD, having
/// first committed a tracked python file there when `crept` — which is what
/// the python-free gate refuses, so the gate is red before any mutation runs.
/// Hands back how `prove` exited and everything it said.
fn proved(key: &str, crept: bool) -> (Output, String) {
    let tree = std::env::temp_dir().join(format!("kanso-baseline-{key}"));
    discarded(&tree);
    for stale in ["kanso-ratchet-base", "kanso-ratchet-1"] {
        discarded(&std::env::temp_dir().join(stale));
    }
    let path = tree.to_str().expect("a path");
    git(root(), &["worktree", "add", "--detach", "--force", path, "HEAD"]);

    if crept {
        std::fs::write(tree.join("crept_in.py"), "pass\n").expect("the file writes");
        git(&tree, &["add", "crept_in.py"]);
        // `git config` in a linked worktree writes the repository's SHARED
        // config, so two fixtures doing it at once would race for its lock.
        // `-c` passes the identity for this one command and writes nothing.
        git(
            &tree,
            &[
                "-c",
                "user.email=spec@kanso.invalid",
                "-c",
                "user.name=spec",
                "commit",
                "--quiet",
                "-m",
                "a tracked python file",
            ],
        );
    }

    let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("run")
        .arg(root().join("scripts/ratchet"))
        .args(["--", "prove", "python-free"])
        .current_dir(&tree)
        .output()
        .expect("the ratchet runs");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    discarded(&tree);
    (done, said)
}

#[test]
fn a_gate_red_before_the_mutation_is_refused_rather_than_credited() {
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // The mutation applies and the gate goes red exactly as it would on a
    // clean tree, so nothing downstream of the baseline can tell this apart
    // from proof.
    let (done, said) = proved("crept", true);
    assert!(!done.status.success(), "a gate red before the mutation is not proof:\n{said}");
    assert!(
        !said.contains("every row turned its gate red"),
        "nothing may claim the row was proved:\n{said}"
    );
    assert!(said.contains("ALREADY RED"), "the refusal says which gate was red first:\n{said}");
    // And WHY. Naming the gate answered the question it was built for on its
    // first CI run and could not answer the second: with valgrind installed the
    // same gate was still red, and a report that says only which gate leaves a
    // reader with hypotheses and no way to choose. The gate wrote down its
    // reason; the ratchet was throwing it away. Here that reason is the file
    // the fixture committed.
    assert!(
        said.contains("crept_in.py"),
        "the refusal carries the gate's own words, not just its name:\n{said}"
    );
}

#[test]
fn a_clean_head_still_proves_its_row() {
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (done, said) = proved("clean", false);
    assert!(done.status.success(), "a row on a clean HEAD still proves its gate:\n{said}");
    assert!(
        said.contains("1 gates green before any mutation"),
        "the baseline reads the row's gate before the mutation:\n{said}"
    );
    assert!(
        said.contains("every row turned its gate red"),
        "the mutation still reddens the gate it claims:\n{said}"
    );
    // And the row was named as it started. The report above is written once,
    // after the last row, so a run cancelled partway printed nothing about any
    // row: the nightly's logs said that for twelve nights running.
    assert!(
        said.contains("ratchet: row 1 of 1, python-free"),
        "the row is announced when it starts:\n{said}"
    );
}

#[test]
fn a_scope_that_names_no_row_is_refused() {
    // Selecting nothing and reporting that every row turned its gate red is
    // the same false green in miniature, and a typo is all it takes.
    let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("run")
        .arg(root().join("scripts/ratchet"))
        .args(["--", "prove", "no-such-job"])
        .current_dir(root())
        .output()
        .expect("the ratchet runs");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(!done.status.success(), "an empty selection proves nothing:\n{said}");
    assert!(said.contains("no row is named by"), "the refusal names the scope:\n{said}");
    assert!(
        !said.contains("every row turned its gate red"),
        "nothing may claim rows were proved:\n{said}"
    );
}

/// The same `prove` over the same row, on a copy of the ratchet with one line
/// of one file replaced. Everything else is the shipped program, run end to
/// end.
fn proved_with(key: &str, file: &str, real: &str, bent: &str) -> (Output, String) {
    let tree = std::env::temp_dir().join(format!("kanso-bound-{key}"));
    discarded(&tree);
    for stale in ["kanso-ratchet-base", "kanso-ratchet-1"] {
        discarded(&std::env::temp_dir().join(stale));
    }
    let path = tree.to_str().expect("a path");
    git(root(), &["worktree", "add", "--detach", "--force", path, "HEAD"]);

    let home = std::env::temp_dir().join(format!("kanso-bound-program-{key}"));
    let _ = std::fs::remove_dir_all(&home);
    let staged = home.join("ratchet");
    std::fs::create_dir_all(&staged).expect("the staged program has a home");
    std::fs::create_dir_all(home.join("needed")).expect("the reader has a home");
    std::fs::copy(root().join("scripts/needed/needed.kso"), home.join("needed/needed.kso"))
        .expect("the reader copies");
    let source = root().join("scripts/ratchet");
    std::fs::copy(source.join("main.kso"), staged.join("main.kso")).expect("main copies");
    std::fs::create_dir_all(staged.join("ratchet")).expect("the staged module has a home");
    for entry in std::fs::read_dir(source.join("ratchet")).expect("the ratchet module reads") {
        let file = entry.expect("a directory entry").path();
        let name = file.file_name().expect("a file name");
        std::fs::copy(&file, staged.join("ratchet").join(name)).expect("a ratchet file copies");
    }
    let edited = staged.join("ratchet").join(file);
    let program = std::fs::read_to_string(&edited).expect("the ratchet reads");
    assert_eq!(program.matches(real).count(), 1, "{file} still spells `{real}` once");
    let bent = program.replace(real, bent);
    std::fs::write(&edited, bent).expect("the staged ratchet writes");

    let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("run")
        .arg(&staged)
        .args(["--", "prove", "python-free"])
        .current_dir(&tree)
        .output()
        .expect("the ratchet runs");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    discarded(&tree);
    let _ = std::fs::remove_dir_all(&home);
    (done, said)
}

#[test]
fn a_host_bound_row_is_proved_where_its_gate_is_green() {
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // Pointing `work_gate` at the python-free gate makes a CHEAP gate
    // host-bound, which is otherwise a property only the four callgrind gates
    // have and only a runner can exercise. The baseline answers it here
    // exactly as CI's runner answers a compile gate there.
    let (done, said) = proved_with(
        "bound",
        "ratchet.kso",
        "work_gate = \"sh scripts/gates/instructions.sh\"",
        "work_gate = \"sh scripts/gates/python_free.sh\"",
    );
    // The baseline ran the gate and it was green, which is the whole question:
    // this run DID land on a host that can answer it.
    assert!(
        said.contains("1 gates green before any mutation"),
        "the baseline answered the gate:\n{said}"
    );
    // So the row is proved, rather than skipped for a property of the gate
    // that says nothing about this run. Skipping it printed
    //
    //     ratchet: no row on this runner could be proved; none was claimed
    //
    // on a runner that had just proved it could answer the gate, and the row
    // vanished from the report without a line. kanso#1338's ratchet job is the
    // instance in production: five gates green, five rows selected, three
    // proved, and the two compile rows gone.
    assert!(
        !said.contains("no row on this runner could be proved"),
        "a gate the baseline answered is not an excuse to skip its row:\n{said}"
    );
    assert!(said.contains("ratchet: 1 rows"), "the row runs:\n{said}");
    assert!(
        said.contains("every row turned its gate red"),
        "and it turns the gate it claims red:\n{said}"
    );
    assert!(done.status.success(), "a proved row is not a failure:\n{said}");
}

/// A row that proves nothing says so when it is found, on stderr, and not only
/// in the report after the last row. kanso#2617's third shard was cancelled at
/// six hours on row 107 of 110, and its log could not say whether any of the
/// 106 before it was blind.
#[test]
fn a_blind_row_is_named_when_it_is_found() {
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (done, said) = proved_with("blind", "rows_a.kso", "(gating \"python_free\")", "\"true\"");
    assert!(!done.status.success(), "a gate that stays green proves nothing:\n{said}");
    // The report goes to stdout, so the line on stderr is the early one.
    let early = String::from_utf8_lossy(&done.stderr);
    let named = early.find("  BLIND python-free").expect("stderr names the blind row");
    let closed = early.find("ratchet: 1 rows proved nothing").expect("stderr closes the run");
    assert!(named < closed, "the row is named before the run closes:\n{said}");
}
