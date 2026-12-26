//! `kanso run` keeps every program it compiles in the temp directory, so an
//! unchanged one runs again with no clang. Nothing removed one: a day of
//! generated programs left about 106,000 of them, some 30 GB, and filled the
//! disk (kanso#2663). A compile now drops the ones used longest ago once the
//! rest pass a gibibyte.

use std::fs::{File, FileTimes};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

/// A file of this size that takes no room on the disk, last used `days` ago.
fn left(dir: &Path, name: &str, days: u64) -> PathBuf {
    let path = dir.join(name);
    let file = File::create(&path).expect("it writes");
    file.set_len(400 << 20).expect("it grows");
    let then = SystemTime::now() - Duration::from_secs(days * 86_400);
    file.set_times(FileTimes::new().set_accessed(then).set_modified(then)).expect("it is dated");
    path
}

fn ran(temp: &Path, text: &str) {
    let file = temp.join("main.kso");
    std::fs::write(&file, text).expect("the program writes");
    let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["run", "main.kso"])
        .env("TMPDIR", temp)
        .current_dir(temp)
        .output()
        .expect("kanso runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
}

#[cfg(unix)]
#[test]
fn a_compile_drops_the_binaries_used_longest_ago() {
    let temp = std::env::temp_dir().join("kanso-run-cache-holds-to-a-size");
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).expect("a directory to stage in");
    let run_last_month = left(&temp, "kanso_run_a", 30);
    let played_last_week = left(&temp, "kanso_play_b", 7);
    let run_yesterday = left(&temp, "kanso_run_c", 1);
    let not_ours = left(&temp, "somebody_elses", 90);

    ran(&temp, "print \"one\"\n");
    assert!(!run_last_month.exists(), "the binary used longest ago is still there");
    assert!(played_last_week.exists(), "the rest fit, and one of them went");
    assert!(run_yesterday.exists(), "the rest fit, and one of them went");
    assert!(not_ours.exists(), "a file the cache never wrote went");

    // The same program again compiles nothing, so it asks nothing.
    let run_last_year = left(&temp, "kanso_run_d", 365);
    ran(&temp, "print \"one\"\n");
    assert!(run_last_year.exists(), "a warm run went through the cache");
    std::fs::remove_dir_all(&temp).expect("the stage clears");
}
