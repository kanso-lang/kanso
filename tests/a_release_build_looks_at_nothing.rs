//! `debug/see` writes a value to standard error while a program runs, and a
//! release build refuses a program that reaches one (#2622). The refusal
//! names the call and the way there. A module may hold a `see` in a function
//! the program never calls, as a page's module may read a file it never does.

use std::path::Path;
use std::process::Command;

fn build(work: &Path, entry: &str) -> (Option<i32>, String) {
    let built = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["build", entry, "--release"])
        .current_dir(work)
        .output()
        .expect("kanso runs");
    (built.status.code(), String::from_utf8_lossy(&built.stderr).into_owned())
}

#[test]
fn a_release_build_refuses_a_see_it_reaches() {
    let work = std::env::temp_dir().join(format!("kanso-release-see-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("the work dir makes");
    let sums = "import \"std/debug\"\nimport \"std/list\"\n\npub fn total items\n  \
                list/fold items 0 (sum i -> debug/see (sum + i))\n\npub fn double n\n  n * 2\n";
    for (name, text) in [
        ("sums.kso", sums),
        ("reaches.kso", "import \"./sums\"\n\nprint \"{sums/total [1 2 3]}\"\n"),
        ("passes_by.kso", "import \"./sums\"\n\nprint \"{sums/double 3}\"\n"),
    ] {
        std::fs::write(work.join(name), text).expect("the program writes");
    }

    let want = "error[target]: `debug/see` is for looking at a program while you write it, so a \
                release build refuses it, and the program reaches it by `sums/total` → \
                `debug/see`\n  --> sums.kso:5:31\n   5 |   list/fold items 0 (sum i -> \
                debug/see (sum + i))\n                                     ^\n";
    assert_eq!(build(&work, "reaches.kso"), (Some(2), want.to_string()));
    assert_eq!(build(&work, "passes_by.kso"), (Some(0), String::new()));
    let _ = std::fs::remove_dir_all(&work);
}
