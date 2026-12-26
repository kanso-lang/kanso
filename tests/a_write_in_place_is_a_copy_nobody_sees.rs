//! A write in place answers what a copy would have.
//!
//! `push`, `put` and a string joined onto itself write into the value they are
//! handed when the linearity analysis says nothing reads it again. Both
//! engines ask the same analysis, so comparing them cannot find where it is
//! wrong: `f = (n -> push xs n)` called twice answered one list both times, on
//! both. The interpreter with `KANSO_COPY_WRITES` set copies at every write,
//! and random programs have to print what it prints.
//!
//! `KANSO_COPIED=5000` runs that many files; eight functions stand in each.

use std::process::Command;

const HELPERS: &str = "\
fn add_l xs i
  push xs i

fn add_m m i
  put m i 7

fn both xs i
  \"{push xs i}{push xs (i + 1)}\"

fn grow_l xs 0
  xs

fn grow_l xs i
  grow_l (push xs i) (i - 1)

fn grow_m m 0
  m

fn grow_m m i
  grow_m (put m i i) (i - 1)

fn grow_s s 0
  s

fn grow_s s i
  grow_s \"{s}{i}\" (i - 1)

fn said_l xs i
  print \"l {i}\"
  push xs i

fn said_m m i
  print \"m {i}\"
  put m i 7

fn told_l xs 0
  xs

fn told_l xs i
  print \"at {i}\"
  told_l (push xs i) (i - 1)

fn told_m m 0
  m

fn told_m m i
  print \"at {i}\"
  told_m (put m i i) (i - 1)

fn twice f
  a = f 1
  b = f 2
  \"{a}{b}\"

fn twos_l got _ _ 0
  got

fn twos_l _ a xs i
  twos_l (push xs i) a a (i - 1)

fn twos_m got _ _ 0
  got

fn twos_m _ a m i
  twos_m (put m i 8) a a (i - 1)
";

struct Written {
    state: u64,
    names: usize,
}

/// A name in scope: what it holds, and whether calling it with a number is
/// what answers that.
#[derive(Clone)]
struct Name {
    text: String,
    kind: char,
    called: bool,
}

impl Written {
    fn below(&mut self, n: u64) -> usize {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.state >> 33) % n) as usize
    }

    fn fresh(&mut self, stem: char) -> String {
        self.names += 1;
        format!("{stem}{}", self.names)
    }

    fn kind(&mut self) -> char {
        ['l', 'm', 's'][self.below(3)]
    }

    fn number(&mut self, scope: &[Name]) -> String {
        let held: Vec<&Name> = scope.iter().filter(|n| n.kind == 'i').collect();
        match !held.is_empty() && self.below(5) < 3 {
            true => held[self.below(held.len() as u64)].text.clone(),
            false => (1 + self.below(4)).to_string(),
        }
    }

    fn named(&mut self, scope: &[Name], kind: char, called: bool) -> Option<String> {
        let held: Vec<&Name> =
            scope.iter().filter(|n| n.kind == kind && n.called == called).collect();
        match held.is_empty() {
            true => None,
            false => Some(held[self.below(held.len() as u64)].text.clone()),
        }
    }

    fn value(&mut self, scope: &[Name], kind: char, depth: usize) -> String {
        let which = self.below(16);
        if depth == 0 || which < 2 {
            if let Some(name) = self.named(scope, kind, false) {
                return name;
            }
            return match kind {
                'l' => "push [] 0".to_string(),
                'm' => "put {} 0 0".to_string(),
                _ => format!("\"s{{{}}}\"", self.number(scope)),
            };
        }
        if which < 5 {
            if let Some(name) = self.named(scope, kind, true) {
                return format!("{name} {}", self.number(scope));
            }
        }
        if which == 5 {
            let on = self.number(scope);
            let a = self.value(scope, kind, depth - 1);
            let b = self.value(scope, kind, depth - 1);
            return format!("if ({on} > 2) {} {}", arg(&a), arg(&b));
        }
        if which == 6 && kind == 's' {
            let xs = self.value(scope, 'l', depth - 1);
            return format!("both {} {}", arg(&xs), self.number(scope));
        }
        if which < 9 && kind == 's' {
            let made = self.kind();
            return format!("twice {}", self.lambda(scope, made));
        }
        let onto = self.value(scope, kind, depth - 1);
        let n = self.number(scope);
        // A value bound from a call may be worked out late, and `twos` hands
        // it to two parameters, which then hold one lazy cell.
        if which == 9 && kind != 's' {
            let first = self.value(scope, kind, depth - 1);
            let none = if kind == 'l' { "[]" } else { "{}" };
            return format!("twos_{kind} {none} {} {} {n}", arg(&first), arg(&onto));
        }
        match (kind, which < 12) {
            ('l' | 'm', true) => {
                format!(
                    "{}_{kind} {} {n}",
                    ["add", "grow", "said", "told"][self.below(4)],
                    arg(&onto)
                )
            }
            ('l', false) => format!("push {} {n}", arg(&onto)),
            ('m', false) => format!("put {} {n} {}", arg(&onto), self.number(scope)),
            (_, true) => format!("grow_s {} {n}", arg(&onto)),
            _ => {
                let other = self.kind();
                let more = self.value(scope, other, depth - 1);
                match onto.contains('"') || more.contains('"') {
                    true => onto,
                    false => format!("\"{{{onto}}}{{{more}}}\""),
                }
            }
        }
    }

    fn lambda(&mut self, scope: &[Name], kind: char) -> String {
        let param = self.fresh('p');
        let mut inside = scope.to_vec();
        inside.push(Name { text: param.clone(), kind: 'i', called: false });
        let body = self.value(&inside, kind, 2);
        let shown = if reads(&body, &param) { &param } else { "_" };
        format!("({shown} -> {body})")
    }

    fn function(&mut self, name: &str) -> (String, Vec<char>) {
        self.names = 0;
        let mut scope: Vec<Name> = (0..1 + self.below(2))
            .map(|j| Name { text: format!("x{j}"), kind: self.kind(), called: false })
            .collect();
        let kinds = scope.iter().map(|n| n.kind).collect();
        scope.push(Name { text: "i".to_string(), kind: 'i', called: false });
        let params: Vec<&str> = scope.iter().map(|n| n.text.as_str()).collect();
        let mut text = format!("fn {name} {}\n", params.join(" "));
        let mut read = String::new();
        for _ in 0..2 + self.below(3) {
            if self.below(4) == 0 {
                text += "  print \"line\"\n";
            }
            let kind = self.kind();
            let called = self.below(5) < 2;
            let made = match called {
                true => self.lambda(&scope, kind),
                false => self.value(&scope, kind, 2),
            };
            if made.len() > 68 {
                continue;
            }
            let bound = self.fresh('v');
            text += &format!("  {bound} = {made}\n");
            read += &format!(" {made}");
            scope.push(Name { text: bound, kind, called });
        }
        // Showing a name reads it, and a value read again is copied. So most
        // are shown only where nothing else reads them.
        let mut shown = Vec::new();
        for n in &scope {
            if reads(&read, &n.text) && self.below(4) < 3 {
                continue;
            }
            shown.push(match n.called {
                true => format!("{{{0} 1}}{{{0} 2}}", n.text),
                false => format!("{{{}}}", n.text),
            });
        }
        (text + &format!("  \"{}\"\n", shown.join(" ")), kinds)
    }
}

fn reads(text: &str, name: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|word| word == name)
}

fn arg(text: &str) -> String {
    match text.contains(' ') && !text.starts_with('"') {
        true => format!("({text})"),
        false => text.to_string(),
    }
}

fn program(seed: u64) -> String {
    let mut w = Written { state: seed.wrapping_mul(0x9e3779b97f4a7c15), names: 0 };
    let mut text = HELPERS.to_string();
    let mut calls = String::new();
    for f in 0..8 {
        let name = format!("made{f}");
        let (function, kinds) = w.function(&name);
        text += &format!("\n{function}");
        for i in [1, 3] {
            let given: Vec<&str> = kinds
                .iter()
                .map(|k| match k {
                    'l' => "(push [] 5)",
                    'm' => "(put {} 5 5)",
                    _ => "\"q\"",
                })
                .collect();
            calls += &format!("  print ({name} {} {i})\n", given.join(" "));
        }
    }
    format!("{text}\npub play =\n{calls}")
}

#[test]
fn a_write_in_place_is_a_copy_nobody_sees() {
    let files = std::env::var("KANSO_COPIED").ok().and_then(|n| n.parse().ok()).unwrap_or(60);
    let dir = std::env::temp_dir().join(format!("kanso-copied-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    let entry = dir.join("run.kso");
    std::fs::write(&entry, "import \"./made\"\n\nmade/play\nmade/play\n").expect("writes");
    let mut wrong = Vec::new();
    for seed in 1..=files {
        let text = program(seed);
        std::fs::write(dir.join("made.kso"), &text).expect("writes");
        let run = |engine: &[&str], copies: bool| {
            let mut kanso = Command::new(env!("CARGO_BIN_EXE_kanso"));
            kanso.arg("run").arg(&entry).args(engine);
            if copies {
                kanso.env("KANSO_COPY_WRITES", "1");
            }
            let out = kanso.output().expect("kanso runs");
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(out.status.success(), "seed {seed} did not run:\n{said}\n{text}");
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let copied = run(&["--interp"], true);
        // The native build costs a second, so one file in eight takes it.
        let engines: &[&[&str]] = match seed % 8 {
            0 => &[&["--interp"], &[]],
            _ => &[&["--interp"]],
        };
        for engine in engines {
            let ran = run(engine, false);
            if let Some((a, b)) = copied.lines().zip(ran.lines()).find(|(a, b)| a != b) {
                wrong.push(format!("seed {seed} {engine:?}: `{b}` where a copy gives `{a}`"));
            }
        }
    }
    std::fs::remove_dir_all(&dir).expect("removed");
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
