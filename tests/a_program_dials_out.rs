//! A program that opens a connection rather than waiting for one.
//!
//! `net/dial` is how a client written in kanso reaches a server, such as the
//! Postgres client senro needs (#2178). This harness plays the server: it
//! listens on a port the operating system picks, takes the program's greeting,
//! and answers with bytes framed the way a Postgres message is framed. The
//! answer includes 0xff, which is not text, so a read that decoded it would
//! show up as a changed byte or a refusal. `net/read_bytes` hands it back as it
//! arrived.
//!
//! Both engines that have sockets run the same program and must print the same
//! bytes. A dial that nothing answers fails with a reason naming the address,
//! and the two engines word it alike.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::time::Duration;

const ANSWER: [u8; 9] = [b'R', 0, 0, 0, 8, 0, 0, 0xff, 0x0a];

fn program(port: u16) -> String {
    format!(
        "import \"std/net\"\n\n\
         fn spoken c\n  \
         net/write c \"hello\"\n    \
         .> net/or_exit\n    \
         .> (_ -> net/read_bytes c)\n    \
         .> net/or_exit\n    \
         .> (b -> print \"{{length b}} bytes: {{b}}\")\n    \
         .> (_ -> net/close_conn c)\n\n\
         net/dial \"localhost\" {port} .> net/or_exit .> spoken\n"
    )
}

/// Runs `source` on one engine from a directory of its own and answers what it
/// printed and what it said on stderr.
fn ran(tag: &str, source: &str, interp: bool) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("kanso-dial-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory to run in");
    std::fs::write(dir.join("dial.kso"), source).expect("the program writes");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kanso"));
    cmd.arg("play").arg("dial.kso").current_dir(&dir);
    if interp {
        cmd.arg("--interp");
    }
    let done = cmd.output().expect("kanso runs");
    let _ = std::fs::remove_dir_all(&dir);
    (
        String::from_utf8_lossy(&done.stdout).into_owned(),
        String::from_utf8_lossy(&done.stderr).into_owned(),
    )
}

/// Listens, answers one connection with `ANSWER`, and hands back what the
/// program said before it was answered.
fn serve_once() -> (u16, std::thread::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port to listen on");
    let port = listener.local_addr().expect("the port it was given").port();
    let served = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().expect("the program connects");
        conn.set_read_timeout(Some(Duration::from_secs(10))).expect("a bounded read");
        let mut heard = [0u8; 5];
        conn.read_exact(&mut heard).expect("the program says hello");
        conn.write_all(&ANSWER).expect("the answer goes out");
        heard.to_vec()
    });
    (port, served)
}

#[test]
fn a_program_dials_a_server_and_reads_its_bytes_on_both_engines() {
    for (tag, interp) in [("native", false), ("interp", true)] {
        let (port, served) = serve_once();
        let (out, err) = ran(tag, &program(port), interp);
        let heard = served.join().expect("the server thread finishes");
        assert_eq!(heard, b"hello", "{tag}: the server heard something else");
        assert_eq!(out, "9 bytes: [82 0 0 0 8 0 0 255 10]\n", "{tag}: {err}");
    }
}

#[test]
fn a_dial_that_nothing_answers_names_the_address_on_both_engines() {
    // A port that was bound and let go. Something else could take it in the
    // gap, but nothing in this suite listens on a port it did not ask for.
    let port = {
        let held = TcpListener::bind(("127.0.0.1", 0)).expect("a port to borrow");
        held.local_addr().expect("the port it was given").port()
    };
    let source = format!(
        "import \"std/net\"\n\nnet/dial \"127.0.0.1\" {port} .> net/or_exit .> net/close_conn\n"
    );
    let want = format!("cannot connect to 127.0.0.1:{port}: it refused the connection\n");
    for (tag, interp) in [("native-refused", false), ("interp-refused", true)] {
        let (_, err) = ran(tag, &source, interp);
        assert_eq!(err, want, "{tag}");
    }
}

/// Runs `source` on one engine with `KANSO_NET_WAIT` set, killing it after
/// `limit` seconds. Answers its stderr, or `None` when it had to be killed.
fn ran_within(tag: &str, source: &str, interp: bool, wait: &str, limit: u64) -> Option<String> {
    use std::os::unix::process::CommandExt;
    let dir = std::env::temp_dir().join(format!("kanso-dial-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory to run in");
    std::fs::write(dir.join("dial.kso"), source).expect("the program writes");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kanso"));
    cmd.arg("play")
        .arg("dial.kso")
        .current_dir(&dir)
        .env("KANSO_NET_WAIT", wait)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .process_group(0);
    if interp {
        cmd.arg("--interp");
    }
    let mut child = cmd.spawn().expect("kanso runs");
    let began = std::time::Instant::now();
    let finished = loop {
        if child.try_wait().expect("the child can be asked").is_some() {
            break true;
        }
        if began.elapsed() > Duration::from_secs(limit) {
            // The whole group: `kanso play` runs the program it built as a
            // child, which would outlive a kill of `kanso` alone.
            let _ = Command::new("kill").arg("-9").arg(format!("-{}", child.id())).status();
            let _ = child.wait();
            break false;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    let _ = std::fs::remove_dir_all(&dir);
    finished.then_some(err)
}

/// A server that takes the connection and never says a word, as a peer that
/// has stopped answering does, held open until the test ends.
fn silent() -> (u16, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port to listen on");
    let port = listener.local_addr().expect("the port it was given").port();
    let held = std::thread::spawn(move || {
        if let Ok((conn, _)) = listener.accept() {
            std::thread::sleep(Duration::from_secs(20));
            drop(conn);
        }
    });
    (port, held)
}

/// A TLS handshake with a peer that never answers is refused once the wait
/// is out, on both engines, rather than holding the program forever (#2528).
/// The handshake blocks the thread it runs on, and a server runs every
/// request on one, so on 2026-12-06 one silent peer stopped shirabe.xyz for
/// 31 hours.
#[test]
fn a_handshake_a_peer_never_answers_is_refused_in_time_on_both_engines() {
    for (tag, interp) in [("native-silent", false), ("interp-silent", true)] {
        let (port, held) = silent();
        let source = format!("import \"std/net\"\n\nnet/dial_tls \"127.0.0.1\" {port} .> net/or_exit .> net/close_conn\n");
        let err = ran_within(tag, &source, interp, "1", 15);
        drop(held);
        let err = err
            .unwrap_or_else(|| panic!("{tag}: still waiting on the silent peer after 15 seconds"));
        assert_eq!(
            err, "cannot secure the connection to 127.0.0.1: the secure handshake failed\n",
            "{tag}"
        );
    }
}
