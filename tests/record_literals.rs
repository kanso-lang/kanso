//! Record literals (`{ field:value ... }` and multi-line closure records) and
//! compile-time soundness of callbacks stored in record fields (#2719).

use std::process::Command;

fn run_kanso(subcmd: &str, name: &str, src: &str, extra: &[&str]) -> std::process::Output {
    let dir = std::env::temp_dir().join(format!("kanso_record_lits_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("sample.kso");
    std::fs::write(&file, src).expect("write source");
    let out = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg(subcmd)
        .arg(&file)
        .args(extra)
        .output()
        .expect("kanso runs");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn single_and_multiline_record_literals_agree_across_engines() {
    let src = "\
type animal
  eat
  move
  name

fn felid_move x y speed
  \"stalk {x},{y} at {speed}\"

fn cat x:int y:int
  speed = x + y
  {
    eat: food ->
      msg = \"eating {food}\"
      msg
    move: () ->
      felid_move x y speed
    name: \"fluffy\"
  }

fn feed a food
  \"{a.name}: {a.eat food} | {a.move ()}\"

fn bark ()
  \"woof\"

c = cat 3 4
d = animal (f -> \"chomping {f}\") &bark \"rover\"
p = { a:1 b:\"hi\" }
p2 = merge p { \"a\":9 }
eq = p == { a:1 b:\"hi\" }
print (feed c \"fish\") >> print (feed d \"bone\") >> print \"{p} / {p2} / {eq}\"
";
    let expected = "\
fluffy: eating fish | stalk 3,4 at 7
rover: chomping bone | woof
{ a:1 b:\"hi\" } / { a:9 b:\"hi\" } / true";
    for extra in [&[][..], &["--interp"][..]] {
        let out = run_kanso("play", "both_forms", src, extra);
        assert!(
            out.status.success(),
            "engine {extra:?} stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), expected);
    }
}

#[test]
fn record_literal_formatting_is_enforced() {
    // Alphabetical field order.
    let bad_order = "p = { b:1 a:2 }\nprint \"{p}\"\n";
    let out = run_kanso("check", "bad_order", bad_order, &[]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("alphabetical order"),
        "got: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Single-line tight colon.
    let bad_space = "p = { a: 1 b: 2 }\nprint \"{p}\"\n";
    let out = run_kanso("check", "bad_space", bad_space, &[]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("single-line record field is tight"),
        "got: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Short pure-data record must sit on one line.
    let needless_ml = "p = {\n  a: 1\n  b: 2\n}\nprint \"{p}\"\n";
    let out = run_kanso("check", "needless_ml", needless_ml, &[]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("this record fits on one line"),
        "got: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn record_field_callback_bad_arg_to_annotated_fn_rejected() {
    let src = "\
fn eat_fish x:string
  \"ate {x}\"

fn feed a
  a.eat 42

c = { eat:&eat_fish }
print (feed c)
";
    let out = run_kanso("check", "field_annotated_bad", src, &[]);
    assert!(!out.status.success(), "must reject passing int to string-taking field callback");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("eat_fish") && err.contains("int"), "got: {err}");
}

#[test]
fn record_field_callback_bad_arg_to_lambda_rejected() {
    let src = "\
fn cat ()
  {
    eat: food -> food + 1
  }

fn feed a
  a.eat \"fish\"

print (feed (cat ()))
";
    let out = run_kanso("check", "field_lambda_bad", src, &[]);
    assert!(!out.status.success(), "must reject passing string to `+` lambda in record field");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`+`") && err.contains("string"), "got: {err}");
}

#[test]
fn extracted_record_field_callback_bad_arg_rejected() {
    let src = "\
fn cat ()
  {
    eat: food -> food + 1
  }

fn feed a
  f = a.eat
  f \"fish\"

print (feed (cat ()))
";
    let out = run_kanso("check", "field_extracted_bad", src, &[]);
    assert!(!out.status.success(), "must reject bad arg through local bound to field");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`+`") && err.contains("string"), "got: {err}");
}

#[test]
fn record_field_callback_wrong_arity_rejected() {
    let src = "\
fn cat ()
  {
    eat: food -> \"ate {food}\"
  }

fn feed a
  a.eat \"fish\" \"extra\"

print (feed (cat ()))
";
    let out = run_kanso("check", "field_wrong_arity", src, &[]);
    assert!(!out.status.success(), "must reject wrong arity on field callback");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("takes 1 argument, not 2"), "got: {err}");
}

#[test]
fn nominal_type_field_callback_bad_arg_rejected() {
    let src = "\
type box
  f

fn inc x:int
  x + 1

b = box &inc
print (b.f \"nope\")
";
    let out = run_kanso("check", "nominal_field_bad", src, &[]);
    assert!(!out.status.success(), "must reject bad arg to callback stored in nominal type");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("inc") && err.contains("string"), "got: {err}");
}

#[test]
fn distinct_sites_of_same_record_shape_stay_independent() {
    let src = "\
a = { f:(x -> x + 1) }
b = { f:(s -> \"{s}!\") }
print \"{a.f 1} {b.f \"hi\"}\"
";
    for extra in [&[][..], &["--interp"][..]] {
        let out = run_kanso("play", "distinct_sites", src, extra);
        assert!(
            out.status.success(),
            "engine {extra:?} stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "2 hi!");
    }
}

#[test]
fn heterogeneous_animals_with_one_incompatible_callback_rejected() {
    let src = "\
fn cat ()
  { eat:(x -> x + 1) }

fn dog ()
  { eat:(s -> \"{s}!\") }

fn feed a
  a.eat \"bone\"

print (feed (cat ())) >> print (feed (dog ()))
";
    let out = run_kanso("check", "heterogeneous_bad", src, &[]);
    assert!(!out.status.success(), "must reject when one passed record rejects the arg");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`+`") && err.contains("string"), "got: {err}");
}

#[test]
fn record_field_callback_return_misuse_rejected() {
    let src = "\
fn cat ()
  {
    speak: () -> \"meow\"
  }

fn loud a
  a.speak () + 1

print (loud (cat ()))
";
    let out = run_kanso("check", "return_misuse", src, &[]);
    assert!(!out.status.success(), "must reject adding int to string returned by field callback");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`+`") && err.contains("string"), "got: {err}");
}

#[test]
fn destructured_record_callback_bad_arg_rejected() {
    let src = "\
type holder
  run

fn apply (holder f) x
  f x

h = holder (n -> n + 1)
print \"{apply h \"oops\"}\"
";
    let out = run_kanso("check", "destructured_bad", src, &[]);
    assert!(
        !out.status.success(),
        "must reject bad arg passed to callback extracted via Pattern::Ctor"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`+`") && err.contains("string"), "got: {err}");
}
