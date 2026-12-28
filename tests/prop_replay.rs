//! Property-based testing end-to-end: shrinking counterexamples, deterministic
//! `--replay` / `--seed` reproduction, and flag validation on `kanso test`.

use std::path::PathBuf;
use std::process::Command;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kanso-prop-replay-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir creates");
    dir
}

fn kanso(args: &[&str], cwd: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(args)
        .current_dir(cwd)
        .env_remove("KANSO_SEED")
        .output()
        .expect("kanso binary runs")
}

#[test]
fn failing_property_prints_minimal_counterexample_and_replays_identically() {
    let dir = temp_dir("replay");
    let file = dir.join("prop_fail_test.kso");
    std::fs::write(
        &file,
        concat!(
            "import \"std/prop\"\n\n",
            "test_small_bound = prop/for_all (prop/int_between 0 1000) (n -> n < 10)\n\n",
            "test_short_list =\n",
            "  gen = prop/list_of (prop/int_between 0 100)\n",
            "  prop/for_all gen (xs -> length xs < 3)\n",
        ),
    )
    .expect("test fixture writes");

    let first = kanso(&["test", "prop_fail_test.kso"], &dir);
    let out1 = String::from_utf8_lossy(&first.stdout).into_owned();
    let err1 = String::from_utf8_lossy(&first.stderr).into_owned();
    assert_eq!(first.status.code(), Some(1), "stdout: {out1}\nstderr: {err1}");
    assert_eq!(err1, "", "unexpected stderr: {err1}");

    // Both failing properties shrink to their exact minimal counterexamples.
    assert!(out1.contains("test_small_bound ... FAILED (returned prop/falsified "), "{out1}");
    assert!(out1.contains(" 10 false)"), "expected shrunk input 10 in:\n{out1}");
    assert!(out1.contains(" [0 0 0] false)"), "expected shrunk input [0 0 0] in:\n{out1}");
    assert!(out1.contains("0 passed, 2 failed\n"), "{out1}");

    let replay_prefix = "replay with: kanso test prop_fail_test.kso --replay ";
    let replay_line = out1
        .lines()
        .find(|line| line.starts_with(replay_prefix))
        .unwrap_or_else(|| panic!("missing replay hint in:\n{out1}"));
    let seed = replay_line.strip_prefix(replay_prefix).expect("prefix checked");
    assert!(seed.parse::<u64>().is_ok(), "seed should parse as u64: {seed}");

    // Replaying with --replay reproduces the exact same failure byte-for-byte.
    let replayed = kanso(&["test", "prop_fail_test.kso", "--replay", seed], &dir);
    assert_eq!(replayed.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout), out1);
    assert_eq!(String::from_utf8_lossy(&replayed.stderr), "");

    // --seed is a synonym for --replay and overrides KANSO_SEED in the env.
    let seeded = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["test", "prop_fail_test.kso", "--seed", seed])
        .current_dir(&dir)
        .env("KANSO_SEED", "999999")
        .output()
        .expect("kanso binary runs");
    assert_eq!(seeded.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&seeded.stdout), out1);
    assert_eq!(String::from_utf8_lossy(&seeded.stderr), "");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_seed_or_replay_flags_exit_with_usage_error() {
    let dir = temp_dir("bad-flags");
    let file = dir.join("ok_test.kso");
    std::fs::write(&file, "test_ok = true\n").expect("fixture writes");

    for (args, expected_head) in [
        (
            &["test", "ok_test.kso", "--replay", "abc"][..],
            "kanso: `--replay` wants a non-negative integer seed, got `abc`",
        ),
        (
            &["test", "ok_test.kso", "--seed", "-7"][..],
            "kanso: `--seed` wants a non-negative integer seed, got `-7`",
        ),
        (
            &["test", "ok_test.kso", "--replay"][..],
            "kanso: `--replay` wants a non-negative integer seed",
        ),
        (
            &["check", "ok_test.kso", "--replay", "42"][..],
            "kanso: `check` does not take `--replay`",
        ),
    ] {
        let out = kanso(args, &dir);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "", "{args:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(err.lines().next(), Some(expected_head), "{args:?}: {err}");
        assert!(err.contains("usage: kanso <verb>"), "{args:?}: {err}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn std_prop_agrees_between_native_and_interpreter() {
    let dir = temp_dir("differential");
    let file = dir.join("main.kso");
    std::fs::write(
        &file,
        "import \"std/prop\"\n\n\
         cfg = prop/config 42 100\n\
         r1 = prop/check cfg (prop/int_between 0 1000) (n -> n < 10)\n\
         gen = prop/list_of (prop/int_between 0 100)\n\
         r2 = prop/check cfg gen (xs -> length xs < 3)\n\
         print \"{r1}\"\n\
         print \"{r2}\"\n",
    )
    .expect("fixture writes");

    let interp = kanso(&["run", "main.kso", "--interp"], &dir);
    assert_eq!(
        interp.status.code(),
        Some(0),
        "interp stderr: {}",
        String::from_utf8_lossy(&interp.stderr)
    );
    let native = kanso(&["run", "main.kso"], &dir);
    assert_eq!(
        native.status.code(),
        Some(0),
        "native stderr: {}",
        String::from_utf8_lossy(&native.stderr)
    );

    let interp_out = String::from_utf8_lossy(&interp.stdout);
    let native_out = String::from_utf8_lossy(&native.stdout);
    assert_eq!(native_out, interp_out);
    assert!(interp_out.contains("seed 42: input 10, got false"), "{interp_out}");
    assert!(interp_out.contains("seed 42: input [0 0 0], got false"), "{interp_out}");

    let _ = std::fs::remove_dir_all(&dir);
}
