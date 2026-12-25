//! A name a module declares is its own, whatever an import calls by it. The
//! types with no fields went into one set, the module's and its imports', and
//! a call to any name in it was refused as a value handed arguments. So a
//! library that added such a type broke an importer with a function by that
//! name (kanso#2635).

use std::process::Command;

fn prints(verb: &str, program: &str, wanted: &str) {
    let program = format!("tests/golden/import_scope/a_name_of_its_own/{program}");
    for engine in [&[verb, &program][..], &[verb, &program, "--interp"][..]] {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        assert_eq!(
            String::from_utf8_lossy(&done.stdout),
            wanted,
            "{engine:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

/// Watched red: "`stopped` takes no fields; its bare mention is its value" in
/// own/own.kso, on both engines, and the same of `halted`.
#[test]
fn a_module_calls_its_own_function_and_builds_its_own_type() {
    prints("run", "main.kso", "own/halted 3 lib/halted lib/stopped 3\n");
}

/// Watched red with the same words, of `json_null`. With only the check mended
/// the interpreter stopped at "`json/json_null` is not callable", where native
/// code called the function.
#[test]
fn a_play_file_calls_its_own_function() {
    prints("play", "play.kso", "[3]\n");
}
