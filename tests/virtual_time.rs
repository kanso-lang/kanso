//! Deterministic virtual clock for `kanso test --virtual-time`: instant sleep,
//! logical fiber ordering, `KANSO_NOW` start time, `--replay` composition, and
//! CLI flag rejection on non-`test` verbs.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kanso-vtime-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir creates");
    dir
}

fn kanso(args: &[&str], cwd: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(args)
        .current_dir(cwd)
        .env_remove("KANSO_NOW")
        .env_remove("KANSO_SEED")
        .output()
        .expect("kanso binary runs")
}

#[test]
fn sleep_advances_virtual_clock_without_waiting_and_resets_per_test() {
    let dir = temp_dir("sleep-instant");
    let file = dir.join("sleep_test.kso");
    std::fs::write(
        &file,
        concat!(
            "import \"std/time\"\n\n",
            "test_sixty_second_sleep =\n",
            "  start = time/now ()\n",
            "  time/sleep 60000\n",
            "  after = time/now ()\n",
            "  start == 0 and after == 60000\n\n",
            "test_fresh_clock_per_test =\n",
            "  start = time/now ()\n",
            "  time/sleep 250\n",
            "  after = time/now ()\n",
            "  start == 0 and after == 250\n",
        ),
    )
    .expect("fixture writes");

    let started = Instant::now();
    let out = kanso(&["test", "sleep_test.kso", "--virtual-time"], &dir);
    let elapsed = started.elapsed();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stdout: {stdout}\nstderr: {stderr}");
    assert_eq!(stderr, "");
    assert_eq!(
        stdout,
        "test_sixty_second_sleep ... ok\ntest_fresh_clock_per_test ... ok\n2 passed, 0 failed\n"
    );
    assert!(
        elapsed < Duration::from_millis(500),
        "virtual sleep took {elapsed:?}, expected < 500ms"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fiber_together_wakes_in_exact_logical_order_and_advances_virtual_clock() {
    let dir = temp_dir("fiber-together");
    let file = dir.join("together_test.kso");
    std::fs::write(
        &file,
        concat!(
            "import \"std/fiber\"\n",
            "import \"std/time\"\n\n",
            "fn wait_and_stamp label ms\n",
            "  time/sleep ms\n",
            "  t = time/now ()\n",
            "  print \"{label}:{t}\"\n",
            "  t\n\n",
            "test_together_virtual_clock =\n",
            "  stamps = fiber/together [\n",
            "    (() -> wait_and_stamp \"slow\" 5000)\n",
            "    (() -> wait_and_stamp \"fast\" 2000)\n",
            "  ]\n",
            "  ended = time/now ()\n",
            "  stamps == [5000 2000] and ended == 5000\n",
        ),
    )
    .expect("fixture writes");

    let started = Instant::now();
    let out = kanso(&["test", "together_test.kso", "--virtual-time"], &dir);
    let elapsed = started.elapsed();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stdout: {stdout}\nstderr: {stderr}");
    assert_eq!(stderr, "");
    assert_eq!(
        stdout,
        "fast:2000\nslow:5000\ntest_together_virtual_clock ... ok\n1 passed, 0 failed\n"
    );
    assert!(
        elapsed < Duration::from_millis(500),
        "virtual fiber/together took {elapsed:?}, expected < 500ms"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kanso_now_sets_the_virtual_clock_start_time() {
    let dir = temp_dir("kanso-now");
    let file = dir.join("pinned_test.kso");
    std::fs::write(
        &file,
        concat!(
            "import \"std/time\"\n\n",
            "test_pinned_start =\n",
            "  start = time/now ()\n",
            "  time/sleep 1500\n",
            "  after = time/now ()\n",
            "  start == 1700000000000 and after == 1700000001500\n",
        ),
    )
    .expect("fixture writes");

    let started = Instant::now();
    let out = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["test", "pinned_test.kso", "--virtual-time"])
        .current_dir(&dir)
        .env("KANSO_NOW", "1700000000000")
        .env_remove("KANSO_SEED")
        .output()
        .expect("kanso binary runs");
    let elapsed = started.elapsed();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stdout: {stdout}\nstderr: {stderr}");
    assert_eq!(stderr, "");
    assert_eq!(stdout, "test_pinned_start ... ok\n1 passed, 0 failed\n");
    assert!(
        elapsed < Duration::from_millis(500),
        "virtual sleep with KANSO_NOW took {elapsed:?}, expected < 500ms"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn virtual_time_combines_with_replay_and_seed_in_any_order() {
    let dir = temp_dir("prop-vtime");
    let file = dir.join("prop_sleep_test.kso");
    std::fs::write(
        &file,
        concat!(
            "import \"std/prop\"\n",
            "import \"std/time\"\n\n",
            "fn check_after_sleep ()\n",
            "  time/sleep 60000\n",
            "  after = time/now ()\n",
            "  return false if after != 60000\n",
            "  prop/for_all (prop/int_between 0 1000) (n -> n < 10)\n\n",
            "test_prop_with_sleep = check_after_sleep ()\n",
        ),
    )
    .expect("fixture writes");

    let started = Instant::now();
    let first = kanso(&["test", "prop_sleep_test.kso", "--virtual-time"], &dir);
    let elapsed = started.elapsed();
    let out1 = String::from_utf8_lossy(&first.stdout).into_owned();
    let err1 = String::from_utf8_lossy(&first.stderr).into_owned();
    assert_eq!(first.status.code(), Some(1), "stdout: {out1}\nstderr: {err1}");
    assert_eq!(err1, "");
    assert!(out1.contains("test_prop_with_sleep ... FAILED (returned prop/falsified "), "{out1}");
    assert!(out1.contains(" 10 false)"), "{out1}");
    assert!(
        elapsed < Duration::from_millis(500),
        "virtual prop run took {elapsed:?}, expected < 500ms"
    );

    let replay_prefix = "replay with: kanso test prop_sleep_test.kso --replay ";
    let replay_line = out1
        .lines()
        .find(|line| line.starts_with(replay_prefix))
        .unwrap_or_else(|| panic!("missing replay hint in:\n{out1}"));
    let seed = replay_line
        .strip_prefix(replay_prefix)
        .and_then(|rest| rest.strip_suffix(" --virtual-time"))
        .unwrap_or_else(|| panic!("expected --virtual-time on replay hint: {replay_line}"));
    assert!(seed.parse::<u64>().is_ok(), "seed should parse as u64: {seed}");

    // Both flag orders reproduce the exact same failure byte-for-byte without waiting.
    for args in [
        &["test", "prop_sleep_test.kso", "--replay", seed, "--virtual-time"][..],
        &["test", "prop_sleep_test.kso", "--virtual-time", "--replay", seed][..],
        &["test", "prop_sleep_test.kso", "--virtual-time", "--seed", seed][..],
    ] {
        let started = Instant::now();
        let replayed = kanso(args, &dir);
        let elapsed = started.elapsed();
        assert_eq!(replayed.status.code(), Some(1), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&replayed.stdout), out1, "{args:?}");
        assert_eq!(String::from_utf8_lossy(&replayed.stderr), "", "{args:?}");
        assert!(
            elapsed < Duration::from_millis(500),
            "{args:?} took {elapsed:?}, expected < 500ms"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn virtual_time_is_rejected_on_non_test_verbs() {
    let dir = temp_dir("bad-verbs");
    let file = dir.join("prog.kso");
    std::fs::write(&file, "print \"hi\"\n").expect("fixture writes");

    for (args, expected_head) in [
        (
            &["check", "prog.kso", "--virtual-time"][..],
            "kanso: `check` does not take `--virtual-time`",
        ),
        (&["run", "prog.kso", "--virtual-time"][..], "kanso: `run` does not take `--virtual-time`"),
        (
            &["play", "prog.kso", "--virtual-time"][..],
            "kanso: `play` does not take `--virtual-time`",
        ),
        (
            &["build", "prog.kso", "--virtual-time"][..],
            "kanso: `build` does not take `--virtual-time`",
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
