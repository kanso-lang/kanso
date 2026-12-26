//! Joins the runtime's parts into the one text the compiler embeds.
//!
//! `src/runtime.c` lists the parts as `#include` lines, which is how clang
//! reads them when it compiles that file by path. The compiler cannot hand
//! clang a path: it embeds the runtime and writes it out when a build needs
//! it, so it embeds the parts joined, in the order the list gives them.
//! `kanso::RUNTIME_C` is that text.
//!
//! The emitter writes some of the runtime's numbers and names into the IR, so
//! they are read from the joined text here, never copied: the tag enum becomes
//! `K_INT` through `K_BIG`, and the functions defined with `K_DOORCC` become
//! `PRESERVE_NONE_DOORS`. `src/codegen.rs` includes what this writes as
//! `runtime_abi.rs`.

use std::path::Path;

fn main() {
    let list = Path::new("src/runtime.c");
    println!("cargo:rerun-if-changed={}", list.display());
    let text = std::fs::read_to_string(list).expect("src/runtime.c reads");
    let mut joined = String::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let part = line
            .strip_prefix("#include \"")
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap_or_else(|| {
                panic!("src/runtime.c holds only comments and its parts, and `{line}` is neither")
            });
        let path = Path::new("src").join(part);
        println!("cargo:rerun-if-changed={}", path.display());
        joined.push_str(
            &std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        );
    }
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR for a build script");
    std::fs::write(Path::new(&out).join("runtime.c"), &joined).expect("the joined runtime writes");
    std::fs::write(Path::new(&out).join("runtime_abi.rs"), runtime_abi(&joined))
        .expect("the runtime's numbers write");

    // The compiler links with one writable segment. With RELRO, lld writes
    // two, and when the first ends on a page boundary the two are contiguous
    // in the file and in memory; valgrind 3.22 then reads no symbols from the
    // executable, and every gate that reads a frame of the compiler
    // (`kanso::main`, `run_interpreted_on_stack`, `emit_ir_for`) has nothing
    // to read. Where that boundary falls depends on the binary's size, so any
    // change can land on it; kanso#2004 did.
    // tests/the_compiler_links_one_writable_segment.rs holds this.
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("linux") {
        println!("cargo:rustc-link-arg-bin=kanso=-Wl,-z,norelro");
    }
    library(Path::new(&out));
    dev_runtime(Path::new(&out), &target);
    wasm_runtime(Path::new(&out), &target);
}

/// Writes the shipped library as the `match` that `embedded_module` reads:
/// one arm a module, `std/` and its directory under lib/, with every file of
/// it but its tests. The paths alone go in a list beside it.
///
/// A comment line goes in as its `#` alone. The compiler reads this text on
/// every compile that imports a module, and four bytes in ten are comments.
/// The `#` keeps every line at its own number, which is what a diagnostic
/// names.
fn library(out: &Path) {
    println!("cargo:rerun-if-changed=lib");
    let mut found = Vec::new();
    modules(Path::new("lib"), "std", &mut found);
    found.sort();
    let (paths, arms): (Vec<String>, Vec<String>) = found.into_iter().unzip();
    std::fs::write(out.join("shipped.rs"), format!("{paths:?}")).expect("the list writes");
    let table = format!("match path {{\n{}    _ => None,\n}}\n", arms.concat());
    std::fs::write(out.join("library.rs"), table).expect("the library's table writes");
}

fn modules(dir: &Path, path: &str, found: &mut Vec<(String, String)>) {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).expect("lib/ reads") {
        let at = entry.expect("lib/ reads").path();
        let name =
            at.file_name().and_then(|n| n.to_str()).expect("a library file is named in utf-8");
        if at.is_dir() {
            modules(&at, &format!("{path}/{name}"), found);
        } else if name.ends_with(".kso") && !name.ends_with("_test.kso") {
            let text = std::fs::read_to_string(&at).expect("a library file reads");
            files.push((name.to_string(), uncommented(&text)));
        }
    }
    if files.is_empty() {
        return;
    }
    files.sort();
    let module = path.rsplit('/').next().unwrap_or(path);
    let listed: String =
        files.iter().map(|(name, text)| format!("({name:?}, {text:?}), ")).collect();
    let arm = format!("    {path:?} => Some(({module:?}, &[{listed}] as &[_])),\n");
    found.push((path.to_string(), arm));
}

/// `text` with each line that is a comment cut to its indent and its `#`.
fn uncommented(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let code = line.trim_start();
        match code.starts_with('#') {
            true => {
                kept.push_str(&line[..line.len() - code.len()]);
                kept.push_str("#\n");
            }
            false => kept.push_str(line),
        }
    }
    kept
}

/// The runtime built for wasm32, embedded so `kanso build --wasm` can write
/// it beside the module it builds (kanso#2533). A module runs only on the
/// runtime it was built against, and an app made with `senro new` has no
/// kanso checkout to build one from, so the compiler carries it.
///
/// It takes a WASI sysroot, wasi-libc and `wasm-ld`, which
/// `scripts/build_runtime_wasm.sh` names; this runs that script, so the
/// playground's runtime and an app's are built one way. Without the
/// toolchain the file is empty, and `--wasm` says so when it is asked for one.
fn wasm_runtime(out: &Path, target: &str) {
    let runtime = out.join("runtime.wasm");
    let _ = std::fs::write(&runtime, b"");
    for path in ["scripts/build_runtime_wasm.sh", "wasm"] {
        println!("cargo:rerun-if-changed={path}");
    }
    let host = std::env::var("HOST").unwrap_or_default();
    if host != target || target.starts_with("wasm") {
        return;
    }
    let built = std::process::Command::new("sh")
        .arg("scripts/build_runtime_wasm.sh")
        .arg(&runtime)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !built {
        let _ = std::fs::write(&runtime, b"");
    }
}

/// The dev tier's runtime object, compiled once here and shipped in the binary.
///
/// A dev build links the runtime as an object it keeps in the temp directory,
/// and the first build in a fresh temp directory compiled it: 5.7 s of a
/// 7.2 s cold `kanso build` of senro's pantry (kanso#2373). The compiler
/// writes these bytes out instead when the key it computes names the same
/// object, which is when the convention it probes matches the one compiled
/// here (`prebuilt_preserve` says which) and no counters were asked for.
///
/// Compiling with `-DKANSO_PRESERVE_NONE` first is the probe: a clang without
/// the attribute stops on `-Werror=unknown-attributes`, and the object is then
/// compiled on the C convention. Without clang, or building for another
/// machine, the file is empty and every build compiles the runtime as before.
fn dev_runtime(out: &Path, target: &str) {
    // The tier's flags live here, and the compiler reads them from what this
    // writes, so the object shipped and the object a miss compiles agree.
    const OPT: &str = "-O2";
    std::fs::write(
        out.join("runtime_dev_opt.rs"),
        format!("/// The dev tier's runtime flags, from build.rs.\nconst DEV_RUNTIME_OPT: &[&str] = &[{OPT:?}];\n"),
    )
    .expect("the dev runtime's flags write");
    let object = out.join("runtime_dev.o");
    let preserve = out.join("runtime_dev_preserve");
    let _ = std::fs::write(&object, b"");
    let _ = std::fs::write(&preserve, b"0");
    let host = std::env::var("HOST").unwrap_or_default();
    if host != target || target.starts_with("wasm") {
        return;
    }
    let source = out.join("runtime.c");
    let ssse3: &[&str] = match target.starts_with("x86_64") {
        true => &["-mssse3"],
        false => &[],
    };
    let compile = |convention: &[&str]| {
        std::process::Command::new("clang")
            .arg(OPT)
            .args(convention)
            .args(ssse3)
            .arg("-c")
            .arg(&source)
            .arg("-o")
            .arg(&object)
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if compile(&["-DKANSO_PRESERVE_NONE", "-Werror=unknown-attributes"]) {
        let _ = std::fs::write(&preserve, b"1");
    } else if !compile(&[]) {
        let _ = std::fs::write(&object, b"");
    }
}

/// The tags and doors of the runtime, as Rust.
///
/// A door is a function the program calls with `preserve_nonecc`; calling one
/// on the C convention passes its arguments in the wrong registers, and the
/// program reads garbage rather than failing to build. So every line that
/// opens with `K_DOORCC` must be `K_DOORCC KValue name(` and end in `{`, a
/// definition, or `;`, a forward declaration, and the build stops on any
/// other: a door this reader passed over would be called on the wrong
/// convention without a word.
fn runtime_abi(runtime: &str) -> String {
    let line = runtime
        .lines()
        .find(|l| l.starts_with("enum { K_INT,"))
        .expect("the runtime declares its tag enum on one line, opening with K_INT");
    let mut out =
        String::from("// Written by build.rs from the runtime's tag enum and its doors.\n");
    let tags = line.trim_start_matches("enum {").trim_end().trim_end_matches("};");
    for (at, name) in tags.split(',').map(str::trim).enumerate() {
        out.push_str(&format!("pub const {name}: i64 = {at};\n"));
    }
    let mut doors = Vec::new();
    for line in runtime.lines().filter(|l| l.starts_with("K_DOORCC")) {
        let door = line
            .strip_prefix("K_DOORCC KValue ")
            .and_then(|rest| rest.split_once('('))
            .map(|(name, _)| name)
            .filter(|name| name.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()));
        match (door, line.trim_end().chars().last()) {
            (Some(name), Some('{')) => doors.push(name),
            (Some(_), Some(';')) => {}
            _ => panic!(
                "a door is `K_DOORCC KValue name(` on one line, ending in `{{` or `;`: `{line}`"
            ),
        }
    }
    out.push_str(&format!("pub const PRESERVE_NONE_DOORS: [&str; {}] = {doors:?};\n", doors.len()));
    out
}
