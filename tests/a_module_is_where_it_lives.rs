//! A module is one module by where it lives, whatever its importers call it.
//! It used to be known by the word each importer wrote, so two folders called
//! `sub` were one module whose functions answered for each other, and one
//! folder imported under an alias was a second module whose types matched
//! nothing (kanso#2636).

use std::process::Command;

fn runs(program: &str) -> [(String, String); 2] {
    let program = format!("tests/golden/import_scope/{program}");
    [&["run", &program][..], &["run", &program, "--interp"][..]].map(|args| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .args(args)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        (said(&done.stdout), said(&done.stderr))
    })
}

/// Watched red three ways. Before the change `sub/made` was refused as an
/// overlap of two groups. Without the overlap, `two` answered `a one` for the
/// 1 it hands its own `sub/kind`. And `taker`'s arm for a box took nothing
/// `maker` built, because `maker` calls the folder `b`.
#[test]
fn two_folders_of_one_name_are_two_modules() {
    let wanted = "one, says a sub/box 1 1\n\
                  anything, says b sub/box 1 1\n\
                  [true false] a box of sub/box 2 [sub/box 2]\n\
                  [3] ours\n\
                  a's box\n\
                  sub/box 5 anything, says b\n";
    for (out, err) in runs("a_folders_name/main.kso") {
        assert_eq!(out, wanted, "{err}");
    }
}

/// A file with both has to say which it means.
#[test]
fn one_file_calls_two_modules_by_two_words() {
    let wanted = "error[import]: `sub` names both \"./a_folders_name/a/sub\" and \
                  \"./a_folders_name/b/sub\" — give one a word of its own: `import b_sub \
                  \"./a_folders_name/b/sub\"`\n  \
                  --> tests/golden/import_scope/one_word_for_two_folders.kso:2:8\n   \
                  2 | import \"./a_folders_name/b/sub\"\n              ^\n";
    for (_, err) in runs("one_word_for_two_folders.kso") {
        assert_eq!(err, wanted);
    }
}

/// The refusal is in the word the file wrote, which here is an alias.
#[test]
fn a_refusal_uses_the_files_own_word() {
    let wanted = "error[name]: unknown name `b/nope`\n  \
                  --> tests/golden/import_scope/a_word_of_the_files_own.kso:3:7\n   \
                  3 | print b/nope\n             ^\n";
    for (_, err) in runs("a_word_of_the_files_own.kso") {
        assert_eq!(err, wanted);
    }
}

/// Two files of one module import one folder, and each keeps the names it gave
/// it. The first file's import used to stand for both, and the other's words
/// were unknown.
#[test]
fn each_file_of_a_module_renames_for_itself() {
    for (out, err) in runs("each_files_own_renames/main.kso") {
        assert_eq!(out, "2 5\n", "{err}");
    }
}
