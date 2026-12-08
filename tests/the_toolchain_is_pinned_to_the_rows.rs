//! Every workflow installs the rustc that the goldens were measured under, and
//! names it rather than following `stable`.
//!
//! A golden whose measured-on line names rustc holds numbers that belong to
//! that rustc: the compiler's instruction counts, the interpreter's run, the
//! emitter, start-up. Until 2026-10-04 every job installed
//! `dtolnay/rust-toolchain@stable`, so the runner's rustc moved whenever a new
//! release shipped. It went from 1.98.1 to 1.99.0 after 2026-10-01, and the
//! cost goldens job went red on every pull request, a docs-only one included.
//! The rows the runner printed under 1.99.0 had fallen by up to 2.55% on a tree
//! whose code had not changed. Taking them would have credited the compiler
//! with the toolchain's work, which the 2026-09-15 rule forbids: a counter reads
//! the code under test and nothing else, and external state is put into a known
//! state before it is measured.
//!
//! So the version has one home, `rust-toolchain.toml`, which a checkout builds
//! with by default. Every workflow installs rust through `.github/actions/rust`,
//! which reads that file, and the version is the one every golden's
//! measured-on line names. Moving to a new rustc is then one pull request that
//! changes the file and re-sits the rows.

use std::fs;
use std::path::Path;

const ACTION: &str = "./.github/actions/rust";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The `channel` that `rust-toolchain.toml` names, if the file names one.
fn checkout_channel(text: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("channel"))
        .filter_map(|rest| rest.trim().strip_prefix('='))
        .map(|v| v.trim().trim_matches('"').to_string())
        .next()
}

/// The release version the checkout pins. Without the file, a container's own
/// default answers every `cargo` run, and on 2026-10-06 that was 1.94.1: two
/// log entries published playground sizes measured under it, 69,948 bytes off
/// what the pinned rustc builds. No gate reads a module's size, so nothing
/// caught it.
fn pinned() -> String {
    let file = fs::read_to_string(root().join("rust-toolchain.toml"))
        .expect("rust-toolchain.toml pins the checkout's rustc");
    let want = checkout_channel(&file).expect("rust-toolchain.toml names a channel");
    assert!(
        want.split('.').count() == 3 && want.split('.').all(|p| p.parse::<u32>().is_ok()),
        "rust-toolchain.toml names {want:?}, which is not a release version like 1.98.1"
    );
    want
}

/// Every workflow installs rust through the one action, and the action reads
/// the version from rust-toolchain.toml. A step that calls the installer
/// directly picks its rustc some other way, which is how `@stable` floated.
#[test]
fn every_workflow_installs_the_rustc_the_checkout_names() {
    let action = fs::read_to_string(root().join(".github/actions/rust/action.yml"))
        .expect("the rust action reads");
    assert!(
        action.contains("rust-toolchain.toml")
            && action.contains("toolchain: ${{ steps.channel.outputs.channel }}"),
        "the rust action installs a rustc it does not read from rust-toolchain.toml"
    );
    let mut installing = 0;
    let mut problems = Vec::new();
    let mut files: Vec<_> = fs::read_dir(root().join(".github/workflows"))
        .expect("the workflows directory")
        .map(|e| e.expect("a workflow entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "yml"))
        .collect();
    files.sort();
    for path in &files {
        let text = fs::read_to_string(path).expect("a readable workflow");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        for (i, line) in text.lines().enumerate() {
            if line.contains(ACTION) {
                installing += 1;
            }
            if line.contains("dtolnay/rust-toolchain@") || line.contains("RUST_TOOLCHAIN") {
                problems.push(format!("{name} line {}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "a workflow installs a rustc without {ACTION}:\n  {}",
        problems.join("\n  ")
    );
    assert!(installing > 0, "no workflow installs rust at all");
}

#[test]
fn the_pinned_rustc_is_the_one_the_goldens_name() {
    let want = pinned();
    let mut naming = 0;
    let mut wrong = Vec::new();
    let mut files: Vec<_> = fs::read_dir(root().join("bench"))
        .expect("bench")
        .map(|e| e.expect("a bench entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    for path in &files {
        let text = fs::read_to_string(path).expect("a readable golden");
        for line in text.lines() {
            let Some(facts) = line.strip_prefix("# measured-on ") else { continue };
            for fact in facts.split(' ') {
                if let Some(v) = fact.strip_prefix("rustc=") {
                    naming += 1;
                    if v != want {
                        let name = path.file_name().unwrap().to_string_lossy();
                        wrong.push(format!("{name} names rustc={v}"));
                    }
                }
            }
        }
    }
    assert!(naming > 0, "no golden names a rustc, so nothing here is checked");
    assert!(
        wrong.is_empty(),
        "rust-toolchain.toml pins rustc {want} and these goldens were measured under another:\n  {}",
        wrong.join("\n  ")
    );
}
