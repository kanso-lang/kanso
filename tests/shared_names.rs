use std::process::Command;

/// `app` declares `added`, `laps` and `joined`, and so does the `lib` it
/// imports, for arguments of another type. A bare call in `app` reaches
/// whichever arm takes what it is given, and both write into the list they are
/// handed. The caller still holds that list, so each answer is a copy. The
/// ownership analysis left the shared names out, found no caller for any of
/// the six functions, and took every write in them as safe: `added start 9`
/// and `added start 8` were both `[1 9 8]`, and so was `start` (#2681).
#[test]
fn a_name_a_module_shares_with_its_import_copies_what_is_held() {
    let path = format!("{}/tests/golden/shared_names", env!("CARGO_MANIFEST_DIR"));
    for engine in [&[][..], &["--interp"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(&path)
            .args(engine)
            .output()
            .expect("kanso binary runs");

        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "[1 9] [1 8] [1]\n[1 \"p\"] [1 \"q\"] [1]\n[1 2 1] [1 3 2 1] [1 \"s\"] [1]\n1-21 1-321 1-z 1-\n",
            "engine {engine:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
