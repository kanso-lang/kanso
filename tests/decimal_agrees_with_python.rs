//! `std/decimal` against Python's `fractions` and `decimal` modules.
//!
//! scripts/decimal_cases.py writes the cases and their answers, and
//! tests/decimal holds 1,200 of them: sums, products, quotients, roundings
//! on and off a tie, comparisons, and texts that are and are not numbers.
//! The judge (tests/decimal/judge) imports the library as any program does.
//!
//! WATCHED RED by rounding every tie away from zero: the first disagreement
//! is `round -230.5 … 0`, wanting -230 and getting -231.

use std::process::Command;

fn judged(flags: &[&str]) {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let read = |name: &str| {
        std::fs::read_to_string(root.join("tests/decimal").join(name)).expect("the corpus reads")
    };
    let out = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["run", "tests/decimal/judge"])
        .args(flags)
        .args(["--", "tests/decimal/cases.txt"])
        .current_dir(&root)
        .output()
        .expect("kanso runs");
    assert!(out.status.success(), "the judge failed: {}", String::from_utf8_lossy(&out.stderr));
    let (cases, want) = (read("cases.txt"), read("answers.txt"));
    let got = String::from_utf8(out.stdout).expect("answers are text");
    assert_eq!(got.lines().count(), 1200, "one answer a case");
    for ((case, w), g) in cases.lines().zip(want.lines()).zip(got.lines()) {
        assert_eq!(g, w, "`{case}`, where Python has the right-hand answer");
    }
}

#[test]
fn std_decimal_agrees_with_python_natively() {
    judged(&[]);
}

#[test]
fn std_decimal_agrees_with_python_on_the_interpreter() {
    judged(&["--interp"]);
}
