//! End-to-end tests for lazy + concurrent-by-default I/O and `>>` sequencing
//! (#2718). Every case is verified on both the native compiler and `--interp`.

use std::process::Command;

fn run_both(name: &str, source: &str) -> String {
    let dir = std::env::temp_dir().join(format!("kanso-concur-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir created");
    let file = dir.join("prog.kso");
    std::fs::write(&file, source).expect("program written");

    let native = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("play")
        .arg(&file)
        .output()
        .expect("native kanso ran");
    assert!(
        native.status.success(),
        "{name} native failed:\n{}",
        String::from_utf8_lossy(&native.stderr)
    );
    let native_out = String::from_utf8_lossy(&native.stdout).into_owned();

    let interp = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("play")
        .arg(&file)
        .arg("--interp")
        .output()
        .expect("interp kanso ran");
    assert!(
        interp.status.success(),
        "{name} interp failed:\n{}",
        String::from_utf8_lossy(&interp.stderr)
    );
    let interp_out = String::from_utf8_lossy(&interp.stdout).into_owned();
    assert_eq!(native_out, interp_out, "{name}: native and --interp disagreed");

    let _ = std::fs::remove_dir_all(&dir);
    native_out
}

#[test]
fn independent_bindings_and_arguments_run_concurrently() {
    let out = run_both(
        "concur-bindings-args",
        r#"import "std/time"

fn task tag ms
  print "start:{tag}" >> time/sleep ms >> print "end:{tag}" >> tag

fn pair x y
  "{x}+{y}"

a = task "a" 20
b = task "b" 10
c = a >> b >> pair (task "c" 20) (task "d" 10)
print "{a},{b},{c}"
"#,
    );
    assert_eq!(
        out,
        "start:a\nstart:b\nend:b\nend:a\nstart:c\nstart:d\nend:d\nend:c\na,b,c+d\n"
    );
}

#[test]
fn inline_and_named_seq_are_equivalent_and_support_diamond_dags() {
    let out = run_both(
        "diamond-dag",
        r#"import "std/time"

fn step tag ms
  print "start:{tag}" >> time/sleep ms >> print "end:{tag}" >> tag

# Inline >>
inline_res = step "i1" 5 >> step "i2" 5

# Named >>
foo = inline_res >> step "foo" 10
left = foo >> step "L" 20
right = foo >> step "R" 10
print "{foo}:{left}:{right}"
"#,
    );
    assert_eq!(
        out,
        "start:i1\nend:i1\nstart:i2\nend:i2\nstart:foo\nend:foo\nstart:L\nstart:R\nend:R\nend:L\nfoo:L:R\n"
    );
}

#[test]
fn lazy_if_and_guard_run_only_the_taken_branch() {
    let out = run_both(
        "lazy-branches",
        r#"fn io_tag tag
  print "ran:{tag}" >> tag

fn pick_if flag
  a = io_tag "if-true"
  b = io_tag "if-false"
  if flag a b

fn pick_guard flag
  a = io_tag "guard-early"
  a2 = "{a}!"
  b = io_tag "guard-rest"
  return a2 if flag
  b

r1 = pick_if true
r2 = r1 >> pick_if false
r3 = r2 >> pick_guard true
r4 = r3 >> pick_guard false
print "{r1},{r2},{r3},{r4}"
"#,
    );
    assert_eq!(
        out,
        "ran:if-true\nran:if-false\nran:guard-early\nran:guard-rest\nif-true,if-false,guard-early!,guard-rest\n"
    );
}

#[test]
fn seq_discards_error_values_on_the_left_and_held_recipes_wait() {
    let out = run_both(
        "discard-err-and-held",
        r#"import "std/os"

fn say tag
  print "say:{tag}" >> tag

# Inline and named discarded os/failure values on left of >>
a = os/read_file "/no/such/kanso/file/1" >> "inline-ok"
missing = os/read_file "/no/such/kanso/file/2"
b = a >> missing >> "named-ok"

# Held recipe with & does not run until invoked
recipe = &say "later"
c = b >> print "before" >> recipe () >> print "after"
print "{a},{b},{c}"
"#,
    );
    assert_eq!(out, "before\nsay:later\nafter\ninline-ok,named-ok,<done>\n");
}

#[test]
fn five_wide_wave_and_two_way_join_return_exact_values() {
    let out = run_both(
        "five-wide-and-join",
        r#"import "std/time"

fn t n ms
  time/sleep ms >> print "t{n}" >> n

fn join_rhs_finishes_first ()
  t 1 25
  t 2 5

fn join_lhs_finishes_first ()
  t 3 5
  t 4 25

r1 = join_rhs_finishes_first ()
r2 = r1 >> join_lhs_finishes_first ()

a = r2 >> t 10 25
b = r2 >> t 20 15
c = r2 >> t 30 20
d = r2 >> t 40 5
e = r2 >> t 50 10
print "{r1},{r2},{a + b + c + d + e}"
"#,
    );
    assert_eq!(out, "t2\nt1\nt3\nt4\nt40\nt50\nt20\nt30\nt10\n2,4,150\n");
}
