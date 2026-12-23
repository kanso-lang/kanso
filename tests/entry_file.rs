//! What an entry file may hold.
//!
//! A directory's main.kso is the entry: statements, run top to bottom. A `fn`
//! or a `type` in it belongs in a library file beside it, and saying so is the
//! difference between a reader moving the declaration and a reader wondering
//! why their program does nothing.
//!
//! This is a test rather than a golden because the rule needs a directory to
//! reach, and the error corpus holds single files. The coverage gate counts an
//! assertion here as pinning the message, which is what keeps the diagnostic
//! from being reworded or lost.

use std::process::Command;

fn run(engine: &[&str]) -> (String, Option<i32>) {
    let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("run")
        .arg("tests/golden/entryfile/defs_in_the_entry")
        .args(engine)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("kanso runs");
    (String::from_utf8_lossy(&done.stderr).into_owned(), done.status.code())
}

/// Both engines refuse it, and refuse it in the same words: the file is parsed
/// before either of them is chosen, so a difference here would mean the
/// parsers had drifted apart.
#[test]
fn a_definition_in_the_entry_file_is_refused_by_both_engines() {
    // one line, deliberately: the coverage gate looks for the message as a
    // contiguous string, and a wrapped literal hides it the same way the
    // compiler's own wrapped literal hides the rest of the sentence
    let said =
        "error[syntax]: an entry file holds statements only; definitions live in library files";

    let (native, native_code) = run(&[]);
    let (interp, interp_code) = run(&["--interp"]);

    assert_eq!(native.lines().next(), Some(said));
    assert_eq!(interp.lines().next(), Some(said));
    assert_eq!(native_code, Some(2));
    assert_eq!(interp_code, Some(2));
}

/// A runner beside the file it runs, which is the shape that lets a sample be
/// an ordinary library and still be one command away. `play` here is a
/// constant like any other: the compiler is told nothing, the runner names it.
#[test]
fn a_bare_import_reads_the_kso_file_beside_it() {
    let fixture = "tests/golden/entryfile/a_runner_beside_what_it_runs";
    let answer = |engine: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(fixture)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (native, complaint) = answer(&[]);
    let (interp, _) = answer(&["--interp"]);

    assert_eq!(complaint, "", "native refused the sibling import");
    assert_eq!(native, "hello, kanso!\n");
    assert_eq!(interp, native, "the engines disagree on a sibling import");
}

/// Qualifying a module renames its types, and a subtype names its parent by
/// that name. Run the module directly and the two spellings agree because
/// neither is qualified; import it and they must still agree.
#[test]
fn a_subtype_keeps_its_parent_across_an_import() {
    let fixture = "tests/golden/entryfile/a_subtype_across_the_import";
    let answer = |engine: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(fixture)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (native, complaint) = answer(&[]);
    let (interp, _) = answer(&["--interp"]);

    assert_eq!(complaint, "", "native refused a subtype reached through an import");
    assert_eq!(native, "woof\nsome animal\n");
    assert_eq!(interp, native, "the engines disagree on an imported subtype");
}

/// `&f` supplies some of a function's arguments and holds the rest. The name
/// it holds is a declaration of the module it sits in, so qualifying that
/// module has to move it the way it moves an ordinary mention.
#[test]
fn currying_survives_qualification() {
    // The FILE, not the directory: running the directory merges both files
    // into one module, which is the shape where no qualification happens and
    // the bug this pins cannot appear.
    let fixture = "tests/golden/entryfile/currying_across_the_import/main.kso";
    let answer = |engine: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(fixture)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (native, complaint) = answer(&[]);
    let (interp, _) = answer(&["--interp"]);

    assert_eq!(complaint, "", "native refused a curried arm reached through an import");
    assert_eq!(native, "6\n30\n");
    assert_eq!(interp, native, "the engines disagree on currying across an import");
}

/// A typeset's membership is a list of type names this module declares, and
/// qualification renames those. The list has to move with them or the set
/// matches nothing and the typeset arm never fires.
///
/// The reasons reach that arm through `std/testing`'s `when_failed`, which is
/// foreign to the module and therefore licensed to separate a reason from its
/// failure. The module dispatches on the bare reason record — under gavel 24
/// it could not dispatch on its own err at all, and a fixture that pinned the
/// typeset by rescuing an own-origin err would be pinning it through a shape
/// the language refuses.
#[test]
fn a_typeset_keeps_its_members_across_an_import() {
    let fixture = "tests/golden/entryfile/a_typeset_across_the_import/main.kso";
    let answer = |engine: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(fixture)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (native, complaint) = answer(&[]);
    let (interp, _) = answer(&["--interp"]);

    assert_eq!(complaint, "", "native refused a typeset reached through an import");
    assert_eq!(native, "quota: limit 99\nlane trouble: quota/slow_lane 7\nok: plain 3\n");
    assert_eq!(interp, native, "the engines disagree on an imported typeset");
}

/// A record prints its module-qualified name whatever the entry path (RULED
/// 2026-08-29, "records print qualified, everywhere", Go's `main.T`). Reached
/// through an import the module is `lane`; run directly the root takes its
/// file's name, `lane.kso`, so both paths print `lane/slow_lane 7`, and the
/// reason inside an err renders the same way. Until the ruling was built the
/// direct path printed `slow_lane 7`, and this test was ignored for it.
#[test]
fn a_record_prints_qualified_whatever_the_entry_path() {
    let dir = "tests/golden/entryfile/an_err_reason_across_the_import";
    let answer = |verb: &str, target: &str, engine: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg(verb)
            .arg(target)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (direct, complaint) = answer("play", &format!("{dir}/alone/lane.kso"), &[]);
    assert_eq!(complaint, "", "the direct entry refused");
    let (direct_interp, _) = answer("play", &format!("{dir}/alone/lane.kso"), &["--interp"]);
    let (imported, complaint) = answer("run", &format!("{dir}/main.kso"), &[]);
    assert_eq!(complaint, "", "native refused a record reached through an import");
    let (interp, _) = answer("run", &format!("{dir}/main.kso"), &["--interp"]);

    assert_eq!(direct, "trouble: [err lane/slow_lane 7] lane/slow_lane 7\n");
    assert_eq!(imported, direct, "the import changed how the record renders");
    assert_eq!(direct_interp, direct, "the engines disagree on the direct entry");
    assert_eq!(interp, imported, "the engines disagree on an imported record");
}

/// A module may claim rendering for a type it owns, and importing that module
/// must not silently take the claim away. `fn to_string _:money` joins the
/// ambient render group, which belongs to nobody — so the group's name is not
/// the importing module's to qualify, the same way a getter's is not.
///
/// The failure this pins had no diagnostic at all: the arm was renamed to a
/// group nothing declares, dispatch found only the builtin arms, and the value
/// rendered as the integer underneath. A user reads `350` where they wrote
/// `$3.50` and nothing anywhere says why.
///
/// The second line is the other half of the rule. `plain_tag` has no arm, so
/// it must still render as the integer underneath — a fix that made every
/// imported value find some arm would pass the first assertion and be wrong.
#[test]
fn a_modules_render_arm_survives_being_imported() {
    let dir = "tests/golden/entryfile/a_render_arm_across_the_import";
    let answer = |target: &str, engine: &[&str]| {
        let verb = if target.ends_with("_alone.kso") { "play" } else { "run" };
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg(verb)
            .arg(target)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (direct, _) = answer(&format!("{dir}/coin_alone.kso"), &[]);
    let (imported, complaint) = answer(&format!("{dir}/main.kso"), &[]);
    let (interp, _) = answer(&format!("{dir}/main.kso"), &["--interp"]);

    assert_eq!(complaint, "", "native refused a render arm reached through an import");
    assert_eq!(direct, "custom: $3.50\ndefault: 7\n");
    assert_eq!(imported, direct, "the import took the module's own render arm away");
    assert_eq!(interp, imported, "the engines disagree on an imported render arm");
}

/// `render/to_string` survived qualification because one line named it. The
/// comparison groups that landed after it did not, so a module's `fn <` was
/// renamed to `shelf/<` while `a < b` went on asking for the bare group,
/// dispatch found only the builtin arms, and two books had no order at all.
///
/// The imported case is the only case the gavel was about — a book record's
/// owner is a module you import — so this ran correctly as an entry file and
/// refused the moment anybody used it as a library.
///
/// The second line is the other half of the rule, as the render fixture has
/// it: ints keep the builtin. A fix that let an imported arm answer for every
/// value would pass the first assertion and be wrong.
#[test]
fn a_modules_ordering_arm_survives_being_imported() {
    let dir = "tests/golden/entryfile/an_ordering_arm_across_the_import";
    let answer = |target: &str, engine: &[&str]| {
        let verb = if target.ends_with("_alone.kso") { "play" } else { "run" };
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg(verb)
            .arg(target)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (direct, _) = answer(&format!("{dir}/shelf_alone.kso"), &[]);
    let (imported, complaint) = answer(&format!("{dir}/main.kso"), &[]);
    let (interp, _) = answer(&format!("{dir}/main.kso"), &["--interp"]);

    assert_eq!(complaint, "", "native refused an ordering arm reached through an import");
    assert_eq!(direct, "own: true false\nints: true false\n");
    assert_eq!(imported, direct, "the import took the module's own ordering arm away");
    assert_eq!(interp, imported, "the engines disagree on an imported ordering arm");
}

/// The rule that makes the fix above safe to have. An operator group belongs
/// to nobody and reaches every module, so joining one through a type you did
/// not define would let a dependency say what `<` means for everyone's ints.
///
/// It was accepted in silence before — the arm compiled, and the builtin won
/// dispatch, so it did nothing and said nothing. Harmless while arms stayed
/// module-local, and exactly the thing making them ambient would have armed.
#[test]
fn an_operator_arm_needs_a_type_the_module_defines() {
    let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("run")
        .arg("tests/golden/entryfile/an_ordering_arm_for_a_type_you_do_not_own/main.kso")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("kanso runs");
    let complaint = String::from_utf8_lossy(&done.stderr);

    assert!(
        complaint.contains("error[ownership]") && complaint.contains("`<`"),
        "an arm on `<` for a type the module does not define was accepted: {complaint}"
    );
}

/// A subtype of a primitive is a heap value, and a beat has to carry one out
/// of its arena before rewinding it. `k_is_heap` left `K_SUB` off its list, so
/// `k_cohort_pop` took a returned subtype for a scalar, rewound the arena under
/// it and handed back a dangling `KSub*` — read later as whatever the arena was
/// reused for, which rendered as a denormal double.
///
/// Six lines because the arena decides which one comes back wrong: three
/// primitive parents by two containers, pinned whole. On the parent commit the
/// first reads `6.898943556335e-310` instead of `3`.
#[test]
fn a_subtype_survives_being_stored_across_the_entry() {
    let fixture = "tests/golden/entryfile/a_subtype_stored_across_the_entry";
    let answer = |engine: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(fixture)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (native, complaint) = answer(&[]);
    let (interp, _) = answer(&["--interp"]);

    assert_eq!(complaint, "", "native refused a stored subtype");
    assert_eq!(
        native,
        "field int    3\nfield string hi\nfield float  2.5\n\
         list  int    [4]\nlist  string [\"ho\"]\nlist  float  [1.5]\n"
    );
    assert_eq!(interp, native, "the engines disagree on a stored subtype");
}

/// A record of an int and one other value crosses a call in registers, and the
/// entry is where it is built back into an ordinary record. When the int was
/// shifted above the value's tag, the shift back was logical and 56 bits were
/// left for it, so `at 0` read as 2^56 - 8 and the least int read as 0. The
/// middle record sits on the first int that did not fit.
#[test]
fn a_packed_record_keeps_its_int_across_the_entry() {
    let fixture = "tests/golden/entryfile/a_packed_record_across_the_entry";
    let answer = |engine: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(fixture)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (native, complaint) = answer(&[]);
    let (interp, _) = answer(&["--interp"]);

    assert_eq!(complaint, "", "native refused a packed record");
    assert_eq!(
        native,
        "spot/pt -8 \"a\" spot/pt 36028797018963968 \"a\" spot/pt -9223372036854775808 \"a\"\n\
         -7 0 -9223372036854775808\n\
         [spot/pt -8 \"a\" spot/pt 36028797018963968 \"a\" spot/pt -9223372036854775808 \"a\"]\n"
    );
    assert_eq!(interp, native, "the engines disagree on a packed record");
}

/// A list grown through a helper is carried across the loop's rewind, and the
/// pop that hands it back asks whether its elements survive. At sixty-four
/// elements that question goes through a memo table, and a program whose
/// first beat began on an empty arena found the table unopened: native died
/// reading wild memory, reported as running out of stack. The module layout is
/// the reproduction, since an entry file's statements are what leave the arena
/// empty when the first beat begins.
#[test]
fn a_list_pushed_through_a_helper_survives_sixty_four() {
    let fixture = "tests/golden/entryfile/a_list_pushed_through_a_helper_past_sixty_four/main.kso";
    let answer = |engine: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(fixture)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (native, complaint) = answer(&[]);
    let (interp, _) = answer(&["--interp"]);

    assert_eq!(complaint, "", "native died growing a list past sixty-four through a helper");
    assert_eq!(native, "64\n1000\n");
    assert_eq!(interp, native, "the engines disagree on a list grown through a helper");
}

/// A loop that carries maps and reads them builds each one a sorted view, and
/// with the map headers in the loop's carry buffer the views register at the
/// loop's depth. The pop that copied the loop's result out of the carry buffer
/// handed those registrations up to the enclosing depth, which flushed them
/// after the buffer had been reused; native freed a pointer into the middle of
/// an arena block. The program writes and reads two files, so it runs from a
/// directory of its own.
#[test]
fn a_view_left_in_a_carry_buffer_is_not_handed_up() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/entryfile/a_view_left_in_a_carry_buffer/main.kso");
    let scratch = std::env::temp_dir().join(format!("kanso-carried-view-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("scratch directory");
    let answer = |engine: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(&fixture)
            .args(engine)
            .current_dir(&scratch)
            .output()
            .expect("kanso runs");
        (
            String::from_utf8_lossy(&done.stdout).into_owned(),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };

    let (native, complaint) = answer(&[]);
    let (interp, _) = answer(&["--interp"]);
    let _ = std::fs::remove_dir_all(&scratch);

    assert_eq!(complaint, "", "native died flushing a view a carry buffer held");
    assert_eq!(native, "2\n< b\n---\n> B\n7\n< g\n---\n> G\n> hstatus 1\n");
    assert_eq!(interp, native, "the engines disagree on the carried diff");
}

/// `rolls =` above indented effect lines names a group in an entry, as it
/// does under a library constant, and the group's members run concurrently:
/// the sleeper prints after the line beside it (#2205). An entry refused the
/// shape with a message about `if` and indented arguments, neither of which
/// the reader wrote.
#[test]
fn an_entry_names_a_group() {
    let fixture = "tests/golden/entryfile/a_named_group_in_the_entry/main.kso";
    for engine in [&[][..], &["--interp"][..]] {
        let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(fixture)
            .args(engine)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("kanso runs");
        assert_eq!(String::from_utf8_lossy(&done.stderr), "", "{engine:?}");
        assert_eq!(String::from_utf8_lossy(&done.stdout), "fast\nslow\ndone\n", "{engine:?}");
    }
}

fn said_by(args: &[&str]) -> (String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("kanso runs");
    (
        String::from_utf8_lossy(&done.stdout).into_owned(),
        String::from_utf8_lossy(&done.stderr).into_owned(),
    )
}

/// A type may sit under a type of another module, and a typeset may hold one,
/// where the declaration is the only place the import is named. The import
/// read as unused, and the type kept a parent nothing was called.
#[test]
fn a_type_may_sit_over_or_under_another_modules() {
    let fixture = "tests/golden/entryfile/a_type_over_another_modules/main.kso";
    let want = ("an animal\nsomething else\ntrue false\ntrue\n".to_string(), String::new());
    assert_eq!(said_by(&["run", fixture]), want);
    assert_eq!(said_by(&["run", fixture, "--interp"]), want);
}

/// Nothing reads what a line of a program answers, so a line that can answer a
/// failure is refused: once each, the last line among them, and the line that
/// is the whole program too.
#[test]
fn a_line_that_can_fail_unread_is_refused_once() {
    let refused = |at: &str, what: &str, source: &str| {
        let fixture = format!("tests/golden/entryfile/{at}/main.kso");
        let line = source.split(':').next().expect("a line number");
        let text = &source[line.len() + 1..];
        format!(
            "error[exhaustive]: this can answer a `{what}`, and nothing reads a line's answer — \
             hand it on with `.>` to a function with an arm for it\n  --> {fixture}:{line}:1\n   \
             {line} | {text}\n       ^\n"
        )
    };
    let several = "a_failure_on_a_line_of_its_own";
    let (_, err) = said_by(&["check", &format!("tests/golden/entryfile/{several}/main.kso")]);
    let first = refused(several, "os/unwritable", "3:os/write_file \"/nope/first\" \"one\"");
    let last = refused(several, "os/unwritable", "6:os/write_file \"/nope/last\" \"three\"");
    assert_eq!(err, format!("{first}{last}"));

    let lone = "a_failure_on_the_only_line";
    let (_, err) = said_by(&["check", &format!("tests/golden/entryfile/{lone}/main.kso")]);
    assert_eq!(err, refused(lone, "os/unwritable", "3:os/make_dir \"/nope/first\""));
}
