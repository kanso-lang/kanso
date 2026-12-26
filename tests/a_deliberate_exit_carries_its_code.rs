// `os/exit 3` ends the program with status 3, in silence. It is an effect, so
// it runs in its turn: a write beside it in a group has already happened, and
// nothing rescues it (ruled 2026-12-22).
//
// The corpora cannot express this. `tests/golden/runtime` asserts every
// program in it exits 1, because it is the endpoint-violations corpus;
// `tests/golden/micro` asserts every program in it exits 0. A deliberate
// exit of THREE is neither, so the code passing through is pinned here.
// The micro corpus holds the zero case, which is what the three engines'
// differential walk compares.
use std::process::Command;

// One directory per test, named by the caller. Both tests staged the same
// path and cargo runs them on separate threads, so one could be inside
// `fs::write` — which truncates before it writes — while the other read the
// file. The reader then compiled an empty or half-written program, and the
// deliberate exit of 3 came back as the compiler's 2. It failed 2 runs in 20
// measured back to back, which is often enough to redden an unrelated pull request and rare
// enough to look like something else. kanso#1169 fixed the same shape in the
// playground tests.
fn exits(name: &str, statements: &str, engine: &[&str]) -> (Option<i32>, String, String) {
    let dir = std::env::temp_dir().join(format!("kanso-deliberate-exit-{name}"));
    let _ = std::fs::create_dir_all(&dir);
    let program = format!("import \"std/io\"\nimport \"std/os\"\n\n{statements}\n");
    std::fs::write(dir.join("main.kso"), program).expect("fixture writes");
    let out = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("run")
        .arg("main.kso")
        .args(engine)
        .current_dir(&dir)
        .output()
        .expect("kanso runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The same answer from the compiled program and the interpreter.
fn both(name: &str, statements: &str, code: i32, stdout: &str, stderr: &str) {
    for (engine, flags) in [("native", &[][..]), ("interp", &["--interp"][..])] {
        let answer = exits(&format!("{name}-{engine}"), statements, flags);
        assert_eq!(answer, (Some(code), stdout.into(), stderr.into()), "{name} on {engine}");
    }
}

#[test]
fn a_bound_exit_carries_its_code_out() {
    both(
        "bound",
        r#"io/write "before"
os/exit 3"#,
        3,
        "before",
        "",
    );
}

#[test]
fn nothing_bound_after_an_exit_runs() {
    both(
        "after",
        r#"os/exit 3
io/write "after""#,
        3,
        "",
        "",
    );
}

#[test]
fn a_write_beside_an_exit_has_happened() {
    both("group", "io/write \"before\"\nos/exit 3", 3, "before", "");
}

/// A shell keeps eight bits, so 256 reached it as success from a compiled
/// program and as 1 from the interpreter.
#[test]
fn a_status_no_shell_can_carry_is_refused() {
    both(
        "past",
        r#"io/write "before"
os/exit 256"#,
        1,
        "before",
        "error[runtime]: exit takes a status from 0 to 255, got 256\n  \
         failed in the entry at main.kso:5\n",
    );
}
