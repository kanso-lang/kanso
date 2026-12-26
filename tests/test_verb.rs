use std::path::PathBuf;
use std::process::Command;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/test_verb")
}

#[test]
fn test_runs_a_lone_library_files_tests() {
    let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("test")
        .arg("greet_test.kso")
        .current_dir(fixture_dir())
        .output()
        .expect("kanso binary runs");

    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "test_greet ... ok\n1 passed, 0 failed\n");
}

/// A test that recurses past the depth limit fails with the interpreter's
/// diagnostic, and the runner goes on to report the rest. On the main
/// thread's stack Rust overflowed first and aborted the process.
#[test]
fn a_test_that_runs_out_of_stack_fails_alone() {
    let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("test")
        .arg("deep_test.kso")
        .current_dir(fixture_dir())
        .output()
        .expect("kanso binary runs");

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "test_shallow ... ok\ntest_deep ... FAILED\n1 passed, 1 failed\n"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("the program ran out of stack"), "stderr: {stderr}");
    assert_eq!(output.status.code(), Some(1), "stderr: {stderr}");
}

fn in_fixtures(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(args)
        .current_dir(fixture_dir())
        .output()
        .expect("kanso binary runs")
}

/// A test file is an outside consumer of the module beside it (the 2026-10-12
/// gavel, #1883): it imports the module and sees its pub names only. Watched
/// red on the shared-namespace runner, which passed both tests.
#[test]
fn a_test_file_reading_a_private_name_is_refused() {
    let output = in_fixtures(&["test", "peeks"]);
    let expected = std::fs::read_to_string(fixture_dir().join("peeks.stderr")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), expected);
    assert_eq!(output.status.code(), Some(2));
}

/// `go`'s first arm claims a request whose path is a none, and `kanso check`
/// passes the module. The test file's compile reads `r.path` as a getter
/// call, after the rewrite, and asked it the none question the field read
/// is never asked. Watched red: "this can be a none and `os/read_bytes` has
/// no arm for it".
#[test]
fn a_test_file_checks_its_module_as_check_does() {
    let output = in_fixtures(&["test", "claims_a_field"]);
    let expected =
        std::fs::read_to_string(fixture_dir().join("claims_a_field.out")).expect("golden");

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(0));
}

/// A helper in the test file calls the module's private `hidden`, and is
/// refused at check like the same call in a test constant. Watched red as a
/// run-time failure naming `~hidden`, a spelling the author never wrote.
#[test]
fn a_test_helper_reaching_a_private_name_is_refused() {
    let output = in_fixtures(&["test", "reaches"]);
    let expected = std::fs::read_to_string(fixture_dir().join("reaches.stderr")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), expected);
    assert_eq!(output.status.code(), Some(2));
}

/// A test fails inside std/text, and the report names std/text's file and
/// line as `run` does. Watched red: std/text's line number printed under the
/// test file's path, `fails_in_std/fails_in_std_test.kso:38:3` in a file of
/// twelve lines.
#[test]
fn a_test_failing_inside_a_library_names_the_librarys_line() {
    let output = in_fixtures(&["test", "fails_in_std"]);
    let out = std::fs::read_to_string(fixture_dir().join("fails_in_std.out")).expect("golden");
    let err = std::fs::read_to_string(fixture_dir().join("fails_in_std.stderr")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stdout), out);
    assert_eq!(String::from_utf8_lossy(&output.stderr), err);
    assert_eq!(output.status.code(), Some(1));
}

/// A test that ends the program has not answered true, whatever status it
/// chose, and the tests after it still run.
#[test]
fn a_test_that_ends_the_program_has_failed() {
    let output = in_fixtures(&["test", "ends_itself"]);
    let out = std::fs::read_to_string(fixture_dir().join("ends_itself.out")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stdout), out);
    assert_eq!(output.status.code(), Some(1));
}

/// The test's helper and the module's private function share the name
/// `label`, and each file keeps its own. Watched red as an overlapping
/// overload of `label`.
#[test]
fn a_test_helper_sharing_a_private_name_does_not_collide() {
    let output = in_fixtures(&["test", "shared_name"]);
    let expected = std::fs::read_to_string(fixture_dir().join("shared_name.out")).expect("golden");

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(0));
}

/// `kanso test .` from inside the module tests the same module as naming it
/// from the directory above. The test file reaches its module as `../<name>`,
/// and stepping up from `.` must leave the module's directory rather than
/// look for `./<name>` inside it. No file in the fixture shares the
/// directory's name, so nothing inside can answer by accident. Watched red as
/// "cannot resolve import \"../tested_as_dot\"", the error kanso-json's CI
/// hit running its tests this way.
#[test]
fn a_module_tested_from_inside_as_dot_imports_itself() {
    let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["test", "."])
        .current_dir(fixture_dir().join("tested_as_dot"))
        .output()
        .expect("kanso binary runs");
    let expected =
        std::fs::read_to_string(fixture_dir().join("tested_as_dot.out")).expect("golden");

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(0));
}

/// Only `kanso test` reads a test file, so one that does not parse leaves the
/// program beside it running on both engines. Watched red as a syntax error
/// from `run`.
#[test]
fn a_malformed_test_file_does_not_stop_the_program_beside_it() {
    for engine in [&["run", "runs_beside"][..], &["run", "runs_beside", "--interp"][..]] {
        let output = in_fixtures(engine);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "hello, kanso\n",
            "{engine:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.status.code(), Some(0));
    }
    let tested = in_fixtures(&["test", "runs_beside"]);
    assert!(
        String::from_utf8_lossy(&tested.stderr)
            .contains("runs_beside/runs_beside/greet_test.kso:3"),
        "{}",
        String::from_utf8_lossy(&tested.stderr)
    );
    assert_eq!(tested.status.code(), Some(2));
}

/// A file of statements, tested, says it holds no tests. It used to be refused
/// as a library with a statement in it, which named the file's shape and not
/// what was missing (#2217).
#[test]
fn a_file_of_statements_holds_no_tests() {
    let output = in_fixtures(&["test", "statements.kso"]);
    let expected =
        std::fs::read_to_string(fixture_dir().join("statements.stderr")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), expected);
    assert_eq!(output.status.code(), Some(2));
}

/// A test run from inside its module names a sibling's file as the reader
/// sees it. The module is imported as `../named_from_inside`, and the
/// refusal pointed at `../named_from_inside/p.kso` (#2205).
#[test]
fn a_sibling_is_named_from_where_the_test_runs() {
    let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["test", "g_test.kso"])
        .current_dir(fixture_dir().join("named_from_inside"))
        .output()
        .expect("kanso binary runs");
    let expected =
        std::fs::read_to_string(fixture_dir().join("named_from_inside.stderr")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), expected);
    assert_eq!(output.status.code(), Some(2));
}

/// A test whose value is an effect is performed, and what it yields is
/// judged as any test's value is (#2458): true passes, false and any other
/// value fail and are printed. The pure test beside them is untouched, and the
/// test after the failures still runs. Watched red on the runner that only
/// evaluated: every effectful test read `FAILED (returned <io>)`.
#[test]
fn a_test_that_is_an_effect_is_performed_and_judged() {
    let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["test", "performed"])
        .env("KANSO_SPEC_WORD", "quiet")
        .env_remove("KANSO_SPEC_UNSET")
        .current_dir(fixture_dir())
        .output()
        .expect("kanso binary runs");
    let out = std::fs::read_to_string(fixture_dir().join("performed.out")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stdout), out);
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(output.status.code(), Some(1));
}

/// A test file beside a `main.kso` tests that program (#2460): it is compiled
/// with the entry's imports and the entry's derivations, so it calls a module
/// the entry imports, reads the table the entry derives and calls an arm the
/// derivation wrote, with one import of its own. The entry's `print` does not
/// run. Watched red on the runner that took the directory for one module:
/// `unknown name` for the module's function, since nothing imported it.
#[test]
fn a_test_file_beside_an_entry_reads_what_the_entry_reads() {
    let output = in_fixtures(&["test", "beside_an_entry"]);
    let out = std::fs::read_to_string(fixture_dir().join("beside_an_entry.out")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(String::from_utf8_lossy(&output.stdout), out);
    assert_eq!(output.status.code(), Some(0));
}

/// An entry that cannot be compiled is what its tests report, at the entry's
/// own line: a syntax error in `main.kso`, and a derivation's refusal at the
/// `derive` line that asked for it.
#[test]
fn an_entry_that_is_refused_is_what_its_tests_report() {
    for fixture in ["beside_a_broken_entry", "beside_a_refused_entry"] {
        let output = in_fixtures(&["test", fixture]);
        let expected = std::fs::read_to_string(fixture_dir().join(format!("{fixture}.stderr")))
            .expect("golden");

        assert_eq!(String::from_utf8_lossy(&output.stderr), expected, "{fixture}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{fixture}");
        assert_eq!(output.status.code(), Some(2), "{fixture}");
    }
}

/// A spec that nests (#2464). `std/spec`'s `describe` answers an effect, so
/// a spec is a test the runner performs. The golden holds the outline, with
/// a line from the `around` hook on each side of every example: hooks run
/// fresh for each one and outermost first, a group inside sees what the
/// groups around it built, the example that fails is named by its full
/// description with what it answered, and the hook still closes around it.
#[test]
fn a_spec_nests_and_its_hooks_close_around_a_failure() {
    let output = in_fixtures(&["test", "nested_spec"]);
    let out = std::fs::read_to_string(fixture_dir().join("nested_spec.out")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(String::from_utf8_lossy(&output.stdout), out);
    assert_eq!(output.status.code(), Some(1));
}

/// Givens, as RSpec's `let` (#2495). A context that restates `user`
/// replaces the file's given in place, so `greeting`, declared below it,
/// reads the admin; a given made by an effect is opened before the next one
/// reads it, once for each example; `around "door"` puts what its hook hands
/// on among the givens; and out of the contexts `user` is the file's again.
/// Watched red with a restated given appended rather than put in its
/// parent's place: the admin was greeted as "hello, ada".
#[test]
fn a_context_restates_a_given_that_the_givens_below_it_read() {
    let output = in_fixtures(&["test", "givens_spec"]);
    let out = std::fs::read_to_string(fixture_dir().join("givens_spec.out")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(String::from_utf8_lossy(&output.stdout), out);
    assert_eq!(output.status.code(), Some(0));
}

/// The same spec performed by an entry prints the same outline natively and
/// on the interpreter.
#[test]
fn givens_run_the_same_on_both_engines() {
    let out = std::fs::read_to_string(fixture_dir().join("givens_run.out")).expect("golden");
    for engine in [&["run", "givens_run"][..], &["run", "givens_run", "--interp"][..]] {
        let output = in_fixtures(engine);

        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{engine:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), out, "{engine:?}");
        assert_eq!(output.status.code(), Some(0), "{engine:?}");
    }
}

/// A test file beside an entry reads the entry's bindings as names (#2463).
/// The entry binds `front` and `told` and performs `told`. The first test
/// reads `front`. The second performs `told`, an effect, so `post 1` is
/// printed once and in the middle of the run: by the test, and never by the
/// entry. Watched red with the bindings left behind: `unknown name` for both.
#[test]
fn a_test_file_beside_an_entry_reads_the_names_it_binds() {
    let output = in_fixtures(&["test", "reads_the_entrys_names"]);
    let out =
        std::fs::read_to_string(fixture_dir().join("reads_the_entrys_names.out")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(String::from_utf8_lossy(&output.stdout), out);
    assert_eq!(output.status.code(), Some(0));
}

/// The entry works some of its names out by doing IO, and a constant may not,
/// so a test that reads one is told to test the function instead. The entry
/// beside this test also binds a name with IO that no test reads, `quiet`, and
/// nothing is said of it. Watched red with every name lent: a refusal for
/// `quiet` came with the other two.
#[test]
fn a_test_file_cannot_read_what_the_entry_does_io_for() {
    let output = in_fixtures(&["test", "reads_what_the_entry_does"]);
    let expected = std::fs::read_to_string(fixture_dir().join("reads_what_the_entry_does.stderr"))
        .expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), expected);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert_eq!(output.status.code(), Some(2));
}

/// A test file that declares a name the entry binds is refused at its own
/// declaration, and told where the entry binds it. Watched red with the
/// bindings left behind: the test file's `front` stood alone and passed.
#[test]
fn a_test_file_cannot_declare_a_name_the_entry_binds() {
    let output = in_fixtures(&["test", "names_the_entry_bound"]);
    let expected = std::fs::read_to_string(fixture_dir().join("names_the_entry_bound.stderr"))
        .expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), expected);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert_eq!(output.status.code(), Some(2));
}

/// `kanso check` reads a test file as `kanso test` compiles it (#2463), so an
/// editor and the test verb agree on its names. Watched red: checked by its
/// content, a test file of constants was an entry with unused bindings, and
/// the names the entry lends it were unknown.
#[test]
fn a_test_file_is_checked_as_it_is_tested() {
    for file in ["beside_an_entry/posts_test.kso", "reads_the_entrys_names/posts_test.kso"] {
        let output = in_fixtures(&["check", file]);

        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{file}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), format!("{file}: ok\n"), "{file}");
    }
}

/// A spec with one example says "1 example". The count is a noun with its
/// number, as RSpec prints it. Watched red: the summary read "1 examples".
#[test]
fn a_spec_of_one_example_says_so_in_the_singular() {
    let output = in_fixtures(&["test", "one_example"]);
    let out = std::fs::read_to_string(fixture_dir().join("one_example.out")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(String::from_utf8_lossy(&output.stdout), out);
    assert_eq!(output.status.code(), Some(0));
}

/// A test file names its library's types as it calls its library's functions,
/// by their bare names. A directory called `kanso-json` lends a qualifier no
/// program can write, so the refusal names the type bare as well (#2592).
/// Watched red: "no type is called `torn`".
#[test]
fn a_test_file_annotates_its_librarys_type() {
    let output = in_fixtures(&["test", "a-hyphened-library"]);

    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "test_a_long_one_is_whole ... ok\ntest_a_short_one_is_torn ... ok\n2 passed, 0 failed\n"
    );

    let refused = in_fixtures(&["test", "a-hyphened-refusal"]);
    let expected =
        std::fs::read_to_string(fixture_dir().join("a-hyphened-refusal.stderr")).expect("golden");

    assert_eq!(String::from_utf8_lossy(&refused.stderr), expected);
}
