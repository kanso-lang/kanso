//! Does a file belong to a library, or to the program being run?

/// What follows the first `.hako/` in a path, by a plain byte scan.
///
/// `str::split_once(".hako/")` builds a `StrSearcher`, and a two-way substring
/// search spends most of a short haystack's cost setting itself up, and the
/// needle is absent from every path in a program that fetched nothing.
/// `.hako/` is ascii, so the scan is over bytes and the index past it
/// is a character boundary.
fn after_hako(file: &str) -> Option<&str> {
    const NEEDLE: &[u8] = b".hako/";
    let bytes = file.as_bytes();
    for at in 0..bytes.len().saturating_sub(NEEDLE.len() - 1) {
        if bytes[at] == b'.' && &bytes[at..at + NEEDLE.len()] == NEEDLE {
            return Some(&file[at + NEEDLE.len()..]);
        }
    }
    None
}

/// Whether a file belongs to a library rather than to the program being run:
/// the standard library's `std/` modules and every hako fetched under
/// `.hako/`. A failure in one of these names the program line that called
/// into it as well as its own (ruled on #2099); the runtime's `k_crash` asks
/// the same question of a site's file.
pub fn is_library_file(file: &str) -> bool {
    file.starts_with("std/") || after_hako(file).is_some()
}
