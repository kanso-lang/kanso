//! A write in place answers what a copy would have.
//!
//! `push`, `put` and a string joined onto itself write into the value they are
//! handed when the linearity analysis says nothing reads it again. Both
//! engines ask the same analysis, so comparing them cannot find where it is
//! wrong: `f = (n -> push xs n)` called twice answered one list both times, on
//! both. The interpreter with `KANSO_COPY_WRITES` set copies at every write,
//! and random programs have to print what it prints.
//!
//! The functions of the first test hold what they write into in a parameter.
//! The loops of the second hold it in a record, in a record in a record,
//! under a map key, or in a record under a map key, and build each lap's
//! record from the last one's fields.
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

/// `text` as an argument: in parentheses when a space stands outside every
/// bracket it already has.
fn arg(text: &str) -> String {
    let mut depth = 0;
    let bare = |c: char| {
        depth += "([{".contains(c) as i32 - ")]}".contains(c) as i32;
        c == ' ' && depth == 0
    };
    match text.contains(bare) && !text.starts_with('"') {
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

const HELD: &str = "\
fn text_at none
  \"\"

fn text_at s
  s

fn list_at none
  []

fn list_at xs
  xs

fn map_at none
  {}

fn map_at m
  m
";

/// Where a loop holds the value it grows: `None` in the map the loop carries,
/// under a key, and otherwise so many records down, in a field of the last or
/// under a key of the map there.
struct Home {
    depth: Option<usize>,
    key: Option<&'static str>,
    /// The key holds a record, and the value is in its first field.
    cell: bool,
}

/// A loop `go`, the record types and helpers it needs, and a function `start`
/// that runs it. Every name ends in the loop's number.
struct Loop {
    k: usize,
    kind: char,
    home: Home,
    /// The state carries a list that each lap adds something to.
    keeps: bool,
}

impl Loop {
    /// The records on the way down to the value, from the state in.
    fn chain(&self) -> Vec<String> {
        let names = ["state", "mid", "inner"];
        let depth = self.home.depth.unwrap_or(0);
        names[..depth].iter().map(|n| format!("{n}{}", self.k)).collect()
    }

    fn types(&self) -> String {
        let chain = self.chain();
        let mut text = String::new();
        for (at, name) in chain.iter().enumerate() {
            let held = if at + 1 == chain.len() { "out" } else { "box" };
            let kept = if at == 0 && self.keeps { "  kept\n" } else { "" };
            text += &format!("type {name}\n  {held}\n  n\n{kept}\n");
        }
        if self.home.cell {
            text += &format!("type cell{}\n  log\n  n\n\n", self.k);
        }
        text
    }

    /// The path to the record `above` levels down from `st`.
    fn record(&self, st: &str, above: usize) -> String {
        format!("{st}{}", ".box".repeat(above))
    }

    /// The field, or the map, that holds the value.
    fn field(&self, st: &str) -> String {
        match self.home.depth {
            Some(depth) => format!("{}.out", self.record(st, depth - 1)),
            None => st.to_string(),
        }
    }

    /// What the map holds under `key`, or an empty one.
    fn element(&self, st: &str, key: &str) -> String {
        let at = match self.kind {
            _ if self.home.cell => format!("cell_at{}", self.k),
            's' => "text_at".to_string(),
            'l' => "list_at".to_string(),
            _ => "map_at".to_string(),
        };
        format!("{at} {}[{key}]", self.field(st))
    }

    /// A read of the value.
    fn value(&self, st: &str) -> String {
        match self.home.key {
            Some(key) if self.home.cell => format!("({}).log", self.element(st, key)),
            Some(key) => self.element(st, key),
            None => self.field(st),
        }
    }

    /// `held` as the map keeps it.
    fn kept_as(&self, held: &str, n: &str) -> String {
        match self.home.cell {
            true => format!("cell{} {} {n}", self.k, arg(held)),
            false => held.to_string(),
        }
    }
}

impl Written {
    fn one_of(&mut self, of: &[&str]) -> String {
        of[self.below(of.len() as u64)].to_string()
    }

    /// `x` with something added to it.
    fn grown(&mut self, kind: char, x: &str) -> String {
        let how = match kind {
            's' => ["\"{X}{i};\"", "\"{X}|\"", "\"{X}{w}\"", "\"{X}\u{e9}{X}\""][self.below(4)],
            'l' => ["push X w", "push X \"{i}\""][self.below(2)],
            _ => ["put X (i % 3) w", "put X i w"][self.below(2)],
        };
        let held = if kind == 's' { x.to_string() } else { arg(x) };
        how.replace('X', &held)
    }

    fn seed(&mut self, of: &Loop) -> String {
        let value = match of.kind {
            's' => self.one_of(&["\"\"", "w", "\"lit\"", "\"{w}!\""]),
            'l' => self.one_of(&["[]", "push [] w"]),
            _ => self.one_of(&["{}", "put {} 0 w"]),
        };
        let value = of.kept_as(&value, "0");
        match of.home.key {
            Some("(i % 2)") => format!("put {{}} 1 {}", arg(&value)),
            Some(key) => format!("put {{}} {key} {}", arg(&value)),
            None => value,
        }
    }

    /// The state built whole around `held`, what its last record holds. A
    /// number beside it is read from the lap's own state, `st`, or is not.
    fn built(&mut self, of: &Loop, held: &str, st: Option<&str>, kept: &str) -> String {
        let mut made = held.to_string();
        for (at, name) in of.chain().iter().enumerate().rev() {
            let n = match st {
                Some(st) => {
                    let own = of.record(st, at);
                    let i = "i".to_string();
                    [i.clone(), format!("{own}.n"), format!("({own}.n + i)"), i][self.below(4)]
                        .clone()
                }
                None => "0".to_string(),
            };
            let kept = if at == 0 && of.keeps { format!(" {kept}") } else { String::new() };
            made = format!("{name} {} {n}{kept}", arg(&made));
        }
        made
    }

    /// The state one lap hands the next, and the lines above it.
    fn lap(&mut self, of: &Loop, helpers: &mut String) -> (String, String) {
        let mut lines = String::new();
        let mut x = of.value("st");
        if self.below(6) == 0 {
            lines += &format!("  old = {x}\n");
            x = "old".to_string();
        }
        let depth = of.home.depth.unwrap_or(0);
        let mut held = self.grown(of.kind, &x);
        if self.below(4) == 0 {
            // the helper is handed the value, and answers it grown
            let more = self.grown(of.kind, "b");
            let [w, i] = ["w", "i"].map(|p| if reads(&more, p) { p } else { "_" });
            *helpers += &format!("fn add{0} b {w} {i}\n  {more}\n\n", of.k);
            held = format!("add{} {} w i", of.k, arg(&x));
        }
        if let Some(key) = of.home.key {
            if of.home.cell {
                // the count is asked of the record taken out, of the one under
                // another key, or of neither
                let n = match self.below(4) {
                    0 => format!("(({}).n + 1)", of.element("st", key)),
                    1 => format!("(length ({}).log)", of.element("st", "1")),
                    _ => "i".to_string(),
                };
                held = of.kept_as(&held, &n);
            }
            // at times under another key, so both hold what was read
            let to = if self.below(5) == 0 { "2" } else { key };
            held = format!("put {} {to} {}", of.field("st"), arg(&held));
        }
        let kept = match (self.below(4), depth) {
            (0, 2..) => "(push st.kept st.box)".to_string(),
            (1, _) => format!("(push st.kept {})", of.field("st")),
            (2, _) => "(push st.kept i)".to_string(),
            _ => "st.kept".to_string(),
        };
        let mut next = self.built(of, &held, Some("st"), &kept);
        if depth > 1 && self.below(4) == 0 && x != "old" {
            // the helper is handed the record inside, and answers it rebuilt
            let inner = Loop {
                k: of.k,
                kind: of.kind,
                home: Home { depth: Some(1), key: None, cell: false },
                keeps: false,
            };
            let last = of.chain().pop().expect("a record");
            let more = self.grown(of.kind, "b.out");
            let body = format!("{last} {} b.n", arg(&more));
            let [w, i] = ["w", "i"].map(|p| if reads(&body, p) { p } else { "_" });
            *helpers += &format!("fn again{0} b {w} {i}\n  {body}\n\n", of.k);
            if of.home.key.is_none() && depth == 2 {
                let own = self.one_of(&["i", "st.n", "(st.n + 1)"]);
                let kept = if of.keeps { format!(" {kept}") } else { String::new() };
                next = format!("{} (again{} st.box w i) {own}{kept}", of.chain()[0], inner.k);
            } else {
                helpers.truncate(helpers.rfind("fn again").expect("just written"));
            }
        }
        if self.below(5) == 0 {
            lines += &format!("  next = {next}\n");
            next = "next".to_string();
        }
        (lines, next)
    }

    /// A lap that grows nothing. It keeps what one key holds under another, or
    /// in a list the same map holds.
    fn aside(&mut self, of: &Loop) -> Option<String> {
        of.home.key?;
        let keys = ["1", "2", "\"log\"", "(i % 2)"];
        let [from, to] = [0, 1].map(|_| keys[self.below(4)]);
        let one = of.element("st", from);
        let kept = match (of.kind, of.home.cell) {
            ('l', false) => format!("push ({}) ({one})", of.element("st", to)),
            ('l', true) => {
                let list = format!("push ({}).log ({one}).log", of.element("st", to));
                of.kept_as(&list, "i")
            }
            _ => one,
        };
        let held = format!("put {} {to} {}", of.field("st"), arg(&kept));
        Some(self.built(of, &held, Some("st"), "st.kept"))
    }

    /// The types of one loop, and its functions.
    fn looped(&mut self, k: usize) -> (String, String) {
        let depth = [None, Some(1), Some(2), Some(2), Some(2), Some(3)][self.below(6)];
        let key = match depth.is_none() || self.below(4) == 0 {
            true => Some(["(i % 2)", "1", "\"log\""][self.below(3)]),
            false => None,
        };
        let of = Loop {
            k,
            kind: ['s', 's', 'l', 'm'][self.below(4)],
            home: Home { depth, key, cell: key.is_some() && self.below(2) == 0 },
            keeps: depth.is_some() && self.below(3) == 0,
        };
        let mut helpers = String::new();
        if of.home.cell {
            let none = match of.kind {
                's' => "\"\"",
                'l' => "[]",
                _ => "{}",
            };
            helpers += &format!("fn cell_at{k} none\n  cell{k} {none} 0\n\n");
            helpers += &format!("fn cell_at{k} c\n  c\n\n");
        }
        let (lines, next) = self.lap(&of, &mut helpers);
        let mut text = format!("{helpers}fn go{k} st w i:int\n  return st if i < 1\n");
        if self.below(4) == 0 {
            text += &format!("  return go{k} st w (i - 1) if i % 3 == 0\n");
        }
        if let Some(aside) = self.aside(&of).filter(|_| self.below(3) == 0) {
            text += &format!("  return go{k} {} w (i - 1) if i % 3 == 2\n", arg(&aside));
        }
        text += &format!("{lines}  go{k} {} w (i - 1)\n\n", arg(&next));

        // a second loop from a state that is read again below it, or from the
        // record inside that state
        let asked = self.below(3) == 0;
        if asked {
            let kept = if of.keeps { " st.kept" } else { "" };
            let from = match depth {
                Some(2..) if self.below(2) == 0 => format!("(state{k} st.box 1{kept})"),
                _ => "st".to_string(),
            };
            text += &format!("fn ask{k} st w\n  more = go{k} {from} w 3\n");
            text += "  \"{more} {st}\"\n\n";
        }
        let start = self.seed(&of);
        let first = self.built(&of, &start, None, "[]");
        text += &format!("fn start{k} n:int\n  w = \"{{n}}{{n}}\"\n");
        let laps = self.below(8);
        let mut shown =
            format!("{{a}} {{length {}}} {{w}}", arg(&of.value("a").replace("(i % 2)", "1")));
        if self.below(2) == 0 {
            text += &format!("  a = go{k} {} w {laps}\n", arg(&first));
        } else {
            text += &format!("  z = {first}\n  a = go{k} z w {laps}\n");
            shown += " {z}";
            if self.below(2) == 0 {
                let from = self.one_of(&["z", "a"]);
                text += &format!("  b = go{k} {from} w {}\n", self.below(5));
                shown += " {b}";
            }
        }
        if asked {
            shown += &format!(" {{ask{k} a w}}");
        }
        (of.types(), text + &format!("  \"{shown}\"\n"))
    }
}

fn loops(seed: u64) -> String {
    let mut w = Written { state: seed.wrapping_mul(0xbf58476d1ce4e5b9), names: 0 };
    let mut types = String::new();
    let mut text = HELD.to_string();
    let mut calls = String::new();
    let mut k = 0;
    while k < 8 {
        let (records, made) = w.looped(k);
        if made.lines().any(|line| line.chars().count() > 80) {
            continue;
        }
        types += &records;
        text += &format!("\n{made}");
        calls += &format!("  print (start{k} {})\n", [7, 98765][w.below(2)]);
        k += 1;
    }
    format!("{types}{text}\npub play =\n{calls}")
}

/// Runs a file for each seed on every engine and says where one differs from
/// the interpreter that copies. The native build costs a second, so one file
/// in `native` takes it.
fn compared(name: &str, files: u64, native: u64, program: impl Fn(u64) -> String) {
    let dir = std::env::temp_dir().join(format!("kanso-{name}-{}", std::process::id()));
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
        let engines: &[&[&str]] = match seed % native {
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

fn asked_for(files: u64) -> u64 {
    std::env::var("KANSO_COPIED").ok().and_then(|n| n.parse().ok()).unwrap_or(files)
}

#[test]
fn a_write_in_place_is_a_copy_nobody_sees() {
    compared("copied", asked_for(60), 8, program);
}

#[test]
fn a_loop_over_records_answers_what_copying_answers() {
    compared("looped", asked_for(60), 1, loops);
}
