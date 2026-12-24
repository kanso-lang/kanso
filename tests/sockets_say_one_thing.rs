//! What the socket calls answer a value that names no open socket, on the two
//! engines that have sockets.
//!
//! A program hands `net/port`, `net/read`, `net/read_bytes`, `net/write` or
//! `net/accept` a value that is not the handle it wants, and is answered
//! `net/closed`. Closing it, or killing a process that has ended, is already
//! done, and says so. Native and the interpreter once gave seven different
//! sentences here.
//!
//! WHY THIS IS A RUST TEST AND NOT A CORPUS FIXTURE. The runtime corpus is
//! walked by a third engine — the in-process interpreter in tests/oracle.rs —
//! whose executor has no sockets and refuses with "this engine has no
//! sockets". That refusal is correct under the law, and it is a different
//! sentence, so a shared .stderr golden cannot hold both. The corpus asserts
//! one text for every engine that walks it; this pair of engines is asserted
//! here instead. tests/a_file_that_is_not_text.rs is here for the same reason.
//!
//! WHAT IS PINNED. That native and the interpreter say the same thing, and
//! what that thing is. NOT that the third engine must join them: whether the
//! in-process interpreter should grow sockets is a separate question, and the
//! refusal it gives today is a sanctioned answer rather than a gap.
use std::process::Command;

/// A record shaped like a listener or a connection, holding an int where the
/// handle goes. `opaque` is what gets it past the type checker: the checker
/// refuses the literal, and the runtime check is the backstop for a value
/// whose type it cannot narrow.
fn program(call: &str, import: &str) -> String {
    format!(
        "import \"std/{import}\"\n\n\
         pub type stand_in\n  handle\n\n\
         pub fn opaque x\n  x\n\n\
         pub play = {call} .> (r -> print \"{{r}}\")\n"
    )
}

fn both_engines(call: &str, import: &str) -> (String, String) {
    let dir = std::env::temp_dir()
        .join(format!("kanso-sockets-{}", call.replace(['/', ' ', '(', ')', '"'], "_")));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory to run in");
    let name = "probe";
    std::fs::write(dir.join(format!("{name}.kso")), program(call, import))
        .expect("the program writes");
    std::fs::write(dir.join("run.kso"), format!("import \"./{name}\"\n\n{name}/play\n"))
        .expect("the entry writes");

    let run = |interp: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kanso"));
        cmd.arg("run").arg("run.kso").current_dir(&dir);
        if interp {
            cmd.arg("--interp");
        }
        let done = cmd.output().expect("kanso runs");
        format!(
            "{}{}",
            String::from_utf8_lossy(&done.stdout),
            String::from_utf8_lossy(&done.stderr)
        )
    };
    let said = (run(false), run(true));
    let _ = std::fs::remove_dir_all(&dir);
    said
}

/// What a call that names no open socket answers, as the failure renders.
const CLOSED: &str = "the connection ended: it is closed";

fn agreed(call: &str, import: &str, message: &str) {
    let want = format!("{message}\n");
    let (native, interp) = both_engines(call, import);
    assert_eq!(native, want, "native said something else for `{call}`");
    assert_eq!(interp, want, "the interpreter said something else for `{call}`");
}

#[test]
fn a_port_read_from_a_socket_that_is_not_open() {
    // `socket` rather than `listener`, which the interpreter used to say. Both
    // words are accurate — a listening socket is a socket — and `socket` is
    // already what close answers for either kind. Native keeping its word is
    // also what keeps the two arms sharing one string: clang folds their
    // returns into one block, and a distinct wording costs 128 bytes of .text
    // in every compiled binary. Measured; see bench/text_golden.txt.
    agreed("net/port (opaque (stand_in 7))", "net", CLOSED);
}

#[test]
fn an_accept_on_something_that_is_not_a_listener() {
    agreed("net/accept (opaque (stand_in 7))", "net", CLOSED);
}

#[test]
fn a_read_from_something_that_is_not_a_connection() {
    agreed("net/read (opaque (stand_in 7))", "net", CLOSED);
}

#[test]
fn a_byte_read_from_something_that_is_not_a_connection() {
    agreed("net/read_bytes (opaque (stand_in 7))", "net", CLOSED);
}

#[test]
fn a_write_to_something_that_is_not_a_connection() {
    agreed("net/write (opaque (stand_in 7)) \"hi\"", "net", CLOSED);
}

#[test]
fn a_close_of_a_socket_that_is_not_open() {
    agreed("net/close_conn (opaque (stand_in 7))", "net", "<done>");
}

#[test]
fn a_kill_of_a_process_that_is_not_running() {
    // No stand_in here: `os/kill` takes the handle itself, and its wrapper
    // reaches the builtin without reading a field first.
    agreed("os/kill (opaque 999)", "os", "<done>");
}
