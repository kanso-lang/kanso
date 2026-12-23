//! An import reaches only the file that writes it (the 2026-10-12 gavel). A
//! name a module declares and an import also exports forms one overload group
//! in a file that imports it, as the 2026-08-29 ruling says. xsv's module had
//! a private `matches` in one file and std/regexp imported by another, and
//! std/regexp's arms joined the private group in the file that never imported
//! it.

use std::process::Command;

/// Watched red twice. With the import's bare name left in the module's group,
/// m/join.kso was refused for what one of regexp's arms could answer. And once
/// `regexp/matches` took a `pattern` by name, that arm traveled into the
/// group with the value `hits?` is handed, tied with `matches _ none`, and the
/// program was refused at a line of std/regexp. The module's own arms win a
/// tie with an arm that traveled.
#[test]
fn a_private_function_keeps_its_arms_beside_a_siblings_import() {
    for engine in [&["run", "main.kso"][..], &["run", "main.kso", "--interp"][..]] {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .args(engine)
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/import_scope/runs"))
            .output()
            .expect("kanso runs");
        assert_eq!(
            String::from_utf8_lossy(&done.stdout),
            "true true [regexp/hit 1 2 []]\n",
            "{engine:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}
