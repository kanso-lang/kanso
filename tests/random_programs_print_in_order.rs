//! Programs written at random print what they should, in the order they should.
//!
//! The engines run what the order pass wrote, so comparing them shows nothing
//! about a line the pass lost, moved or ran twice. This writes programs whose
//! functions call each other, print, return early, branch, walk lists and hand
//! functions to one another by every means the grammar here has, and works out
//! what each prints with an evaluator of its own that runs lines from the top.
//!
//! `KANSO_PROGRAMS=20000` tries more of them and `KANSO_SEED` starts elsewhere.

use std::collections::BTreeSet;
use std::process::Command;
use std::rc::Rc;

/// xorshift64*, seeded, so a failure names a program that can be written again.
struct Rng(u64);

impl Rng {
    fn of(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % n
    }

    fn digit(&mut self) -> i64 {
        self.below(10) as i64
    }
}

/// An expression that answers a number.
enum Num {
    Lit(i64),
    Var(String),
    Add(Box<Num>, Box<Num>),
    Say(Box<Num>),
    /// One of the program's own functions, handed a number and a function.
    Run(usize, Box<Num>, Box<Fun>),
    /// A name that holds a function.
    Held(String, Box<Num>),
    Loop(i64, Box<Fun>),
    /// Two functions that call each other, printing in one of them.
    Down(i64, Box<Fun>),
    Look(char, Box<Fun>, Box<Num>),
    Digits(Box<Num>, Box<Num>),
    Picked(Box<Num>, Box<Fun>, Box<Num>),
    Found(Box<Num>, Box<Num>),
    Later(Box<Num>),
    Both(Box<Num>, Box<Num>),
    Kept(Box<Num>),
    If(Box<Num>, i64, Box<Num>, Box<Num>),
}

/// An expression that answers a function of one number.
#[derive(Clone)]
enum Fun {
    Say,
    Quiet,
    Var(String),
    Part(usize, Rc<Fun>),
    Lambda(String, Rc<Num>),
    Pick(Rc<Num>, Rc<Fun>),
    Twice(Rc<Fun>),
    /// A constant that holds a function.
    Const(usize),
    /// What one of the program's functions that answers a function answers.
    Made(usize, Rc<Num>, Rc<Fun>),
}

enum Line {
    Print(usize, Num),
    Let(String, Num),
    Hold(String, Fun, bool),
    Drop(Num),
    Each(Vec<i64>, String, Num, usize),
    EachHeld(Vec<Fun>, String, Num, usize),
    EachLines(Vec<i64>, String, Vec<Line>),
    If(Num, i64, Vec<Line>, Vec<Line>),
    Return(Num, Num, i64),
}

/// The functions around the ones a program is made of, and what each one of
/// them needs from the top of the file.
const AROUND: [(&str, &str, &str); 15] = [
    ("say", "", "fn say n\n  print \"say {n}\" >> n * 2\n"),
    ("quiet", "", "fn quiet n\n  n + 1\n"),
    ("held", "type held\n  run\n", ""),
    ("kept", "", "kept = held say\n"),
    ("table", "", "table = { \"a\":say \"b\":quiet }\n"),
    ("look", "", "fn look none f n\n  f n\n\nfn look f _ n\n  f n\n"),
    ("loop", "", "fn loop 0 _\n  7\n\nfn loop n f\n  f n >> loop (n - 1) f\n"),
    (
        "down",
        "",
        "fn down 0 f\n  f 0\n\nfn down n f\n  print \"down {n}\" >> up n f\n\nfn up n f\n  f n >> \
         down (n - 1) f\n",
    ),
    ("digits", "", "fn digits t\n  length t\n"),
    (
        "pick",
        "",
        "fn pick 1 _\n  say\n\nfn pick n f\n  return quiet if n > 4\n  print \"pick {n}\" >> f\n",
    ),
    (
        "sought",
        "",
        "fn sought n\n  p = print \"seek {n}\"\n  return p >> lost n if n > 3\n  p >> n\n",
    ),
    (
        "answered",
        "type lost\n  n\n",
        "fn answered (lost n) m\n  print \"lost {n}\" >> m\n\nfn answered n m\n  n + m\n",
    ),
    (
        "later",
        "",
        "fn later work\n  p = print \"later\"\n  n = p >> work ()\n  print \"done\" >> n\n",
    ),
    (
        "both",
        "type pair\n  a\n  b\n",
        "fn both a b\n  x = a ()\n  y = x >> b ()\n  pair x y\n\nfn less (pair a b)\n  a - b\n",
    ),
    ("twice", "", "fn twice f\n  (n -> f (f n))\n"),
];

/// The names in reach, and whether each holds a function.
type Names = Vec<(String, bool)>;

struct Writer {
    rng: Rng,
    names: usize,
    tags: usize,
    /// How many constants there are to name.
    constants: usize,
    /// Whether the body being written answers a number, as a `return` does.
    counts: bool,
}

impl Writer {
    fn fresh(&mut self, stem: &str) -> String {
        self.names += 1;
        format!("{stem}{}", self.names)
    }

    fn tag(&mut self) -> usize {
        self.tags += 1;
        self.tags
    }

    fn named(&mut self, env: &Names, function: bool) -> Option<String> {
        let of: Vec<&String> = env.iter().filter(|(_, f)| *f == function).map(|(n, _)| n).collect();
        (!of.is_empty()).then(|| of[self.rng.below(of.len())].clone())
    }

    /// A number that prints nothing on the way to being worked out.
    fn still(&mut self, env: &Names) -> Num {
        match (self.rng.below(3), self.named(env, false)) {
            (0, _) | (_, None) => Num::Lit(self.rng.digit()),
            (1, Some(name)) => Num::Var(name),
            (_, Some(name)) => {
                Num::Add(Box::new(Num::Var(name)), Box::new(Num::Lit(self.rng.digit())))
            }
        }
    }

    /// A number, from the functions written before the `reach`th.
    fn num(&mut self, env: &Names, deep: usize, reach: usize) -> Num {
        if deep == 0 {
            return self.still(env);
        }
        macro_rules! num {
            () => {
                Box::new(self.num(env, deep - 1, reach))
            };
        }
        macro_rules! fun {
            () => {
                Box::new(self.fun(env, deep - 1, reach))
            };
        }
        match self.rng.below(19) {
            0 | 1 => self.still(env),
            2 | 3 => Num::Add(num!(), Box::new(self.still(env))),
            4..=6 if reach > 0 => {
                Num::Run(self.rng.below(reach), num!(), Box::new(self.fun(env, 0, reach)))
            }
            7 | 8 => match self.named(env, true) {
                Some(name) => Num::Held(name, num!()),
                None => Num::Say(num!()),
            },
            9 => Num::Loop(self.rng.below(4) as i64, fun!()),
            10 => Num::Look(
                ['a', 'b', 'c'][self.rng.below(3)],
                Box::new(self.fun(env, 0, reach)),
                num!(),
            ),
            11 => Num::Digits(num!(), Box::new(self.still(env))),
            12 => Num::Picked(num!(), Box::new(self.fun(env, 0, reach)), Box::new(self.still(env))),
            13 => Num::Found(num!(), Box::new(self.still(env))),
            14 => Num::Later(num!()),
            15 => Num::Both(num!(), num!()),
            16 => Num::Kept(num!()),
            18 => Num::Down(self.rng.below(4) as i64, fun!()),
            17 => Num::If(num!(), self.rng.digit(), num!(), num!()),
            _ => Num::Say(num!()),
        }
    }

    fn fun(&mut self, env: &Names, deep: usize, reach: usize) -> Fun {
        let at = self.rng.below(10);
        match at {
            0 => return Fun::Quiet,
            1 => return self.named(env, true).map_or(Fun::Say, Fun::Var),
            7 if self.constants > 0 => return Fun::Const(self.rng.below(self.constants)),
            _ if at == 2 || deep == 0 => return Fun::Say,
            _ => {}
        }
        match at {
            3 if reach > 0 => {
                Fun::Part(self.rng.below(reach), Rc::new(self.fun(env, deep - 1, reach)))
            }
            8 | 9 if reach > 0 => Fun::Made(
                self.rng.below(reach),
                Rc::new(self.num(env, deep - 1, reach)),
                Rc::new(self.fun(env, deep - 1, reach)),
            ),
            4 => Fun::Pick(Rc::new(self.still(env)), Rc::new(self.fun(env, deep - 1, reach))),
            5 => Fun::Twice(Rc::new(self.fun(env, deep - 1, reach))),
            _ => self.lambda(env, deep, reach),
        }
    }

    fn lambda(&mut self, env: &Names, deep: usize, reach: usize) -> Fun {
        let name = self.fresh("p");
        let within = with(env, &name, false);
        let body = self.num(&within, deep - 1, reach);
        Fun::Lambda(name.clone(), Rc::new(Num::Add(Box::new(Num::Var(name)), Box::new(body))))
    }

    fn numbers(&mut self) -> Vec<i64> {
        (0..self.rng.below(4)).map(|_| self.rng.digit()).collect()
    }

    fn lines(&mut self, env: &mut Names, deep: usize, reach: usize, n: usize) -> Vec<Line> {
        let mut out = Vec::new();
        for _ in 0..n {
            let line = match self.rng.below(14) {
                0 => Line::Print(self.tag(), self.still(env)),
                1 | 2 => {
                    let value = self.num(env, 2, reach);
                    let name = self.fresh("v");
                    env.push((name.clone(), false));
                    Line::Let(name, value)
                }
                3 => {
                    let value = self.still(env);
                    let name = self.fresh("v");
                    env.push((name.clone(), false));
                    Line::Let(name, value)
                }
                4 | 5 => {
                    let value = self.fun(env, 1, reach);
                    let name = self.fresh("h");
                    let boxed = self.rng.below(2) == 0;
                    let read = if boxed { format!("{name}.run") } else { name.clone() };
                    env.push((read, true));
                    Line::Hold(name, value, boxed)
                }
                6 | 7 if deep > 0 => {
                    let asked = match self.rng.below(2) {
                        0 => self.still(env),
                        _ => self.num(env, 1, reach),
                    };
                    let least = self.rng.digit();
                    let then = self.under(env, deep, reach);
                    let other = match self.rng.below(2) {
                        0 => Vec::new(),
                        _ => self.under(env, deep, reach),
                    };
                    Line::If(asked, least, then, other)
                }
                8 => {
                    let name = self.fresh("p");
                    let body = self.num(&with(env, &name, false), 1, reach);
                    Line::Each(self.numbers(), name, body, self.tag())
                }
                9 => {
                    let mut held = vec![self.fun(env, 1, reach)];
                    for _ in 0..self.rng.below(3) {
                        held.push(self.lambda(env, 1, reach));
                    }
                    let name = self.fresh("h");
                    let body = self.num(&with(env, &name, true), 1, reach);
                    Line::EachHeld(held, name, body, self.tag())
                }
                10 if deep > 0 => {
                    let name = self.fresh("p");
                    let mut body = vec![Line::Print(self.tag(), Num::Var(name.clone()))];
                    body.extend(self.under(&with(env, &name, false), deep, reach));
                    Line::EachLines(self.numbers(), name, body)
                }
                11 | 12 if deep == 2 && self.counts => {
                    let early = self.num(env, 1, reach);
                    Line::Return(early, self.still(env), self.rng.digit())
                }
                // a line that can print nothing is refused as one nobody reads
                _ => match self.num(env, 2, reach) {
                    n if n.speaks() => Line::Drop(n),
                    n => Line::Print(self.tag(), n),
                },
            };
            out.push(line);
        }
        out
    }

    fn under(&mut self, env: &Names, deep: usize, reach: usize) -> Vec<Line> {
        let n = 1 + self.rng.below(2);
        let mut out = self.lines(&mut env.clone(), deep - 1, reach, n);
        out.push(Line::Print(self.tag(), Num::Lit(0)));
        out
    }
}

fn with(env: &Names, name: &str, function: bool) -> Names {
    let mut env = env.clone();
    env.push((name.to_string(), function));
    env
}

fn atom(text: String) -> String {
    match text.contains([' ', '&']) && !(text.starts_with('(') && text.ends_with(')')) {
        false if !text.starts_with('(') || closes_last(&text) => text,
        _ => format!("({text})"),
    }
}

/// Whether the parenthesis that opens a text is the one that ends it.
fn closes_last(text: &str) -> bool {
    let mut deep = 0;
    let first = text.char_indices().find(|(_, c)| {
        deep += (*c == '(') as i64 - (*c == ')') as i64;
        deep == 0
    });
    first.is_some_and(|(at, _)| at + 1 == text.len())
}

impl Num {
    /// Whether some call written here prints, whatever functions it is handed.
    fn speaks(&self) -> bool {
        match self {
            Num::Say(_)
            | Num::Found(..)
            | Num::Later(_)
            | Num::Kept(_)
            | Num::Picked(..)
            | Num::Down(..) => true,
            Num::Lit(_) | Num::Var(_) | Num::Loop(..) | Num::Both(..) => false,
            Num::Add(a, b) | Num::Digits(a, b) => a.speaks() || b.speaks(),
            Num::Run(_, n, _) | Num::Held(_, n) | Num::Look(_, _, n) => n.speaks(),
            Num::If(n, _, a, b) => n.speaks() || a.speaks() || b.speaks(),
        }
    }

    fn atom(&self) -> String {
        atom(self.text())
    }

    fn text(&self) -> String {
        match self {
            Num::Lit(n) => n.to_string(),
            Num::Var(name) => name.clone(),
            Num::Add(a, b) => match **b {
                Num::Add(..) => format!("{} + ({})", a.text(), b.text()),
                _ => format!("{} + {}", a.text(), b.text()),
            },
            Num::Say(n) => format!("say {}", n.atom()),
            Num::Run(f, n, g) => format!("f{f} {} {}", n.atom(), g.atom()),
            Num::Held(name, n) => format!("{name} {}", n.atom()),
            Num::Down(n, f) => format!("down {n} {}", f.atom()),
            Num::Loop(n, f) => format!("loop {n} {}", f.atom()),
            Num::Look(key, f, n) => format!("look table[\"{key}\"] {} {}", f.atom(), n.atom()),
            Num::Digits(a, b) => format!("digits \"{{{}}}{{{}}}\"", a.text(), b.text()),
            Num::Picked(n, f, m) => format!("(pick {} {}) {}", n.atom(), f.atom(), m.atom()),
            Num::Found(n, m) => format!("answered (sought {}) {}", n.atom(), m.atom()),
            Num::Later(n) => format!("later (() -> {})", n.text()),
            Num::Both(a, b) => format!("less (both (() -> {}) (() -> {}))", a.text(), b.text()),
            Num::Kept(n) => format!("kept.run {}", n.atom()),
            Num::If(n, least, a, b) => {
                format!("if ({} < {least}) {} {}", n.text(), a.atom(), b.atom())
            }
        }
    }
}

impl Fun {
    fn atom(&self) -> String {
        atom(self.text())
    }

    fn text(&self) -> String {
        match self {
            Fun::Say => "say".to_string(),
            Fun::Quiet => "quiet".to_string(),
            Fun::Var(name) => name.clone(),
            Fun::Part(f, held) => format!("&back{f} {}", held.atom()),
            Fun::Lambda(name, body) => {
                let body = body.text();
                format!("({} -> {body})", read(name, &body))
            }
            Fun::Pick(n, f) => format!("pick {} {}", n.atom(), f.atom()),
            Fun::Twice(f) => format!("twice {}", f.atom()),
            Fun::Const(at) => format!("k{at}"),
            Fun::Made(at, n, f) => format!("m{at} {} {}", n.atom(), f.atom()),
        }
    }
}

fn mentions(text: &str, name: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| word == name)
}

/// A name as its binder writes it: `_` where nothing reads it.
fn read<'a>(name: &'a str, text: &str) -> &'a str {
    match mentions(text, name) {
        true => name,
        false => "_",
    }
}

/// The lines with each binding nobody reads printed or left out: kanso refuses
/// one, and it is not what this is asking about.
fn tidy(lines: Vec<Line>, after: &str) -> Vec<Line> {
    let mut later = format!("{after}\n");
    let mut out = Vec::new();
    for line in lines.into_iter().rev() {
        let line = match line {
            Line::Let(name, value) if !mentions(&later, &name) => Line::Print(900, value),
            Line::Hold(name, ..) if !mentions(&later, &name) => continue,
            Line::EachLines(over, name, body) => Line::EachLines(over, name, tidy(body, "")),
            Line::If(n, least, then, other) => Line::If(n, least, tidy(then, ""), tidy(other, "")),
            line => line,
        };
        write(&line, 0, &mut later);
        out.push(line);
    }
    out.reverse();
    out
}

fn write_lines(
    lines: &[Line],
    last: Option<&str>,
    deep: usize,
    seq: &mut usize,
    mut prev: Option<String>,
    out: &mut String,
) {
    let list = |items: Vec<String>| items.join(" ");
    let numbers = |ns: &[i64]| list(ns.iter().map(i64::to_string).collect());
    let pad = "  ".repeat(deep);
    let prefix = |expr: String, p: &Option<String>| match p {
        Some(name) => format!("{name} >> {expr}"),
        None => expr,
    };
    let last_idx = lines.len().saturating_sub(1);
    for (idx, line) in lines.iter().enumerate() {
        let more = idx < last_idx || last.is_some();
        match line {
            Line::Print(tag, n) => {
                let expr = prefix(format!("print \"{tag} {{{}}}\"", n.text()), &prev);
                if more {
                    *seq += 1;
                    let s = format!("s{}", *seq);
                    out.push_str(&format!("{pad}{s} = {expr}\n"));
                    prev = Some(s);
                } else {
                    out.push_str(&format!("{pad}{expr}\n"));
                    prev = None;
                }
            }
            Line::Let(name, n) => {
                let expr = prefix(n.text(), &prev);
                out.push_str(&format!("{pad}{name} = {expr}\n"));
                prev = Some(name.clone());
            }
            Line::Hold(name, f, true) => {
                let expr = prefix(format!("held {}", f.atom()), &prev);
                out.push_str(&format!("{pad}{name} = {expr}\n"));
                prev = Some(name.clone());
            }
            Line::Hold(name, f, false) => {
                let expr = prefix(f.text(), &prev);
                out.push_str(&format!("{pad}{name} = {expr}\n"));
                prev = Some(name.clone());
            }
            Line::Drop(n) => {
                let expr = prefix(n.text(), &prev);
                if more {
                    *seq += 1;
                    let s = format!("s{}", *seq);
                    out.push_str(&format!("{pad}{s} = {expr}\n"));
                    prev = Some(s);
                } else {
                    out.push_str(&format!("{pad}_ = {expr}\n"));
                    prev = None;
                }
            }
            Line::Each(over, name, n, tag) => {
                let body = n.text();
                let over = numbers(over);
                let expr = prefix(
                    format!("list/each [{over}] ({name} -> print \"{tag} {{{name}}} {{{body}}}\")"),
                    &prev,
                );
                if more {
                    *seq += 1;
                    let s = format!("s{}", *seq);
                    out.push_str(&format!("{pad}{s} = {expr}\n"));
                    prev = Some(s);
                } else {
                    out.push_str(&format!("{pad}{expr}\n"));
                    prev = None;
                }
            }
            Line::EachHeld(over, name, n, tag) => {
                let held = |(at, f): (usize, &Fun)| match f {
                    Fun::Say | Fun::Quiet if at == 0 && over.len() > 1 => {
                        format!("&{}", f.text())
                    }
                    f => f.atom(),
                };
                let over = list(over.iter().enumerate().map(held).collect());
                let body = n.text();
                let name = read(name, &body);
                let expr = prefix(
                    format!("list/each [{over}] ({name} -> print \"{tag} {{{body}}}\")"),
                    &prev,
                );
                if more {
                    *seq += 1;
                    let s = format!("s{}", *seq);
                    out.push_str(&format!("{pad}{s} = {expr}\n"));
                    prev = Some(s);
                } else {
                    out.push_str(&format!("{pad}{expr}\n"));
                    prev = None;
                }
            }
            Line::EachLines(over, name, body) => {
                let head = prefix(format!("list/each [{}] ({name} ->", numbers(over)), &prev);
                if more {
                    *seq += 1;
                    let s = format!("s{}", *seq);
                    out.push_str(&format!("{pad}{s} = {head}\n"));
                    write_lines(body, None, deep + 1, seq, None, out);
                    out.push_str(&format!("{pad})\n"));
                    prev = Some(s);
                } else {
                    out.push_str(&format!("{pad}{head}\n"));
                    write_lines(body, None, deep + 1, seq, None, out);
                    out.push_str(&format!("{pad})\n"));
                    prev = None;
                }
            }
            Line::If(n, least, then, other) => {
                let cond = prefix(format!("{} < {least}", n.text()), &prev);
                if more {
                    *seq += 1;
                    let f = format!("i{}", *seq);
                    let s = format!("s{}", *seq);
                    out.push_str(&format!("{pad}{f} = (() ->\n"));
                    out.push_str(&format!("{pad}  if ({cond})\n"));
                    write_lines(then, None, deep + 2, seq, None, out);
                    if !other.is_empty() {
                        out.push_str(&format!("{pad}  else\n"));
                        write_lines(other, None, deep + 2, seq, None, out);
                    }
                    out.push_str(&format!("{pad})\n"));
                    out.push_str(&format!("{pad}{s} = {f} ()\n"));
                    prev = Some(s);
                } else {
                    out.push_str(&format!("{pad}if ({cond})\n"));
                    write_lines(then, None, deep + 1, seq, None, out);
                    if !other.is_empty() {
                        out.push_str(&format!("{pad}else\n"));
                        write_lines(other, None, deep + 1, seq, None, out);
                    }
                    prev = None;
                }
            }
            Line::Return(early, n, least) => {
                let expr = prefix(early.text(), &prev);
                let early = match early {
                    Num::If(..) => format!("({expr})"),
                    _ => expr,
                };
                out.push_str(&format!("{pad}return {early} if {} < {least}\n", n.text()));
            }
        }
    }
    if let Some(last) = last {
        out.push_str(&format!("{pad}{}\n", prefix(last.to_string(), &prev)));
    }
}

fn write(line: &Line, deep: usize, out: &mut String) {
    let mut seq = 0;
    write_lines(std::slice::from_ref(line), None, deep, &mut seq, None, out);
}

/// Why a body stops above its last line.
enum Halt {
    Returned(i64),
    /// The program runs longer than anybody wants to wait for.
    Long,
}

#[derive(Clone)]
enum Value {
    Num(i64),
    Fun(Rc<Closure>),
}

enum Closure {
    Say,
    Quiet,
    Part(usize, Value),
    Lambda(String, Rc<Num>, Scope),
    Twice(Value),
}

type Scope = Vec<(String, Value)>;

struct Program {
    constants: Vec<Fun>,
    fns: Vec<(Vec<Line>, Num)>,
    makers: Vec<(Vec<Line>, Fun)>,
    main: Vec<Line>,
}

struct Reader<'a> {
    program: &'a Program,
    said: String,
    steps: usize,
}

impl Reader<'_> {
    fn say(&mut self, line: String) {
        self.said.push_str(&line);
        self.said.push('\n');
    }

    fn found(&self, name: &str, env: &Scope) -> Value {
        env.iter().rev().find(|(n, _)| n == name).expect("a name in reach").1.clone()
    }

    fn num(&mut self, n: &Num, env: &Scope) -> Result<i64, Halt> {
        self.steps += 1;
        if self.steps > 20_000 {
            return Err(Halt::Long);
        }
        Ok(match n {
            Num::Lit(n) => *n,
            Num::Var(name) => match self.found(name, env) {
                Value::Num(n) => n,
                Value::Fun(_) => unreachable!("{name} holds a number"),
            },
            Num::Add(a, b) => {
                let a = self.num(a, env)?;
                a.checked_add(self.num(b, env)?).ok_or(Halt::Long)?
            }
            Num::Say(n) => {
                let n = self.num(n, env)?;
                self.call(&Value::Fun(Rc::new(Closure::Say)), n)?
            }
            Num::Run(f, n, g) => {
                let n = self.num(n, env)?;
                let g = self.fun(g, env)?;
                self.run(*f, n, g)?
            }
            Num::Held(name, n) => {
                let n = self.num(n, env)?;
                self.call(&self.found(name, env), n)?
            }
            Num::Loop(n, f) => {
                let f = self.fun(f, env)?;
                for n in (1..=*n).rev() {
                    self.call(&f, n)?;
                }
                7
            }
            Num::Down(n, f) => {
                let f = self.fun(f, env)?;
                for n in (1..=*n).rev() {
                    self.say(format!("down {n}"));
                    self.call(&f, n)?;
                }
                self.call(&f, 0)?
            }
            Num::Look(key, f, n) => {
                let f = self.fun(f, env)?;
                let n = self.num(n, env)?;
                match key {
                    'a' => self.call(&Value::Fun(Rc::new(Closure::Say)), n)?,
                    'b' => n + 1,
                    _ => self.call(&f, n)?,
                }
            }
            Num::Digits(a, b) => {
                let a = self.num(a, env)?;
                format!("{a}{}", self.num(b, env)?).len() as i64
            }
            Num::Picked(n, f, m) => {
                let n = self.num(n, env)?;
                let f = self.fun(f, env)?;
                let f = self.pick(n, f);
                let m = self.num(m, env)?;
                self.call(&f, m)?
            }
            Num::Found(n, m) => {
                let n = self.num(n, env)?;
                self.say(format!("seek {n}"));
                let m = self.num(m, env)?;
                if n > 3 {
                    self.say(format!("lost {n}"));
                    return Ok(m);
                }
                n.checked_add(m).ok_or(Halt::Long)?
            }
            Num::Later(n) => {
                self.say("later".to_string());
                let n = self.num(n, env)?;
                self.say("done".to_string());
                n
            }
            Num::Both(a, b) => {
                let a = self.num(a, env)?;
                a.checked_sub(self.num(b, env)?).ok_or(Halt::Long)?
            }
            Num::Kept(n) => {
                let n = self.num(n, env)?;
                self.call(&Value::Fun(Rc::new(Closure::Say)), n)?
            }
            Num::If(n, least, a, b) => match self.num(n, env)? < *least {
                true => self.num(a, env)?,
                false => self.num(b, env)?,
            },
        })
    }

    fn fun(&mut self, f: &Fun, env: &Scope) -> Result<Value, Halt> {
        Ok(Value::Fun(Rc::new(match f {
            Fun::Say => Closure::Say,
            Fun::Quiet => Closure::Quiet,
            Fun::Var(name) => return Ok(self.found(name, env)),
            Fun::Part(at, held) => Closure::Part(*at, self.fun(held, env)?),
            Fun::Lambda(name, body) => Closure::Lambda(name.clone(), body.clone(), env.clone()),
            Fun::Pick(n, f) => {
                let n = self.num(n, env)?;
                let f = self.fun(f, env)?;
                return Ok(self.pick(n, f));
            }
            Fun::Twice(f) => Closure::Twice(self.fun(f, env)?),
            Fun::Const(at) => return self.fun(&self.program.constants[*at], &Vec::new()),
            Fun::Made(at, n, g) => {
                let n = self.num(n, env)?;
                let g = self.fun(g, env)?;
                let (lines, last) = &self.program.makers[*at];
                let mut env = vec![("n".to_string(), Value::Num(n)), ("g".to_string(), g)];
                self.lines(lines, &mut env)?;
                return self.fun(last, &env);
            }
        })))
    }

    fn pick(&mut self, n: i64, f: Value) -> Value {
        match n {
            1 => Value::Fun(Rc::new(Closure::Say)),
            n if n > 4 => Value::Fun(Rc::new(Closure::Quiet)),
            n => {
                self.say(format!("pick {n}"));
                f
            }
        }
    }

    fn call(&mut self, f: &Value, n: i64) -> Result<i64, Halt> {
        let Value::Fun(f) = f else { unreachable!("a number is not called") };
        match &**f {
            Closure::Say => {
                self.say(format!("say {n}"));
                n.checked_mul(2).ok_or(Halt::Long)
            }
            Closure::Quiet => Ok(n + 1),
            Closure::Part(at, held) => self.run(*at, n, held.clone()),
            Closure::Lambda(name, body, env) => {
                let mut env = env.clone();
                env.push((name.clone(), Value::Num(n)));
                self.num(body, &env)
            }
            Closure::Twice(f) => {
                let n = self.call(f, n)?;
                self.call(f, n)
            }
        }
    }

    fn run(&mut self, at: usize, n: i64, g: Value) -> Result<i64, Halt> {
        let (lines, last) = &self.program.fns[at];
        let mut env = vec![("n".to_string(), Value::Num(n)), ("g".to_string(), g)];
        match self.lines(lines, &mut env) {
            Err(Halt::Returned(n)) => return Ok(n),
            done => done?,
        }
        self.num(last, &env)
    }

    fn lines(&mut self, lines: &[Line], env: &mut Scope) -> Result<(), Halt> {
        for line in lines {
            match line {
                Line::Print(tag, n) => {
                    let n = self.num(n, env)?;
                    self.say(format!("{tag} {n}"));
                }
                Line::Let(name, n) => {
                    let n = self.num(n, env)?;
                    env.push((name.clone(), Value::Num(n)));
                }
                Line::Hold(name, f, boxed) => {
                    let f = self.fun(f, env)?;
                    let name = if *boxed { format!("{name}.run") } else { name.clone() };
                    env.push((name, f));
                }
                Line::Drop(n) => {
                    self.num(n, env)?;
                }
                Line::Each(over, name, n, tag) => {
                    for x in over {
                        let mut env = env.clone();
                        env.push((name.clone(), Value::Num(*x)));
                        let n = self.num(n, &env)?;
                        self.say(format!("{tag} {x} {n}"));
                    }
                }
                Line::EachHeld(over, name, n, tag) => {
                    let mut held = Vec::new();
                    for f in over {
                        held.push(self.fun(f, env)?);
                    }
                    for f in held {
                        let mut env = env.clone();
                        env.push((name.clone(), f));
                        let n = self.num(n, &env)?;
                        self.say(format!("{tag} {n}"));
                    }
                }
                Line::EachLines(over, name, body) => {
                    for x in over {
                        let mut env = env.clone();
                        env.push((name.clone(), Value::Num(*x)));
                        self.lines(body, &mut env)?;
                    }
                }
                Line::If(n, least, then, other) => {
                    let body = if self.num(n, env)? < *least { then } else { other };
                    self.lines(body, &mut env.clone())?;
                }
                Line::Return(early, n, least) => {
                    if self.num(n, env)? < *least {
                        return Err(Halt::Returned(self.num(early, env)?));
                    }
                }
            }
        }
        Ok(())
    }
}

fn program(seed: u64) -> Program {
    let mut w = Writer { rng: Rng::of(seed), names: 0, tags: 0, constants: 0, counts: true };
    let count = 2 + w.rng.below(4);
    let mut fns = Vec::new();
    let mut makers = Vec::new();
    // a constant may not do i/o, and these only hold what does
    let constants: Vec<Fun> = (0..w.rng.below(4))
        .map(|_| match w.rng.below(4) {
            0 => Fun::Say,
            1 => Fun::Twice(Rc::new(Fun::Say)),
            2 => Fun::Part(0, Rc::new(Fun::Say)),
            _ => w.lambda(&Vec::new(), 2, 0),
        })
        .collect();
    for reach in 0..count {
        w.constants = if reach > 0 { constants.len() } else { 0 };
        let mut env = vec![("n".to_string(), false), ("g".to_string(), true)];
        let n = 1 + w.rng.below(2);
        w.counts = false;
        let lines = w.lines(&mut env, 2, reach, n);
        w.counts = true;
        let last = w.fun(&env, 2, reach);
        let after = last.text();
        makers.push((tidy(lines, &after), last));
        let mut env = vec![("n".to_string(), false), ("g".to_string(), true)];
        let n = 1 + w.rng.below(4);
        let lines = w.lines(&mut env, 2, reach, n);
        let last = w.num(&env, 2, reach);
        let after = last.text();
        fns.push((tidy(lines, &after), last));
    }
    let n = 1 + w.rng.below(3);
    let mut main = w.lines(&mut Vec::new(), 1, count, n);
    let call = Num::Run(count - 1, Box::new(Num::Lit(4)), Box::new(Fun::Say));
    main.push(Line::Print(w.tag(), call));
    Program { constants, fns, makers, main: tidy(main, "") }
}

/// The program as a module, holding the functions its `play` reaches.
fn module(p: &Program) -> String {
    let mut seq = 0;
    let mut main = String::new();
    write_lines(&p.main, None, 1, &mut seq, None, &mut main);
    let mut own = |name: &str, at: usize, lines: &[Line], last: String| {
        let mut body = String::new();
        write_lines(lines, Some(&last), 1, &mut seq, None, &mut body);
        format!("fn {name}{at} {} {}\n{body}", read("n", &body), read("g", &body))
    };
    let mut all: Vec<(String, &str, String)> =
        AROUND.iter().map(|(name, ty, text)| (name.to_string(), *ty, text.to_string())).collect();
    for at in 0..p.fns.len() {
        let ((lines, last), (above, made)) = (&p.fns[at], &p.makers[at]);
        all.push((format!("m{at}"), "", own("m", at, above, made.text())));
        all.push((format!("f{at}"), "", own("f", at, lines, last.text())));
        all.push((format!("back{at}"), "", format!("fn back{at} g n\n  f{at} n g\n")));
    }
    for (at, f) in p.constants.iter().enumerate() {
        all.push((format!("k{at}"), "", format!("k{at} = {}\n", f.text())));
    }
    let mut kept: BTreeSet<usize> = BTreeSet::new();
    let mut text = main.clone();
    loop {
        let more: Vec<usize> = (0..all.len())
            .filter(|at| !kept.contains(at) && mentions(&text, &all[*at].0))
            .collect();
        if more.is_empty() {
            break;
        }
        more.iter().for_each(|&at| text.push_str(&all[at].2));
        kept.extend(more);
    }
    let mut out = Vec::new();
    if text.contains("list/each") {
        out.push("import \"std/list\"\n".to_string());
    }
    out.extend(kept.iter().map(|&at| all[at].1.to_string()));
    out.extend(kept.iter().map(|&at| all[at].2.clone()));
    out.push(match p.main.as_slice() {
        [_] => format!("pub play = {}", main.trim_start()),
        _ => format!("pub play =\n{main}"),
    });
    out.retain(|part| !part.is_empty());
    out.join("\n")
}

struct Asked {
    seed: u64,
    text: String,
    want: String,
}

/// The program a seed writes, where it is one kanso would take: a line holds
/// eighty characters and nobody waits for a long one.
fn asked(seed: u64) -> Option<Asked> {
    let p = program(seed);
    let mut r = Reader { program: &p, said: String::new(), steps: 0 };
    if r.lines(&p.main, &mut Vec::new()).is_err() {
        return None;
    }
    let want = std::mem::take(&mut r.said);
    let text = module(&p);
    text.lines().all(|l| l.len() <= 80).then_some(Asked { seed, text, want })
}

/// What these programs print, one after another in one run.
fn printed(dir: &std::path::Path, these: &[Asked], engine: &[&str]) -> Result<(), String> {
    let mut entry = String::new();
    let mut calls = String::from("\n");
    for (at, one) in these.iter().enumerate() {
        std::fs::write(dir.join(format!("m{at:02}.kso")), &one.text).expect("writes");
        entry.push_str(&format!("import \"./m{at:02}\"\n"));
        if at == 0 {
            calls.push_str(&format!("m{at:02}/play\n"));
        } else {
            calls.push_str(&format!("  >> m{at:02}/play\n"));
        }
    }
    std::fs::write(dir.join("run.kso"), entry + &calls).expect("writes");
    let ran = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["run", "run.kso"])
        .args(engine)
        .current_dir(dir)
        .output()
        .expect("kanso runs");
    let want: String = these.iter().map(|one| one.want.as_str()).collect();
    match ran.stdout == want.as_bytes() && ran.status.success() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&ran.stdout).into_owned()
            + &String::from_utf8_lossy(&ran.stderr)),
    }
}

/// Twenty programs to a run, and each again by itself where a run is wrong.
fn compared(name: &str, engine: &[&str], count: usize) {
    let told = |key: &str| std::env::var(key).ok().and_then(|n| n.parse::<u64>().ok());
    let count = told("KANSO_PROGRAMS").map_or(count, |n| n as usize);
    let first = told("KANSO_SEED").unwrap_or(1);
    let top = std::env::temp_dir().join(format!("kanso_random_{name}_{}", std::process::id()));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    let runs = count.div_ceil(20);
    std::thread::scope(|s| {
        for t in 0..4 {
            let (dir, next, wrong) = (top.join(format!("t{t}")), &next, &wrong);
            std::fs::create_dir_all(&dir).expect("a directory of its own");
            s.spawn(move || loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if at >= runs {
                    return;
                }
                let seeds = (first + at as u64 * 1000)..;
                let these: Vec<Asked> = seeds.filter_map(asked).take(20).collect();
                if printed(&dir, &these, engine).is_ok() {
                    continue;
                }
                let before = wrong.lock().unwrap().len();
                for one in these.chunks(1) {
                    let Err(said) = printed(&dir, one, engine) else { continue };
                    let Asked { seed, text, want } = &one[0];
                    let told = format!("seed {seed}\n{text}\n--- should print\n{want}--- {said}");
                    wrong.lock().unwrap().push(told);
                }
                if wrong.lock().unwrap().len() == before {
                    let told = format!("the run from seed {} is wrong only whole", these[0].seed);
                    wrong.lock().unwrap().push(told);
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(&top);
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort_by_key(String::len);
    println!("{} programs, {} wrong", runs * 20, wrong.len());
    assert!(
        wrong.is_empty(),
        "{} of {} programs printed something else:\n\n{}",
        wrong.len(),
        runs * 20,
        wrong.iter().take(4).map(String::as_str).collect::<Vec<_>>().join("\n\n")
    );
}

#[test]
fn a_random_program_prints_in_order_when_interpreted() {
    compared("interpreted", &["--interp"], 1000);
}

#[test]
fn a_random_program_prints_in_order_when_built() {
    compared("built", &[], 120);
}
