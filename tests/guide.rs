//! `kanso guide` and the embedded `SKILL.md` reference stay honest against the
//! shipped compiler and standard library.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXPECTED_TOPICS: [&str; 9] =
    ["overview", "canonical", "syntax", "dispatch", "errors", "io", "modules", "stdlib", "cli"];

fn kanso(args: &[&str]) -> (String, String, Option<i32>) {
    let done = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("kanso runs");
    (
        String::from_utf8_lossy(&done.stdout).into_owned(),
        String::from_utf8_lossy(&done.stderr).into_owned(),
        done.status.code(),
    )
}

#[test]
fn bare_guide_prints_the_whole_reference_without_frontmatter() {
    let (out, err, code) = kanso(&["guide"]);
    assert_eq!(code, Some(0), "stderr: {err}");
    assert_eq!(err, "");
    assert!(out.starts_with("# kanso\n"), "guide should start at `# kanso`, got: {out:?}");
    assert!(!out.starts_with("---"), "YAML frontmatter leaked into stdout");
    assert!(!out.contains("name: kanso"), "YAML frontmatter key leaked into stdout");
    for topic in EXPECTED_TOPICS {
        let heading = format!("\n## {topic}\n");
        assert!(out.contains(&heading), "guide is missing section `{topic}`");
    }
}

#[test]
fn topics_lists_every_section_in_order() {
    let expected = format!("{}\n", EXPECTED_TOPICS.join("\n"));
    for flag in ["topics", "--topics"] {
        let (out, err, code) = kanso(&["guide", flag]);
        assert_eq!(code, Some(0), "`kanso guide {flag}` failed: {err}");
        assert_eq!(err, "");
        assert_eq!(out, expected);
    }
}

#[test]
fn named_topic_prints_only_that_section_case_insensitively() {
    let (syntax, err, code) = kanso(&["guide", "syntax"]);
    assert_eq!(code, Some(0), "stderr: {err}");
    assert_eq!(err, "");
    assert!(syntax.starts_with("## syntax\n"), "got: {syntax:?}");
    assert!(!syntax.contains("\n## dispatch\n"), "bleed into next section");

    let (upper, err_u, code_u) = kanso(&["guide", "SYNTAX"]);
    assert_eq!(code_u, Some(0), "stderr: {err_u}");
    assert_eq!(err_u, "");
    assert_eq!(upper, syntax);

    let (stdlib, err_s, code_s) = kanso(&["guide", "stdlib"]);
    assert_eq!(code_s, Some(0), "stderr: {err_s}");
    assert_eq!(err_s, "");
    assert!(stdlib.starts_with("## stdlib\n"), "got: {stdlib:?}");
    assert!(!stdlib.contains("\n## cli\n"), "bleed into next section");
}

#[test]
fn unknown_or_extra_topic_exits_two_and_lists_valid_topics() {
    let (out, err, code) = kanso(&["guide", "not_a_topic"]);
    assert_eq!(code, Some(2));
    assert_eq!(out, "");
    assert!(err.contains("unknown guide topic `not_a_topic`"), "stderr: {err}");
    for topic in EXPECTED_TOPICS {
        assert!(err.contains(topic), "stderr omitted topic `{topic}`: {err}");
    }

    let (out2, err2, code2) = kanso(&["guide", "syntax", "extra"]);
    assert_eq!(code2, Some(2));
    assert_eq!(out2, "");
    assert!(err2.contains("takes at most one topic"), "stderr: {err2}");
}

#[test]
fn help_lists_guide() {
    let (out, err, code) = kanso(&["--help"]);
    assert_eq!(code, Some(0));
    assert_eq!(err, "");
    assert!(out.contains("guide [topic]"), "help omitted guide: {out}");
}

/// Every ```kanso or ```kanso-play block in SKILL.md must be canonical,
/// check-clean Kanso that runs cleanly through `kanso play`.
#[test]
fn every_kanso_block_in_skill_md_checks_and_plays() {
    let skill_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("SKILL.md");
    let text = std::fs::read_to_string(&skill_path).expect("SKILL.md exists");
    let blocks = extract_kanso_blocks(&text);
    assert!(!blocks.is_empty(), "SKILL.md must contain runnable kanso blocks");

    let dir = std::env::temp_dir().join(format!("kanso-guide-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir creates");

    for (index, (line_no, source)) in blocks.iter().enumerate() {
        let file = dir.join(format!("block_{}.kso", index + 1));
        std::fs::write(&file, source).expect("block writes");
        let file_str = file.to_string_lossy().into_owned();

        let (check_out, check_err, check_code) = kanso(&["check", &file_str]);
        assert_eq!(
            check_code,
            Some(0),
            "SKILL.md block {} (line {line_no}) failed `kanso check`:\nstdout: {check_out}\nstderr: {check_err}\nsource:\n{source}",
            index + 1
        );

        let (play_out, play_err, play_code) = kanso(&["play", &file_str]);
        assert_eq!(
            play_code,
            Some(0),
            "SKILL.md block {} (line {line_no}) failed `kanso play`:\nstdout: {play_out}\nstderr: {play_err}\nsource:\n{source}",
            index + 1
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Every directory containing `.kso` library files under `lib/` must be
/// documented in SKILL.md's `## stdlib` section so new modules cannot drift.
#[test]
fn every_stdlib_directory_is_documented_in_stdlib_section() {
    let (stdlib, err, code) = kanso(&["guide", "stdlib"]);
    assert_eq!(code, Some(0), "stderr: {err}");

    let lib_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib");
    let mut modules = Vec::new();
    collect_stdlib_modules(&lib_root, &lib_root, &mut modules);
    modules.sort();
    assert!(!modules.is_empty(), "expected modules under lib/");

    for module in modules {
        let needle = format!("std/{module}");
        assert!(
            stdlib.contains(&needle),
            "stdlib module `{needle}` (from `lib/{module}`) is missing from SKILL.md `## stdlib`"
        );
    }
}

fn extract_kanso_blocks(markdown: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut active: Option<(usize, String)> = None;
    for (idx, line) in markdown.lines().enumerate() {
        let line_no = idx + 1;
        match &mut active {
            None => {
                let trimmed = line.trim();
                if trimmed == "```kanso" || trimmed == "```kanso-play" {
                    active = Some((line_no, String::new()));
                }
            }
            Some((start, buf)) => {
                if line.trim() == "```" {
                    blocks.push((*start, std::mem::take(buf)));
                    active = None;
                } else {
                    buf.push_str(line);
                    buf.push('\n');
                }
            }
        }
    }
    assert!(active.is_none(), "unclosed ```kanso fence in SKILL.md");
    blocks
}

fn collect_stdlib_modules(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("lib dir readable")
        .map(|e| e.expect("dir entry").path())
        .collect();
    entries.sort();

    let mut has_kso = false;
    for path in &entries {
        if path.is_file() && path.extension().is_some_and(|e| e == "kso") {
            has_kso = true;
        }
    }
    if has_kso && dir != root {
        let rel = dir.strip_prefix(root).expect("under lib/").to_string_lossy().replace('\\', "/");
        out.push(rel);
    }
    for path in entries {
        if path.is_dir() {
            collect_stdlib_modules(root, &path, out);
        }
    }
}
