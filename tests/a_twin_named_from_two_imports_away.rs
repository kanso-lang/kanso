use std::process::Command;

/// An import's type twin keeps the declaration it was cloned from when the
/// module holding it is imported in turn.
///
/// `steps` imports std/list, so it holds a twin of `list/step` that remembers
/// `list/step` as its origin, and its arm `_:step` is written for that twin.
/// When the entry imports `steps`, the loader renames the twin `steps/step`.
/// Its origin is already qualified and must stay `list/step`: prefixed again
/// it reads `steps/list/step`, a type nothing declares. The interpreter then
/// lets a step fall through `_:step` to the next arm, and native refuses the
/// build with `unknown type`.
///
/// The arm was once a third module's, written `_:steps/step`. A borrowed type
/// is private to the module that borrowed it, so that spelling is refused, and
/// the arm sits beside the import. Watched red with the filter removed.
#[test]
fn a_twin_named_from_two_imports_away_is_the_declaration() {
    let path = format!("{}/tests/golden/twin_origin", env!("CARGO_MANIFEST_DIR"));
    for engine in [&[][..], &["--interp"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(&path)
            .args(engine)
            .output()
            .expect("kanso binary runs");

        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "a step\nnot a step: 4\n",
            "engine {engine:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
