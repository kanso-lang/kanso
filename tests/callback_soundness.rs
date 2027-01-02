//! Higher-order callback soundness tests: calling a function passed as a
//! parameter (named, lambda, partial, or forwarded) must hold arguments to
//! what the callee owes and preserve the callee's return type when all
//! possible callees are known.

use std::process::Command;

fn run_kanso(subcmd: &str, name: &str, src: &str) -> std::process::Output {
    let dir =
        std::env::temp_dir().join(format!("kanso_cb_soundness_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("main.kso");
    std::fs::write(&file, src).expect("write source");
    let out = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args([subcmd, file.to_str().unwrap()])
        .output()
        .expect("kanso runs");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn valid_rank2_identity_callback_runs() {
    let src = "\
fn identity x
  x

fn apply_both f
  a = f 1 + 1
  b = length (f \"hi\")
  \"{a} {b}\"

print (apply_both identity)
";
    let out = run_kanso("play", "valid_rank2", src);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "2 2");
}

#[test]
fn valid_multicaller_polymorphic_helper_runs() {
    let src = "\
fn double x
  x * 2

fn run_on f x
  f x

print \"{run_on double 5} {run_on length \"hi\"}\"
";
    let out = run_kanso("play", "valid_multicaller", src);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "10 2");
}

#[test]
fn invalid_named_callback_is_rejected_at_compile_time() {
    let src = "\
fn double x
  x * 2

fn apply_both f
  a = f 1 + 1
  b = length (f \"hi\")
  \"{a} {b}\"

print (apply_both double)
";
    let out = run_kanso("play", "invalid_named", src);
    assert!(!out.status.success(), "passing `double` to `apply_both` must fail check");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("double") && err.contains("`*`"), "got: {err}");
}

#[test]
fn invalid_lambda_callback_is_rejected_at_compile_time() {
    let src = "\
fn apply_both f
  a = f 1 + 1
  b = length (f \"hi\")
  \"{a} {b}\"

print (apply_both (x -> x * 2))
";
    let out = run_kanso("play", "invalid_lambda", src);
    assert!(!out.status.success(), "passing `(x -> x * 2)` to `apply_both` must fail check");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`*`") && err.contains("string"), "got: {err}");
}

#[test]
fn invalid_partial_callback_is_rejected_at_compile_time() {
    let src = "\
fn add a b
  a + b

fn apply_both f
  a = f 1 + 1
  b = length (f \"hi\")
  \"{a} {b}\"

print (apply_both (&add 1))
";
    let out = run_kanso("play", "invalid_partial", src);
    assert!(!out.status.success(), "passing `(&add 1)` to `apply_both` must fail check");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("add") && err.contains("`+`"), "got: {err}");
}

#[test]
fn invalid_forwarded_callback_is_rejected_at_compile_time() {
    let src = "\
fn double x
  x * 2

fn run_on f x
  f x

print (run_on double \"hi\")
";
    let out = run_kanso("play", "invalid_forwarded", src);
    assert!(!out.status.success(), "`run_on double \"hi\"` must fail check");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("double") && err.contains("`*`"), "got: {err}");
}

#[test]
fn invalid_rank2_return_misuse_is_rejected_at_compile_time() {
    let src = "\
fn identity x
  x

fn apply_both f
  a = length (f 1)
  b = f \"hi\" + 1
  \"{a} {b}\"

print (apply_both identity)
";
    let out = run_kanso("play", "invalid_return_misuse", src);
    assert!(!out.status.success(), "misusing `f 1` and `f \"hi\"` must fail check");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`length`") && err.contains("`+`"), "got: {err}");
}

#[test]
fn valid_multi_arm_callback_does_not_leak_across_arms() {
    let src = "\
fn process n:int f
  f (n + 1)

fn process s:string f
  f s

a = process 4 (n -> n * 2)
b = process \"hello\" (s -> length s)
print \"{a} {b}\"
";
    let out = run_kanso("play", "valid_multi_arm_cb", src);
    assert!(
        out.status.success(),
        "valid multi-arm callback failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "10 5");
}
