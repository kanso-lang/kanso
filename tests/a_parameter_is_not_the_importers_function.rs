//! A call to a parameter calls whatever the caller handed in, so the effect
//! check follows it nowhere. It used to look the parameter's name up among
//! the program's functions, where a module that imports the callee keeps its
//! own under bare names: senro's mail module has a `reply`, and a `reply`
//! parameter in the web module it imports made `kanso check mail` refuse
//! mail's `reply` for holding an effect (kanso#2553).
//!
//! Inference made the same slip for what running such a call hands on. senro's
//! `jobs` runs a `perform` it is given and drops the answer, and an app's own
//! `perform` answers a row or a refusal, so `jobs` was refused for dropping an
//! answer it never had.

use std::process::Command;

fn prints(program: &str, wanted: &str) {
    let program = format!("tests/golden/import_scope/{program}");
    for engine in [&["run", &program][..], &["run", &program, "--interp"][..]] {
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

/// Watched red: "`n` holds an effect — `lib/run` hands `f` one" in
/// app/app.kso, on both engines.
#[test]
fn a_parameter_call_does_not_reach_a_function_of_the_same_name() {
    prints("a_parameter_named_like_an_importers_function", "2\n");
}

/// Watched red: "this can be a `receipt`, and `_` drops it" in lib/lib.kso, on
/// both engines.
#[test]
fn a_parameters_answer_is_not_the_one_a_function_of_the_same_name_gives() {
    prints("a_parameters_answer_is_not_the_importers", "ran 0\nran 2\nreceipt 3\n");
}
