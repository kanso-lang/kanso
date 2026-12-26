//! Work handed to a function runs, whatever way the function was reached.
//!
//! The order pass follows a function value from where it is written to where
//! it is called, and one it loses is called as if it did nothing: the line
//! runs, prints nothing, and no engine disagrees with another, because all
//! three run what the pass wrote. So the answer here is known and not
//! compared: each program calls `ran` once, with a way to say things and the
//! number 1, and has to print 1 and 2.
//!
//! A route takes an expression that holds a function and answers another that
//! holds the same one. Every pair of routes is tried for the function that
//! does the work and every one for the function it is handed, in each place
//! a line can stand. `KANSO_ROUTES=3` tries every three.

use std::process::Command;

/// The lines a program is made of: its declarations, and the body so far.
#[derive(Clone, Default)]
struct Written {
    imports: Vec<&'static str>,
    tops: Vec<String>,
    lines: Vec<String>,
    next: usize,
}

impl Written {
    fn uses(&self, name: &str) -> bool {
        self.tops.iter().chain(&self.lines).any(|l| l.contains(name))
    }

    fn fresh(&mut self, stem: &str) -> String {
        self.next += 1;
        format!("{stem}{}", self.next)
    }
}

/// Whether an expression reads a name of the body, which no constant can.
#[derive(Clone)]
struct Held {
    text: String,
    local: bool,
}

type Route = (&'static str, fn(&mut Written, Held) -> Option<Held>);

fn atom(h: &Held) -> String {
    match h.text.contains(' ') && !h.text.starts_with('(') {
        false => h.text.clone(),
        true => format!("({})", h.text),
    }
}

fn local(w: &mut Written, stem: &str, text: String) -> Option<Held> {
    let name = w.fresh(stem);
    w.lines.push(format!("{name} = {text}"));
    Some(Held { text: name, local: true })
}

fn constant(w: &mut Written, stem: &str, h: &Held, text: String) -> Option<Held> {
    if h.local {
        return None;
    }
    let name = w.fresh(stem);
    w.tops.push(format!("{name} = {text}\n"));
    Some(Held { text: name, local: false })
}

const ROUTES: [Route; 11] = [
    ("a local", |w, h| local(w, "held", h.text)),
    ("a constant", |w, h| constant(w, "kept", &h.clone(), h.text)),
    ("a list", |w, h| {
        let list = local(w, "all", format!("[{}]", atom(&h)))?;
        Some(Held { text: format!("{}[1]", list.text), local: true })
    }),
    ("a constant list", |w, h| {
        let list = constant(w, "every", &h.clone(), format!("[{}]", atom(&h)))?;
        Some(Held { text: format!("{}[1]", list.text), local: false })
    }),
    ("a map", |w, h| {
        let map = local(w, "table", format!("{{ \"k\":{} }}", atom(&h)))?;
        Some(Held { text: format!("{}[\"k\"]", map.text), local: true })
    }),
    ("a record", |w, h| {
        let ty = w.fresh("box");
        w.tops.push(format!("type {ty}\n  work\n"));
        let made = local(w, "made", format!("{ty} {}", atom(&h)))?;
        Some(Held { text: format!("{}.work", made.text), local: true })
    }),
    ("a function that answers it", |w, h| {
        let name = w.fresh("same");
        w.tops.push(format!("fn {name} x\n  x\n"));
        Some(Held { text: format!("{name} {}", atom(&h)), local: h.local })
    }),
    ("an if", |w, h| {
        let name = w.fresh("other");
        w.tops.push(format!("fn {name} _ _\n  ()\n"));
        local(w, "chosen", format!("if (1 > 0) {} {name}", atom(&h)))
    }),
    ("an arm that takes it", |w, h| {
        let name = w.fresh("picked");
        w.tops.push(format!("fn {name} true f\n  f\n\nfn {name} false _\n  (_ _ -> ())\n"));
        Some(Held { text: format!("{name} true {}", atom(&h)), local: h.local })
    }),
    ("a function that is handed it back", |w, h| {
        let name = w.fresh("given");
        w.tops.push(format!("fn {name} f _\n  f\n"));
        let part = local(w, "part", format!("&{name} {}", atom(&h)))?;
        local(w, "back", format!("{} 0", part.text))
    }),
    ("a fold", |w, h| {
        if !w.imports.contains(&"std/list") {
            w.imports.push("std/list");
        }
        let other = w.fresh("none");
        w.tops.push(format!("fn {other} _ _\n  ()\n"));
        local(w, "last", format!("list/fold [{}] {other} (_ f -> f)", atom(&h)))
    }),
];

type Call = (&'static str, fn(&mut Written, &Held, &Held));

/// The ways a body calls `f` with `say` and 1.
const CALLS: [Call; 6] = [
    ("called", |w, f, say| {
        let f = named(w, f);
        w.lines.push(format!("{f} {} 1", atom(say)));
    }),
    ("a partial", |w, f, say| {
        let f = named(w, f);
        w.lines.push(format!("half = &{f} {}", atom(say)));
        w.lines.push("half 1".to_string());
    }),
    ("handed on with its work", |w, f, say| {
        w.tops.push("fn through g s n\n  g s n\n".to_string());
        let f = local(w, "f", f.text.clone()).expect("a local").text;
        w.lines.push(format!("through {f} {} 1", atom(say)));
    }),
    ("inside a lambda", |w, f, say| {
        let f = named(w, f);
        w.lines.push(format!("later = (n -> {f} {} n)", atom(say)));
        w.lines.push("later 1".to_string());
    }),
    ("under an if", |w, f, say| {
        let f = named(w, f);
        w.lines.push("if (1 > 0)".to_string());
        w.lines.push(format!("  {f} {} 1", atom(say)));
    }),
    ("for each of a list", |w, f, say| {
        if !w.imports.contains(&"std/list") {
            w.imports.push("std/list");
        }
        let f = named(w, f);
        w.lines.push(format!("list/each [1] (n -> {f} {} n)", atom(say)));
    }),
];

/// The work handed over, taken in turn.
const WORK: [(&str, &str); 3] =
    [("print", "print"), ("a function", "loud"), ("a lambda", "(x -> print x)")];

/// A name for a function a call can stand on.
fn named(w: &mut Written, f: &Held) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if f.text.chars().all(plain) {
        return f.text.clone();
    }
    local(w, "f", f.text.clone()).expect("a local").text
}

/// Where the body stands: a constant that is played, or a function of `()`.
const PLACES: [&str; 2] = ["pub play =\n", "pub play = go ()\n\nfn go ()\n"];

fn program(w: &Written, place: &str) -> String {
    let mut out = String::new();
    let mut imports = w.imports.clone();
    imports.sort_unstable();
    for i in &imports {
        out.push_str(&format!("import \"{i}\"\n"));
    }
    if !imports.is_empty() {
        out.push('\n');
    }
    let loud = "fn loud x\n  print x\n".to_string();
    let loud = w.uses("loud").then_some(loud);
    let ran = "fn ran say n\n  say \"{n}\"\n  say \"{n + 1}\"\n".to_string();
    let types = w.tops.iter().filter(|t| t.starts_with("type "));
    let rest = w.tops.iter().filter(|t| !t.starts_with("type "));
    for top in types.chain(&loud).chain([&ran]).chain(rest) {
        out.push_str(top);
        out.push('\n');
    }
    if let (true, [line]) = (place == PLACES[0], w.lines.as_slice()) {
        return out + &format!("pub play = {line}\n");
    }
    out.push_str(place);
    w.lines.iter().for_each(|l| out.push_str(&format!("  {l}\n")));
    out
}

struct Tried {
    what: String,
    text: String,
}

fn every(depth: usize) -> Vec<Tried> {
    let mut chains: Vec<Vec<usize>> = vec![Vec::new()];
    let mut longest = chains.clone();
    for _ in 0..depth {
        longest = longest
            .iter()
            .flat_map(|c| (0..ROUTES.len()).map(|r| [c.as_slice(), &[r]].concat()))
            .collect();
        chains.extend(longest.iter().cloned());
    }
    let says: Vec<Option<usize>> = [None].into_iter().chain((0..ROUTES.len()).map(Some)).collect();
    let mut out = Vec::new();
    for (at, chain) in chains.iter().enumerate() {
        for (k, (call, write)) in CALLS.iter().enumerate() {
            // one way of handing the work over for each, in turn, past the
            // first length, where every one is tried
            for (s, say) in says.iter().enumerate() {
                if chain.len() > 1 && (at + k) % says.len() != s {
                    continue;
                }
                let mut w = Written::default();
                let mut held = Some(Held { text: "ran".to_string(), local: false });
                let mut what: Vec<&str> = Vec::new();
                for &r in chain {
                    what.push(ROUTES[r].0);
                    held = held.and_then(|h| ROUTES[r].1(&mut w, h));
                }
                let (does, text) = WORK[out.len() / PLACES.len() % WORK.len()];
                let mut speaks = Some(Held { text: text.to_string(), local: false });
                if let Some(r) = say {
                    speaks = speaks.and_then(|h| ROUTES[*r].1(&mut w, h));
                }
                let (Some(held), Some(speaks)) = (held, speaks) else { continue };
                write(&mut w, &held, &speaks);
                let through = say.map_or("nothing", |r| ROUTES[r].0);
                for place in PLACES {
                    let what = format!("{} / {call} / {does} through {through}", what.join(", "));
                    out.push(Tried { what, text: program(&w, place) });
                }
            }
        }
    }
    out
}

#[test]
fn work_runs_whatever_way_its_function_was_reached() {
    let depth = std::env::var("KANSO_ROUTES").ok().and_then(|d| d.parse().ok()).unwrap_or(2);
    let tried = every(depth);
    let dir = std::env::temp_dir().join(format!("kanso_work_routes_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory of its own");
    let next = std::sync::atomic::AtomicUsize::new(0);
    let refused = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for t in 0..4 {
            let (dir, tried, next) = (&dir, &tried, &next);
            let (refused, wrong) = (&refused, &wrong);
            s.spawn(move || loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(one) = tried.get(at) else { return };
                let stem = format!("w{t}");
                std::fs::write(dir.join(format!("{stem}.kso")), &one.text).expect("writes");
                let entry = format!("import \"./{stem}\"\n\n{stem}/play\n");
                std::fs::write(dir.join(format!("run{t}.kso")), entry).expect("writes");
                let ran = Command::new(env!("CARGO_BIN_EXE_kanso"))
                    .args(["run", &format!("run{t}.kso"), "--interp"])
                    .current_dir(dir)
                    .output()
                    .expect("kanso runs");
                let err = String::from_utf8_lossy(&ran.stderr);
                // a list or a map may hold nothing there, and the check wants
                // that answered before the work is handed on
                if err.contains("this can be a none") {
                    refused.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    continue;
                }
                if ran.stdout != b"1\n2\n" {
                    let said = String::from_utf8_lossy(&ran.stdout).into_owned() + &err;
                    wrong.lock().unwrap().push(format!("{}\n{}\n--- {said}", one.what, one.text));
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort_by_key(String::len);
    let refused = refused.into_inner();
    println!("{} programs, {refused} refused, {} wrong", tried.len(), wrong.len());
    assert!(
        wrong.is_empty(),
        "{} of {} programs lost the work they were handed:\n\n{}",
        wrong.len(),
        tried.len(),
        wrong.iter().take(8).map(String::as_str).collect::<Vec<_>>().join("\n\n")
    );
}
