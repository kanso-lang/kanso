use std::process::Command;

/// Two folders called `shape`, each with a `blank`. Both types were once
/// `shape/blank`, each had a type id, and the emitter wrote both into one
/// switch, which clang refused: `duplicate case value in switch`. They are two
/// modules with a name each now (#2636), and the file importing both has a
/// word for each.
#[test]
fn two_modules_of_one_name_emit_two_types() {
    let path = format!("{}/tests/golden/samename", env!("CARGO_MANIFEST_DIR"));
    for engine in [&[][..], &["--interp"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(&path)
            .args(engine)
            .output()
            .expect("kanso binary runs");

        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "A\nB\n",
            "engine {engine:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
