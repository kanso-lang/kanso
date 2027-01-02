//! `play` run twice does the same work twice.
//!
//! A constant is worked out once and kept. `play` is written as one, and what
//! it answers is work to be run, whose lines write in place what they alone
//! hold. Kept after the first run, that work held the list the first run had
//! grown, and the second went on from there.

use std::process::Command;

const PLAY: &str = "fn grown xs 0
  print \"{xs}\"

fn grown xs i
  print \"at {i}\" >> grown (push xs i) (i - 1)

pub play = grown [] 2
";

#[test]
fn work_run_twice_starts_over() {
    let dir = std::env::temp_dir().join(format!("kanso-twice-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    std::fs::write(dir.join("twice.kso"), PLAY).expect("writes");
    let entry = dir.join("run.kso");
    std::fs::write(&entry, "import \"./twice\"\n\ntwice/play >> twice/play\n").expect("writes");
    for engine in [&[][..], &["--interp"][..]] {
        let out = Command::new(env!("CARGO_BIN_EXE_kanso"))
            .arg("run")
            .arg(&entry)
            .args(engine)
            .output()
            .expect("kanso runs");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "at 2\nat 1\n[2 1]\nat 2\nat 1\n[2 1]\n",
            "{engine:?} said {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    std::fs::remove_dir_all(&dir).expect("removed");
}
