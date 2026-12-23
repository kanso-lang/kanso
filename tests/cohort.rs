use std::process::Command;

/// The cohort license's reach pin: a branch-chosen, bound, piped decode
/// still proves its argument a string, and the construction garbage dies
/// at the pop. Watched red (cohort_frees=0) with the yield tracking
/// stashed.
///
/// The document comes from standard input, so the one cohort is the decode's.
/// Until 2026-12-22 it came from a file through the library's insisting read,
/// which was a cohort of its own; the readers answer `file_not_found` now, and
/// the arm below the one that takes it is still compiled as if the record
/// might arrive, so the decode there is not licensed (#2585).
///
/// `evac_bytes` is pinned beside the count because it says which cohort fired:
/// the decoded string is copied twice, into the side buffer and back, and 288
/// bytes over that are the same whatever the document's length.
///
/// The input is written here rather than committed, because what this needs
/// is a large text with a small tree and that runs to a megabyte — six times
/// the largest data file in the repo. Escapes give the ratio: six bytes of
/// `\u0041` decode to one, so the region grows on scanning while the survivor
/// stays a fifth of it. A document with a big tree cannot pin the freeing side
/// any more, because a decode is nearly all live tree and the survivor-ratio
/// guard keeps the region rather than copying it — which is the guard working,
/// not failing.
#[test]
fn a_bound_branch_chosen_pipe_still_fires_the_cohort() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/cohort");
    let escapes = "\\u0041".repeat(400_000);
    std::fs::write(format!("{dir}/escapes.json"), format!("\"{escapes}\""))
        .expect("the input writes");

    let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("play")
        .arg("cohort_bound.kso")
        .env("KANSO_COUNTERS", "1")
        .current_dir(dir)
        .stdin(std::fs::File::open(format!("{dir}/escapes.json")).expect("the input reads"))
        .output()
        .expect("kanso binary runs");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stdout, "held 400000\n", "stdout mismatch: {stderr}");
    assert!(stderr.contains("cohort_frees=1"), "a cohort never fired: {stderr}");
    assert!(stderr.contains("evac_bytes=800288"), "the decode's cohort kept its region: {stderr}");
    assert!(output.status.success());
}

/// The survivor-ratio guard's pin: a qualified utf8 over sliced bytes
/// trips the block threshold, and the guard keeps the region because the
/// string is the growth. Watched red twice: guard disabled reads
/// cohort_frees=2 (the wasted copy), license narrowed reads
/// cohort_kept=0 (the wrap never lands). The beat_iters pin was watched red
/// the other way, on 2026-09-07: the bracket came off the growing loop and
/// the old pin of 150000 went red on CI before this one replaced it.
#[test]
fn a_result_heavy_cohort_is_kept_not_copied() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/cohort");
    let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("play")
        .arg("cohort_kept.kso")
        .env("KANSO_COUNTERS", "1")
        .current_dir(dir)
        .output()
        .expect("kanso binary runs");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stdout, "chars 2400000\n", "stdout mismatch: {stderr}");
    assert!(stderr.contains("cohort_kept=1"), "the guard never engaged: {stderr}");
    // An internal verdict, asserted deliberately: for this fixture the peak is
    // the same whether a cohort fires or not, so the counters are the only
    // signal the kernels are still there — which is what makes them worth
    // pinning, and what makes them wrong to read as a cost. The firing-cohort
    // kernel is pinned by the bound-pipe test above. Measured: arena and held
    // peaks are byte-equal with and without the free.
    //
    // The growing loop is not a beat. Until 2026-09-07 it was bracketed and
    // read beat_iters=150000; it appends in place into a builder whose growth
    // is malloc'd, so nothing of its lands in the arena and a rewind freed
    // nothing. The classifier says so now, and every other counter here —
    // allocs, alloc_bytes, arena_peak_bytes, held_peak_bytes, append_grow,
    // bytes_malloc, bytes_freed — is byte-identical either way. The pin stays
    // at zero so that a classifier which starts bracketing it again is red.
    assert!(stderr.contains("cohort_frees=0"), "free count moved: {stderr}");
    assert!(stderr.contains("beat_iters=0"), "the loop is bracketed again: {stderr}");
    assert!(output.status.success());
}

/// A cohort around a call that runs a loop, made by a caller a cycle reaches.
/// The license had refused every such caller, because a call made once per
/// element of something is usually small; a call into a loop is not, and its
/// bracket is paid once against the whole loop. Each pass of `rounds` calls
/// `grow/total` twice, and each call builds a megabyte of text to answer its
/// length. With the bracket each megabyte goes back before the next call
/// builds its own: six cohorts free, and the arena peaks at two blocks. Watched
/// red with the license as it was: no cohort fired and the peak was three.
#[test]
fn a_call_into_a_loop_gives_back_what_it_built() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/cohort/phases");
    let output = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("run")
        .arg(dir)
        .env("KANSO_COUNTERS", "1")
        .output()
        .expect("kanso binary runs");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stdout, "6291456\n", "stdout mismatch: {stderr}");
    assert!(stderr.contains("\ncohort_frees=6\n"), "the calls were not bracketed: {stderr}");
    assert!(stderr.contains("\narena_peak_bytes=2097168\n"), "the peak moved: {stderr}");
    assert!(output.status.success());
}
