//! A call to a parameter calls whatever the caller handed in, so the effect
//! check follows it nowhere. It used to look the parameter's name up among
//! the program's functions, where a module that imports the callee keeps its
//! own under bare names: senro's mail module has a `reply`, and a `reply`
//! parameter in the web module it imports made `kanso check mail` refuse
//! mail's `reply` for holding an effect (kanso#2553).

use std::process::Command;

/// Watched red: "`n` holds an effect — `lib/run` hands `f` one" in
/// app/app.kso, on both engines.
#[test]
fn a_parameter_call_does_not_reach_a_function_of_the_same_name() {
    for engine in [&["run", "main.kso"][..], &["run", "main.kso", "--interp"][..]] {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .args(engine)
            .current_dir(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/golden/import_scope/a_parameter_named_like_an_importers_function"
            ))
            .output()
            .expect("kanso runs");
        assert_eq!(
            String::from_utf8_lossy(&done.stdout),
            "2\n",
            "{engine:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}
