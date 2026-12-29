//! `std/decimal` overloads `+`, `-`, and `*`, which makes `decimal/decimal` a
//! named outcome alongside `decimal/malformed`. Importing `std/decimal` must
//! not cause unrelated modules (`std/sha256`, `std/p256`, `std/regexp`,
//! `std/prop`, or user code indexing lists/records) to fail exhaustiveness on
//! `xs[i] + 1`, while still catching genuine `decimal/decimal` values passed
//! to operations that do not take them.

use std::process::Command;

fn check_source(name: &str, src: &str) -> std::process::Output {
    let dir = std::env::temp_dir().join(format!("kanso_dec_interop_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("main.kso");
    std::fs::write(&file, src).expect("write source");
    let out = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["check", file.to_str().unwrap()])
        .output()
        .expect("kanso check runs");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn decimal_imports_cleanly_beside_every_standard_module() {
    let modules = [
        ("base64", "base64/encode [1 2 3]"),
        ("bits", "bits/xor 1 2"),
        ("json", "json/decode \"1\""),
        ("list", "list/sum [1 2]"),
        ("math", "math/sqrt 4.0"),
        ("p256", "p256/verified? [] [] [] []"),
        ("path", "path/join \"a\" \"b\""),
        ("prop", "prop/for_all prop/bool (b -> b or not b)"),
        ("regexp", "regexp/to_pattern \"a+\""),
        ("sha256", "sha256/digest [1 2 3]"),
        ("text", "text/split \"a,b\" \",\""),
        ("time", "time/now ()"),
    ];
    for (m, call) in modules {
        let imports = if m < "decimal" {
            format!("import \"std/{m}\"\nimport \"std/decimal\"")
        } else {
            format!("import \"std/decimal\"\nimport \"std/{m}\"")
        };
        let src =
            format!("{imports}\n\na = decimal/of \"1.5\"\nb = {call}\nprint \"{{a}} {{b}}\"\n");
        let out = check_source(m, &src);
        assert!(
            out.status.success(),
            "std/decimal + std/{m} failed to check:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
    }
}

#[test]
fn real_decimal_arithmetic_still_refuses_bit_ops() {
    let src = "import \"std/decimal\"\n\nx = decimal/scaled 1 2 + 1\nprint (x & 1)\n";
    let out = check_source("real_decimal", src);
    assert!(!out.status.success(), "expected exhaustiveness error on decimal & 1");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("decimal/decimal") && stderr.contains("`&` does not take one"),
        "unexpected diagnostic:\n{stderr}"
    );
}
