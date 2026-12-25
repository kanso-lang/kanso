//! `import "./words.txt"` brings a file into the program that names it, as a
//! module of two constants: `text` and `bytes` (#2624).
//!
//! tests/golden/files holds a program that imports text, bytes that are not
//! text, an empty file, one name out of a file, and three files called
//! `index.html` from three folders. What the checker refuses is in
//! tests/golden/errors_module.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn kanso(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("kanso binary runs")
}

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/files")
}

/// A directory of the test's own, empty.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kanso-imported-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the scratch directory is made");
    dir
}

#[test]
fn both_engines_read_what_the_file_held() {
    let expected = std::fs::read_to_string(golden().join("expected.stdout")).expect("it reads");
    for args in [&["run", "."][..], &["run", ".", "--interp"][..]] {
        let ran = kanso(args, &golden());
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            expected,
            "{args:?}: {}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}

/// The program is run after its file is gone, and the binary is searched for
/// a run of bytes the file holds once.
#[test]
fn a_binary_holds_the_file_once_and_needs_it_no_more() {
    let dir = scratch("once");
    let mark = "a run of bytes no toolchain writes";
    std::fs::write(dir.join("words.txt"), mark).expect("the file writes");
    let program = "import \"./words.txt\"\n\nprint words/text\n\nprint (length words/bytes)\n";
    std::fs::write(dir.join("holds.kso"), program).expect("the program writes");
    let built = kanso(&["build", "holds.kso"], &dir);
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    std::fs::remove_file(dir.join("words.txt")).expect("the file goes");

    let ran = Command::new(dir.join("holds")).output().expect("the binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), format!("{mark}\n{}\n", mark.len()));

    let binary = std::fs::read(dir.join("holds")).expect("the binary reads");
    let copies = binary.windows(mark.len()).filter(|w| *w == mark.as_bytes()).count();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(copies, 1);
}

/// Nothing is read when the program runs, so a page may import a file.
#[test]
fn a_page_may_import_a_file() {
    let dir = scratch("page");
    std::fs::write(dir.join("words.txt"), "hello").expect("the file writes");
    std::fs::write(dir.join("page.kso"), "import \"./words.txt\"\n\nprint words/text\n")
        .expect("the program writes");
    let built = kanso(&["build", "page.kso", "--wasm"], &dir);
    let made = dir.join("page.wasm").is_file();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(built.status.success() && made, "{}", String::from_utf8_lossy(&built.stderr));
}
