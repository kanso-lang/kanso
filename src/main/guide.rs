//! `kanso guide [topic]` — prints the language reference embedded from
//! `SKILL.md` so humans and coding agents can read it without leaving the CLI.
//!
//! Gated to native builds in `src/main.rs` so the browser's `kanso.wasm` never
//! embeds this text.

use std::process::ExitCode;

const GUIDE: &str = include_str!("../../SKILL.md");

#[cold]
#[inline(never)]
pub fn run(args: &[String]) -> ExitCode {
    let doc = strip_frontmatter(GUIDE);
    match args {
        [] => {
            print!("{doc}");
            ExitCode::SUCCESS
        }
        [arg] if matches!(arg.as_str(), "--topics" | "topics") => {
            for topic in topics(doc) {
                println!("{topic}");
            }
            ExitCode::SUCCESS
        }
        [arg] if matches!(arg.as_str(), "--help" | "-h" | "help") => {
            println!("usage: kanso guide [topic|--topics]");
            println!();
            println!("available topics: {}", topics(doc).join(", "));
            ExitCode::SUCCESS
        }
        [arg] => match section(doc, arg) {
            Some(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("kanso: unknown guide topic `{arg}`");
                eprintln!("available topics: {}", topics(doc).join(", "));
                ExitCode::from(2)
            }
        },
        _ => {
            eprintln!("kanso: `guide` takes at most one topic");
            eprintln!("available topics: {}", topics(doc).join(", "));
            ExitCode::from(2)
        }
    }
}

/// Drops leading YAML frontmatter (`---\n...\n---\n`) so terminal output starts
/// cleanly at `# kanso`.
fn strip_frontmatter(src: &str) -> &str {
    let Some(rest) = src.strip_prefix("---\n").or_else(|| src.strip_prefix("---\r\n")) else {
        return src;
    };
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        offset += line.len();
        if line.trim_end_matches(['\r', '\n']) == "---" {
            return rest[offset..].trim_start_matches(['\r', '\n']);
        }
    }
    src
}

/// Byte spans `(topic_name, start, end)` for each `## <topic>` section outside
/// fenced code blocks.
fn sections(doc: &str) -> Vec<(&str, usize, usize)> {
    let mut headings: Vec<(&str, usize)> = Vec::new();
    let mut in_fence = false;
    let mut offset = 0;
    for line in doc.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
        } else if !in_fence {
            if let Some(name) = trimmed.strip_prefix("## ") {
                headings.push((name.trim(), offset));
            }
        }
        offset += line.len();
    }
    headings
        .iter()
        .enumerate()
        .map(|(i, &(name, start))| {
            let end = headings.get(i + 1).map_or(doc.len(), |&(_, next)| next);
            (name, start, end)
        })
        .collect()
}

fn topics(doc: &str) -> Vec<&str> {
    sections(doc).into_iter().map(|(name, _, _)| name).collect()
}

fn section<'a>(doc: &'a str, wanted: &str) -> Option<&'a str> {
    let (_, start, end) =
        sections(doc).into_iter().find(|(name, _, _)| name.eq_ignore_ascii_case(wanted))?;
    Some(doc[start..end].trim_end())
}
