//! `kanso build <entry> --wasm`: the program as a wasm side module the browser
//! links against the runtime built for wasm32, the way the playground runs a
//! program, written to a file a page can load.
//!
//! The module carries the two numbers its host needs before it can link it,
//! the bytes of data it asks for and the table slots, in a custom section
//! named `kanso.link`, as two little-endian u32s. The build writes the runtime
//! beside the module. This builds a program, reads the section back, links the
//! module against the runtime written beside it and runs it.
//!
//! A page has no files, processes, sockets or standard input, so a program that
//! reaches a function needing one is refused by the build (#2573).

use std::path::PathBuf;
use std::process::Command;

#[path = "support/wasm32.rs"]
mod wasm32;
use wasm32::{execute, link, runtime, toolchain};

#[test]
fn a_program_built_for_the_browser_runs_linked_against_the_runtime() {
    if !toolchain() {
        eprintln!("no wasm32 toolchain here: clang, wasm-ld and wasi-libc are wanted");
        return;
    }
    let work: PathBuf =
        std::env::temp_dir().join(format!("kanso-build-wasm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("the work dir makes");
    std::fs::write(work.join("greet.kso"), "pub fn greeting name\n  \"hello, {name}\"\n")
        .expect("the module writes");
    std::fs::write(work.join("page.kso"), "import \"./greet\"\n\nprint (greet/greeting \"tab\")\n")
        .expect("the entry writes");

    let built = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["build", "page.kso", "--wasm"])
        .current_dir(&work)
        .output()
        .expect("kanso runs");
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(
        String::from_utf8_lossy(&built.stdout),
        "built ./page.wasm (llvm ir at page.ll)\nbuilt ./runtime.wasm (the runtime it runs on)\n"
    );

    // The runtime is the one the build wrote beside the module, so an app
    // with no kanso checkout has everything a page needs (kanso#2533). It is
    // the runtime scripts/build_runtime_wasm.sh builds, byte for byte.
    let module = std::fs::read(work.join("page.wasm")).expect("the module was written");
    let beside = std::fs::read(work.join("runtime.wasm")).expect("its runtime was written");
    assert!(beside == runtime(&work), "the runtime written differs from the script's");
    let (data, table) =
        link(&module).expect("the module says how to link it: data bytes, then table slots");
    let ran = execute(&beside, &module, data, table, &[]).expect("the module links and runs");
    assert_eq!((ran.out.as_str(), ran.err.as_str(), ran.exit), ("hello, tab\n", "", 0));
    let _ = std::fs::remove_dir_all(&work);
}

/// A module named `runtime` would have its runtime written over it, so the
/// build refuses to write one, says why, and leaves the module it built.
#[test]
fn a_module_named_runtime_is_refused_its_runtime() {
    if !toolchain() || kanso::RUNTIME_WASM.is_empty() {
        eprintln!("no wasm32 runtime in this kanso: clang, wasm-ld and wasi-libc are wanted");
        return;
    }
    let work: PathBuf =
        std::env::temp_dir().join(format!("kanso-build-runtime-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("the work dir makes");
    std::fs::write(work.join("runtime.kso"), "print \"hi\"\n").expect("the entry writes");

    let built = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["build", "runtime.kso", "--wasm"])
        .current_dir(&work)
        .output()
        .expect("kanso runs");
    assert_eq!(built.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&built.stderr),
        "error: this module is named `runtime`, and its runtime is written as runtime.wasm \
         beside it. rename the file and build again\n"
    );
    let module = std::fs::read(work.join("runtime.wasm")).expect("the module was written");
    assert!(link(&module).is_some(), "runtime.wasm is still the module, not the runtime");
    let _ = std::fs::remove_dir_all(&work);
}

/// A module the server and the page share: `shelf` reads a file and `label`
/// does not.
const STORE: &str = "import \"std/os\"\n\npub fn label title\n  \"[{title}]\"\n\n\
                     pub shelf = os/read_file \"shelf.txt\" .> os/or_exit\n";

/// Builds `entry` for the browser beside `store.kso`, answering the exit status
/// and what the build said.
fn built_beside_the_store(name: &str, entry: &str) -> (Option<i32>, String) {
    let work: PathBuf =
        std::env::temp_dir().join(format!("kanso-build-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("the work dir makes");
    std::fs::write(work.join("store.kso"), STORE).expect("the module writes");
    std::fs::write(work.join("page.kso"), entry).expect("the entry writes");
    let built = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["build", "page.kso", "--wasm"])
        .current_dir(&work)
        .output()
        .expect("kanso runs");
    let _ = std::fs::remove_dir_all(&work);
    (built.status.code(), String::from_utf8_lossy(&built.stderr).into_owned())
}

/// The refusal names what the page lacks and the calls that lead to it, and
/// points at the call its author can change.
#[test]
fn a_page_that_reads_a_file_is_refused_with_the_way_there() {
    let said = built_beside_the_store("page-reads", "import \"./store\"\n\nstore/shelf .> print\n");
    assert_eq!(
        said,
        (
            Some(2),
            "error[target]: `os/read_file` needs files, which a browser does not have, and the \
             program reaches it by `store/shelf` → `os/read_file`\n  \
             --> store.kso:6:13\n   \
             6 | pub shelf = os/read_file \"shelf.txt\" .> os/or_exit\n                   ^\n"
                .to_string()
        )
    );
}

/// Wasm has no way back out of a crash, so a page has nothing for
/// `fiber/contain` to do and is told so where it is compiled (#2581).
#[test]
fn a_page_that_contains_a_crash_is_refused() {
    let said = built_beside_the_store(
        "page-contains",
        "import \"std/fiber\"\n\nfiber/contain (_ -> print \"a\") .> print\n",
    );
    assert_eq!(
        said,
        (
            Some(2),
            "error[target]: `fiber/contain` needs a way to outlive a crash, which a browser does \
             not have\n  --> page.kso:3:1\n   3 | fiber/contain (_ -> print \"a\") .> print\n       \
             ^\n"
                .to_string()
        )
    );
}

/// What a module declares and the page never calls is no matter to the page.
#[test]
fn a_page_may_import_a_module_whose_file_reading_it_never_calls() {
    if !toolchain() || kanso::RUNTIME_WASM.is_empty() {
        eprintln!("no wasm32 runtime in this kanso: clang, wasm-ld and wasi-libc are wanted");
        return;
    }
    let said = built_beside_the_store(
        "page-labels",
        "import \"./store\"\n\nprint (store/label \"tea\")\n",
    );
    assert_eq!(said, (Some(0), String::new()));
}

/// A name the page binds is the page's own, whatever a module it imports calls
/// a function.
#[test]
fn a_page_may_bind_the_name_of_a_function_that_reads_a_file() {
    if !toolchain() || kanso::RUNTIME_WASM.is_empty() {
        eprintln!("no wasm32 runtime in this kanso: clang, wasm-ld and wasi-libc are wanted");
        return;
    }
    let said = built_beside_the_store(
        "page-binds",
        "import \"./store\"\n\neffect (store/label \"tea\") .> (shelf -> print shelf)\n",
    );
    assert_eq!(said, (Some(0), String::new()));
}
