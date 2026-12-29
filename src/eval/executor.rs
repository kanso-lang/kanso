// The executor: the trait the interpreter performs io through, the real
// one that talks to the operating system and the scripted one the tests
// drive. eval.rs reads this file with include!, so the items stay in the
// eval module and the compiler builds to the same instructions it did when
// they sat in eval.rs (kanso#1867). cargo fmt does not reach an included
// file, so CI's format job checks the files under src/'s subdirectories
// itself.

/// What the world does for a program. A method whose body is `lacking` is one
/// a host may not have: a page has no files, processes, sockets or standard
/// input. A program for such a host that reaches
/// one is refused where it is compiled (`src/target.rs`), so the body never
/// runs.
pub trait Executor {
    /// How this engine reaches a cell. A lazy binding holds its value as a
    /// cell, and the engines keep their cells in different places: the oracle in a reference
    /// counted state the interpreter forces, the browser in a slot table. An
    /// engine whose cells the interpreter already forces needs nothing here.
    fn demand(&mut self, value: Value) -> Value {
        value
    }
    fn print(&mut self, text: &str);
    fn args(&mut self) -> Vec<String>;
    fn stdin(&mut self) -> Result<String, String> {
        lacking("standard input")
    }
    /// The next line of standard input without its `\n` or `\r\n`, or `None`
    /// once the input has ended. A last line with no ending is still a line.
    /// Output written before the read is on its way before the read waits,
    /// so a prompt reaches a person before the program waits on them.
    fn read_line(&mut self) -> Result<Option<String>, String> {
        lacking("standard input")
    }
    /// Three answers, because absence is not a failure. `Ok(Some(text))` read
    /// it; `Ok(None)` is the file not being there, which the gavel of
    /// 2026-09-03 rules is an anticipated outcome and therefore data; `Err` is
    /// what the program did not plan for — a permission, a device, bytes that
    /// are not text.
    fn read_file(&mut self, _path: &str) -> Result<Option<String>, String> {
        lacking("files")
    }
    /// The same three answers with no test of what the bytes are (ruled
    /// 2026-08-29: read_file is text, read_bytes is bytes, per precedent).
    fn read_bytes(&mut self, _path: &str) -> Result<Option<Vec<u8>>, String> {
        lacking("files")
    }
    /// Start a process and wait for it. The answer is what it wrote and the
    /// status it ended with; a non-zero status is an outcome, not a failure,
    /// because a caller usually wants to read it rather than be stopped by
    /// it. `Err` is reserved for the process never starting at all.
    fn run(&mut self, _cmd: &str, _args: &[String]) -> Result<(i64, String, String), String> {
        lacking("processes")
    }
    /// Starts a process and answers a handle. A fiber running one must not
    /// hold the runtime while it waits, or nothing else in its parallel group
    /// can make the progress the process is waiting for.
    fn start(&mut self, _cmd: &str, _args: &[String]) -> Result<i64, String> {
        lacking("processes")
    }
    /// `None` while it is still running; the scheduler puts the fiber back.
    fn finished(&mut self, _handle: i64) -> Result<Option<(i64, String, String)>, String> {
        lacking("processes")
    }
    /// Ends a process the program is holding, and reaps it. A program that
    /// starts something outliving its usefulness — a browser that ignores its
    /// own exit budget — has no other way to be done with it.
    fn kill(&mut self, _handle: i64) -> Result<(), String> {
        lacking("processes")
    }
    fn write(&mut self, text: &str);
    /// Diagnostics, so a tool's chatter stays out of what it is piped into.
    fn write_err(&mut self, text: &str);
    /// An environment variable, or None when it is unset — absence is a value
    /// here, not a failure, because not being configured is ordinary.
    fn env(&mut self, name: &str) -> Option<String>;
    fn exists(&mut self, _path: &str) -> bool {
        lacking("files")
    }

    fn is_dir(&mut self, _path: &str) -> bool {
        lacking("files")
    }
    /// When a file last changed, in milliseconds since the epoch: the unit
    /// `now` answers in. `Ok(None)` is the file not being there, which is
    /// data the way it is for `read_file`; `Err` is any other reason the
    /// question could not be answered.
    fn modified(&mut self, _path: &str) -> Result<Option<i64>, String> {
        lacking("files")
    }
    /// Milliseconds since the epoch. KANSO_NOW pins it, the way KANSO_SEED
    /// pins the dice — a program that timestamps is otherwise unrepeatable,
    /// and this project reproduces its runs.
    fn now(&mut self) -> i64;
    /// Names within a directory, sorted, so what a program prints does not
    /// depend on the order a filesystem happens to hand them back.
    fn list_dir(&mut self, _path: &str) -> Result<Option<Vec<String>>, String> {
        lacking("files")
    }
    /// Makes a directory and every missing parent, and succeeds where it
    /// already exists — a generator run twice is the ordinary case.
    fn make_dir(&mut self, _path: &str) -> Result<(), String> {
        lacking("files")
    }
    fn write_file(&mut self, _path: &str, _content: &str) -> Result<(), String> {
        lacking("files")
    }
    /// Bytes written back as they were read. Defaults to refusing the way the
    /// engine refuses text, since an engine with no files has none for bytes.
    fn write_bytes(&mut self, path: &str, raw: &[u8]) -> Result<(), String> {
        let _ = raw;
        self.write_file(path, "")
    }
    /// A socket listening on a port, answering the handle a later accept
    /// names.
    fn listen(&mut self, _port: i64) -> Result<i64, String> {
        lacking("sockets")
    }
    /// The port a listener was actually given. Binding port 0 asks the
    /// operating system for a free one, and this reads back its answer, so a
    /// caller never has to drop the listener and re-bind the number.
    fn socket_port(&mut self, _listener: i64) -> Result<i64, String> {
        lacking("sockets")
    }
    /// The address of the machine at the other end of a connection, as text.
    fn peer(&mut self, _conn: i64) -> Result<String, String> {
        lacking("sockets")
    }
    /// Asks whether a connection is waiting. `None` means not yet, and the
    /// scheduler puts the fiber back — a server is one statement of a
    /// parallel group and must not hold the runtime while it waits.
    fn accept(&mut self, _listener: i64) -> Result<Option<i64>, String> {
        lacking("sockets")
    }
    /// Waits for a connection. Outside a parallel group nothing else in the
    /// program can run while a server waits, and a client outside it can
    /// still connect.
    fn accept_waiting(&mut self, _listener: i64) -> Result<i64, String> {
        lacking("sockets")
    }
    /// Whether a read on the connection would answer now: something has
    /// arrived, or the other end has closed. `false` puts the fiber back in
    /// the queue, as `accept` does.
    fn readable(&mut self, _conn: i64) -> Result<bool, String> {
        lacking("sockets")
    }
    /// Waits until one of the sockets is ready, or until `ms` have passed;
    /// `None` for `ms` waits as long as it takes. Each is a handle and
    /// whether its fiber waits to write: a listener is ready with a caller,
    /// a connection with something to read, and a writer's connection with
    /// room. Answers which were ready, in the order asked. An executor that
    /// cannot wait on a socket answers `None` without waiting, and the
    /// scheduler asks each again after a tick, as it always did.
    fn await_sockets(&mut self, _on: &[(i64, bool)], _ms: Option<u64>) -> Option<Vec<bool>> {
        None
    }
    /// Writes what the connection takes without waiting and answers how
    /// many bytes that was, or `None` when it would take none yet. An
    /// executor that cannot write part of a value writes all of it.
    fn send_some(&mut self, conn: i64, raw: &[u8]) -> Result<Option<usize>, String> {
        self.send_bytes(conn, raw).map(|()| Some(raw.len()))
    }
    fn receive(&mut self, _conn: i64) -> Result<String, String> {
        lacking("sockets")
    }
    /// One read of what has arrived, as the bytes they are. A protocol such
    /// as Postgres's frames its messages in binary, so text is the wrong
    /// shape for it.
    fn receive_bytes(&mut self, _conn: i64) -> Result<Vec<u8>, String> {
        lacking("sockets")
    }
    /// A connection out to a host and port, answering the handle the other
    /// socket effects name.
    fn dial(&mut self, _host: &str, _port: i64) -> Result<i64, String> {
        lacking("sockets")
    }
    /// The connection's traffic through TLS from here on, once a handshake
    /// has checked the server's certificate for `host`. Answers the handle.
    fn secure(&mut self, _conn: i64, _host: &str) -> Result<i64, String> {
        lacking("sockets")
    }
    fn send(&mut self, _conn: i64, _text: &str) -> Result<(), String> {
        lacking("sockets")
    }
    fn send_bytes(&mut self, _conn: i64, _raw: &[u8]) -> Result<(), String> {
        lacking("sockets")
    }
    fn close_socket(&mut self, _handle: i64) -> Result<(), String> {
        lacking("sockets")
    }
    /// Pause wall-clock time. The scheduler decides output *order*; sleep only
    /// makes a concurrent program take real time, so a viewer feels the
    /// overlap. Default is virtual (no wait) — output is identical either way.
    fn sleep(&mut self, _ms: u64) {}
    /// Whether `sleep` advances a virtual clock instead of waiting in wall
    /// time. The scheduler skips wall-clock credit when true and advances by
    /// the exact logical delta between wakes.
    fn virtual_time(&self) -> bool {
        false
    }
    /// A pseudo-random int in `[0, n)` off the executor's seeded generator.
    fn random(&mut self, _n: u64) -> u64 {
        0
    }
    /// n bytes from the operating system's secure source, never from the
    /// seeded generator: KANSO_SEED replays `random`, and a salt or a token
    /// must not be replayable (#2298).
    fn random_bytes(&mut self, _n: usize) -> Result<Vec<u8>, String> {
        Err("this engine has no secure random source".to_string())
    }
}

fn lacking(what: &str) -> ! {
    unreachable!("this host has no {what}, and the compiler refuses a program that needs it")
}

/// The call the native runtime makes, through the same libc: getentropy(3)
/// hands out at most 256 bytes a call on glibc and the BSDs.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn os_entropy(n: usize) -> Result<Vec<u8>, String> {
    extern "C" {
        fn getentropy(buf: *mut u8, len: usize) -> i32;
    }
    let mut out = vec![0u8; n];
    for chunk in out.chunks_mut(256) {
        // SAFETY: the pointer and length name one live, writable chunk.
        if unsafe { getentropy(chunk.as_mut_ptr(), chunk.len()) } != 0 {
            return Err("the system has no random bytes to give".to_string());
        }
    }
    Ok(out)
}

/// macOS has arc4random_buf, as the native runtime uses there.
#[cfg(target_os = "macos")]
pub fn os_entropy(n: usize) -> Result<Vec<u8>, String> {
    extern "C" {
        fn arc4random_buf(buf: *mut u8, len: usize);
    }
    let mut out = vec![0u8; n];
    // SAFETY: the pointer and length name one live, writable buffer.
    unsafe { arc4random_buf(out.as_mut_ptr(), out.len()) };
    Ok(out)
}

impl Default for Rng {
    fn default() -> Self {
        Rng::seeded()
    }
}

pub struct RealExecutor {
    pub program_args: Vec<String>,
    pub rng: Rng,
    pub seed_env: Option<String>,
    pub used_seed: bool,
    pub virtual_now: Option<i64>,
}

impl RealExecutor {
    pub fn new(program_args: Vec<String>, rng: Rng) -> Self {
        Self { program_args, rng, seed_env: None, used_seed: false, virtual_now: None }
    }

    pub fn with_seed(program_args: Vec<String>, seed: u64) -> Self {
        Self {
            program_args,
            rng: Rng::from_seed(seed),
            seed_env: Some(seed.to_string()),
            used_seed: false,
            virtual_now: None,
        }
    }

    pub fn with_virtual_time(mut self, start_ms: i64) -> Self {
        self.virtual_now = Some(start_ms);
        self
    }
}

thread_local! {
    /// Sockets live for the run rather than in the executor, which is built
    /// in half a dozen places and copied into none of them. A handle is the
    /// number a program holds; what it names stays here.
    static SOCKETS: std::cell::RefCell<Sockets> = std::cell::RefCell::new(Sockets::default());
    static KIDS: std::cell::RefCell<Kids> = std::cell::RefCell::new(Kids::default());
}

#[derive(Default)]
struct Kids {
    next: i64,
    running: Map<i64, std::process::Child>,
}

#[derive(Default)]
struct Sockets {
    next: i64,
    listeners: Map<i64, std::net::TcpListener>,
    conns: Map<i64, std::net::TcpStream>,
    /// The TLS session of each connection `net/secured` upgraded, beside the
    /// stream it reads and writes through.
    #[cfg(not(target_arch = "wasm32"))]
    secured: Map<i64, rustls::ClientConnection>,
}

impl Sockets {
    fn hand(&mut self) -> i64 {
        self.next += 1;
        self.next
    }
}

/// Write to stdout. A reader that has gone away, as `head` leaves the pipe,
/// ends the interpreter by SIGPIPE, the way it ends a built binary. The driver
/// puts SIGPIPE's default back at start-up, and on Linux the failed write is
/// enough. On macOS the interpreter's thread met the write as an error
/// instead, and `print!` panicked on it, so the error is turned into the
/// signal here.
fn out(text: &str, end: &[u8]) {
    use std::io::Write;
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(text.as_bytes()).and_then(|()| stdout.write_all(end)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => reader_gone(),
        Err(e) => panic!("failed printing to stdout: {e}"),
    }
}

#[cfg(unix)]
fn reader_gone() -> ! {
    extern "C" {
        fn signal(signum: i32, handler: usize) -> usize;
        fn raise(sig: i32) -> i32;
    }
    const SIGPIPE: i32 = 13;
    unsafe {
        signal(SIGPIPE, 0);
        raise(SIGPIPE);
    }
    std::process::exit(141)
}

#[cfg(not(unix))]
fn reader_gone() -> ! {
    std::process::exit(1)
}

impl Executor for RealExecutor {
    fn print(&mut self, text: &str) {
        out(text, b"\n");
    }

    fn start(&mut self, cmd: &str, args: &[String]) -> Result<i64, String> {
        let child = std::process::Command::new(cmd)
            .args(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| why_not(&e))?;
        KIDS.with(|k| {
            let mut k = k.borrow_mut();
            k.next += 1;
            let handle = k.next;
            k.running.insert(handle, child);
            Ok(handle)
        })
    }

    fn kill(&mut self, handle: i64) -> Result<(), String> {
        KIDS.with(|k| {
            let mut k = k.borrow_mut();
            let Some(mut child) = k.running.remove(&handle) else { return Ok(()) };
            let _ = child.kill();
            child.wait().map_err(|e| why_not(&e))?;
            Ok(())
        })
    }

    fn finished(&mut self, handle: i64) -> Result<Option<(i64, String, String)>, String> {
        use std::io::Read;
        KIDS.with(|k| {
            let mut k = k.borrow_mut();
            let Some(child) = k.running.get_mut(&handle) else {
                return Err("it has ended".to_string());
            };
            let status = child.try_wait().map_err(|e| why_not(&e))?;
            let Some(status) = status else { return Ok(None) };
            let mut child = k.running.remove(&handle).expect("just seen");
            let mut out = String::new();
            let mut errs = String::new();
            if let Some(pipe) = child.stdout.as_mut() {
                let _ = pipe.read_to_string(&mut out);
            }
            if let Some(pipe) = child.stderr.as_mut() {
                let _ = pipe.read_to_string(&mut errs);
            }
            // try_wait already reaped it; this says so to anything reading the
            // types rather than the sequence.
            let _ = child.wait();
            Ok(Some((status.code().map_or(128, i64::from), out, errs)))
        })
    }

    /// A port of 0 asks the operating system for a free one, and the handle
    /// answers it — a test that pinned a port would collide with whatever
    /// else is running on the machine.
    fn listen(&mut self, port: i64) -> Result<i64, String> {
        let socket =
            std::net::TcpListener::bind(("127.0.0.1", port as u16)).map_err(|e| why_not(&e))?;
        SOCKETS.with(|s| {
            let mut s = s.borrow_mut();
            let handle = s.hand();
            s.listeners.insert(handle, socket);
            Ok(handle)
        })
    }

    fn socket_port(&mut self, listener: i64) -> Result<i64, String> {
        SOCKETS.with(|s| {
            let s = s.borrow();
            let found = s.listeners.get(&listener).ok_or_else(|| "it is closed".to_string())?;
            let addr = found.local_addr().map_err(|e| why_not(&e))?;
            Ok(i64::from(addr.port()))
        })
    }

    /// The reasons are the native runtime's words, so both engines answer a
    /// closed handle alike.
    fn peer(&mut self, conn: i64) -> Result<String, String> {
        SOCKETS.with(|s| {
            let s = s.borrow();
            let found = s.conns.get(&conn).ok_or_else(|| "it is closed".to_string())?;
            let addr = found.peer_addr().map_err(|_| other_end_closed())?;
            Ok(addr.ip().to_string())
        })
    }

    fn accept(&mut self, listener: i64) -> Result<Option<i64>, String> {
        let socket = SOCKETS.with(|s| {
            let s = s.borrow();
            let found = s.listeners.get(&listener);
            found.map(|l| l.try_clone()).transpose().map_err(|e| why_not(&e))
        })?;
        let Some(socket) = socket else {
            return Err("it is closed".to_string());
        };
        socket.set_nonblocking(true).map_err(|e| why_not(&e))?;
        let taken = match socket.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(None),
            Err(e) => return Err(why_not(&e)),
        };
        // the connection itself blocks again, which is what a fiber holding
        // one wants: it has work to do and nothing to wait for
        taken.set_nonblocking(false).map_err(|e| why_not(&e))?;
        SOCKETS.with(|s| {
            let mut s = s.borrow_mut();
            let handle = s.hand();
            s.conns.insert(handle, taken);
            Ok(Some(handle))
        })
    }

    fn accept_waiting(&mut self, listener: i64) -> Result<i64, String> {
        let socket = SOCKETS.with(|s| {
            let s = s.borrow();
            let found = s.listeners.get(&listener);
            found.map(|l| l.try_clone()).transpose().map_err(|e| why_not(&e))
        })?;
        let Some(socket) = socket else {
            return Err("it is closed".to_string());
        };
        socket.set_nonblocking(false).map_err(|e| why_not(&e))?;
        let (taken, _) = socket.accept().map_err(|e| why_not(&e))?;
        SOCKETS.with(|s| {
            let mut s = s.borrow_mut();
            let handle = s.hand();
            s.conns.insert(handle, taken);
            Ok(handle)
        })
    }

    #[cfg(unix)]
    fn await_sockets(&mut self, on: &[(i64, bool)], ms: Option<u64>) -> Option<Vec<bool>> {
        use std::os::fd::AsRawFd;
        let mut waited: Vec<libc::pollfd> = SOCKETS.with(|s| {
            let s = s.borrow();
            on.iter()
                .map(|(h, writing)| {
                    let listener = s.listeners.get(h).map(|l| l.as_raw_fd());
                    let fd = listener.or_else(|| s.conns.get(h).map(|c| c.as_raw_fd()));
                    let events = if *writing { libc::POLLOUT } else { libc::POLLIN };
                    // A handle that names nothing is asked about as -1, which
                    // poll passes over; its fiber is woken below to be told so.
                    libc::pollfd { fd: fd.unwrap_or(-1), events, revents: 0 }
                })
                .collect()
        });
        // A handle that names nothing has nothing to wait for, and with no
        // fiber on the clock poll would wait on it for good.
        let gone = waited.iter().any(|w| w.fd < 0);
        let wait = if gone { 0 } else { ms.map_or(-1, |ms| ms.min(i32::MAX as u64) as i32) };
        loop {
            // SAFETY: `waited` is a live slice of pollfd for the whole call,
            // and its length is the count passed.
            let n = unsafe { libc::poll(waited.as_mut_ptr(), waited.len() as libc::nfds_t, wait) };
            let interrupted =
                std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted;
            if n >= 0 || !interrupted {
                break;
            }
        }
        Some(waited.iter().map(|w| w.fd < 0 || w.revents != 0).collect())
    }

    fn readable(&mut self, conn: i64) -> Result<bool, String> {
        let stream = SOCKETS.with(|s| {
            let s = s.borrow();
            let found = s.conns.get(&conn);
            found.map(|c| c.try_clone()).transpose().map_err(|e| why_not(&e))
        })?;
        let Some(stream) = stream else {
            return Err("it is closed".to_string());
        };
        stream.set_nonblocking(true).map_err(|e| why_not(&e))?;
        let peeked = stream.peek(&mut [0u8; 1]);
        stream.set_nonblocking(false).map_err(|e| why_not(&e))?;
        match peeked {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(false),
            Err(_) => Ok(true),
        }
    }

    /// One read of what has arrived. An HTTP request that spans packets is
    /// the caller's problem to notice, which is what content-length is for.
    fn receive(&mut self, conn: i64) -> Result<String, String> {
        let raw = self.receive_bytes(conn)?;
        Ok(String::from_utf8_lossy(&raw).into_owned())
    }

    /// Where a name has several addresses, the reason is the last one's. The
    /// connect, and then each read and write, waits on the peer for
    /// `net_wait` seconds and no longer, as native code does (#2528).
    fn dial(&mut self, host: &str, port: i64) -> Result<i64, String> {
        use std::net::ToSocketAddrs;
        let port = u16::try_from(port)
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| "there is no such port".to_string())?;
        let wait = std::time::Duration::from_secs(net_wait());
        let addrs = (host, port)
            .to_socket_addrs()
            .map_err(|_| "no address is known for that name".to_string())?;
        let mut why = "no address is known for that name".to_string();
        let mut taken = None;
        for at in addrs {
            match std::net::TcpStream::connect_timeout(&at, wait) {
                Ok(stream) => {
                    taken = Some(stream);
                    break;
                }
                Err(e) if waited_out(&e) => why = no_answer(),
                Err(e) => why = why_not(&e),
            }
        }
        let Some(stream) = taken else { return Err(why) };
        stream.set_read_timeout(Some(wait)).map_err(|e| why_not(&e))?;
        stream.set_write_timeout(Some(wait)).map_err(|e| why_not(&e))?;
        SOCKETS.with(|s| {
            let mut s = s.borrow_mut();
            let handle = s.hand();
            s.conns.insert(handle, stream);
            Ok(handle)
        })
    }

    /// The handshake checks the certificate against the machine's trusted
    /// roots, which `SSL_CERT_FILE` replaces, as OpenSSL reads them for
    /// native code. The reason is nothing from the TLS library, so both
    /// engines word a refusal alike.
    #[cfg(not(target_arch = "wasm32"))]
    fn secure(&mut self, conn: i64, host: &str) -> Result<i64, String> {
        let refused = || "the secure handshake failed".to_string();
        let stream = SOCKETS.with(|s| s.borrow().conns.get(&conn).map(|c| c.try_clone()));
        let Some(Ok(mut stream)) = stream else {
            return Err("it is closed".to_string());
        };
        let mut roots = rustls::RootCertStore::empty();
        for cert in rustls_native_certs::load_native_certs().certs {
            let _ = roots.add(cert);
        }
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| refused())?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name =
            rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|_| refused())?;
        let mut tls = rustls::ClientConnection::new(std::sync::Arc::new(config), name)
            .map_err(|_| refused())?;
        while tls.is_handshaking() {
            tls.complete_io(&mut stream).map_err(|_| refused())?;
        }
        SOCKETS.with(|s| s.borrow_mut().secured.insert(conn, tls));
        Ok(conn)
    }

    fn receive_bytes(&mut self, conn: i64) -> Result<Vec<u8>, String> {
        use std::io::Read;
        let mut buffer = [0u8; 65536];
        // A peer that closes without TLS's goodbye reads as the end, as a
        // plain socket's close does and as OpenSSL reads it natively.
        if let Some(read) = through_tls(conn, |tls| tls.read(&mut buffer)) {
            let read = match read? {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => 0,
                Err(e) if waited_out(&e) => return Err(no_answer()),
                Err(e) => return Err(why_not(&e)),
            };
            return Ok(buffer[..read].to_vec());
        }
        let mut stream = SOCKETS.with(|s| {
            let s = s.borrow();
            let found = s.conns.get(&conn);
            found.map(|c| c.try_clone()).transpose().map_err(|e| why_not(&e))
        })?;
        let Some(stream) = stream.as_mut() else {
            return Err("it is closed".to_string());
        };
        let read = stream.read(&mut buffer).map_err(|e| {
            if waited_out(&e) {
                no_answer()
            } else {
                why_not(&e)
            }
        })?;
        Ok(buffer[..read].to_vec())
    }

    fn send(&mut self, conn: i64, text: &str) -> Result<(), String> {
        send_raw(conn, text.as_bytes())
    }

    fn send_bytes(&mut self, conn: i64, raw: &[u8]) -> Result<(), String> {
        send_raw(conn, raw)
    }

    #[cfg(unix)]
    fn send_some(&mut self, conn: i64, raw: &[u8]) -> Result<Option<usize>, String> {
        send_some_raw(conn, raw)
    }

    fn close_socket(&mut self, handle: i64) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use std::io::Write;
            let _ = through_tls(handle, |tls| {
                tls.conn.send_close_notify();
                tls.flush()
            });
            SOCKETS.with(|s| s.borrow_mut().secured.remove(&handle));
        }
        SOCKETS.with(|s| {
            let mut s = s.borrow_mut();
            s.conns.remove(&handle);
            s.listeners.remove(&handle);
        });
        Ok(())
    }

    fn write(&mut self, text: &str) {
        use std::io::Write;
        out(text, b"");
        let _ = std::io::stdout().flush();
    }

    fn write_err(&mut self, text: &str) {
        use std::io::Write;
        eprint!("{text}");
        let _ = std::io::stderr().flush();
    }

    fn env(&mut self, name: &str) -> Option<String> {
        if name == "KANSO_SEED" {
            self.used_seed = true;
            if let Some(seed) = &self.seed_env {
                return Some(seed.clone());
            }
        }
        std::env::var(name).ok()
    }

    fn exists(&mut self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }

    fn is_dir(&mut self, path: &str) -> bool {
        std::path::Path::new(path).is_dir()
    }

    fn now(&mut self) -> i64 {
        if let Some(now) = self.virtual_now {
            return now;
        }
        pinned_now().unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0)
        })
    }

    fn list_dir(&mut self, path: &str) -> Result<Option<Vec<String>>, String> {
        let entries = match std::fs::read_dir(path) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(why_not(&e)),
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        Ok(Some(names))
    }

    fn sleep(&mut self, ms: u64) {
        if let Some(now) = self.virtual_now.as_mut() {
            *now = now.saturating_add(i64::try_from(ms).unwrap_or(i64::MAX));
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }

    fn virtual_time(&self) -> bool {
        self.virtual_now.is_some()
    }

    fn random(&mut self, n: u64) -> u64 {
        self.used_seed = true;
        self.rng.below(n)
    }

    #[cfg(unix)]
    fn random_bytes(&mut self, n: usize) -> Result<Vec<u8>, String> {
        os_entropy(n)
    }

    fn args(&mut self) -> Vec<String> {
        self.program_args.clone()
    }

    fn stdin(&mut self) -> Result<String, String> {
        use std::io::Read;
        let mut buffer = String::new();
        std::io::stdin().read_to_string(&mut buffer).map_err(|e| why_not(&e))?;
        Ok(buffer)
    }

    fn read_line(&mut self) -> Result<Option<String>, String> {
        use std::io::{BufRead, Write};
        let _ = std::io::stdout().flush();
        let mut raw = Vec::new();
        // A stream that fails is a stream that has ended, as it is for the
        // native runtime's stdio: a closed descriptor reads as the end of
        // the input on both.
        match std::io::stdin().lock().read_until(b'\n', &mut raw) {
            Ok(0) | Err(_) => Ok(None),
            Ok(_) => line_text(raw).map(Some),
        }
    }

    fn modified(&mut self, path: &str) -> Result<Option<i64>, String> {
        modified_millis(path)
    }

    fn read_file(&mut self, path: &str) -> Result<Option<String>, String> {
        read_file_text(path)
    }

    fn read_bytes(&mut self, path: &str) -> Result<Option<Vec<u8>>, String> {
        read_file_bytes(path)
    }

    fn run(&mut self, cmd: &str, args: &[String]) -> Result<(i64, String, String), String> {
        let done = std::process::Command::new(cmd).args(args).output().map_err(|e| why_not(&e))?;
        // a process killed by a signal carries no status of its own; 128 plus
        // the signal is what a shell reports, and a caller comparing against
        // zero gets the same answer either way
        let status = done.status.code().map_or(128, i64::from);
        let out = String::from_utf8_lossy(&done.stdout).into_owned();
        let errs = String::from_utf8_lossy(&done.stderr).into_owned();
        Ok((status, out, errs))
    }

    fn make_dir(&mut self, path: &str) -> Result<(), String> {
        std::fs::create_dir_all(path).map_err(|e| why_not(&e))
    }

    fn write_file(&mut self, path: &str, content: &str) -> Result<(), String> {
        std::fs::write(path, content).map_err(|e| why_not(&e))
    }

    fn write_bytes(&mut self, path: &str, raw: &[u8]) -> Result<(), String> {
        std::fs::write(path, raw).map_err(|e| why_not(&e))
    }
}

/// The system's reason in words that are the same on every host, where its
/// own text changes with the libc. The runtime's `k_refused_by` holds the same
/// list.
pub fn why_not(e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::PermissionDenied => "permission denied",
        ErrorKind::NotFound => "there is nothing of that name",
        ErrorKind::IsADirectory => "it is a directory",
        ErrorKind::NotADirectory => "it is not a directory",
        ErrorKind::AlreadyExists => "a file of that name is there",
        ErrorKind::StorageFull => "the disk is full",
        ErrorKind::ReadOnlyFilesystem => "the disk is read-only",
        ErrorKind::AddrInUse => "something else is listening there",
        ErrorKind::ConnectionRefused => "it refused the connection",
        ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => "there is no way to reach it",
        ErrorKind::ConnectionReset | ErrorKind::BrokenPipe => "the other end closed it",
        ErrorKind::InvalidData => "the bytes are not text",
        _ => "the system refused",
    }
    .to_string()
}

/// The bytes on a socket, whichever value they came from: a string writes its
/// utf-8, a bytes value writes itself, and the socket sees no difference.
fn send_raw(conn: i64, raw: &[u8]) -> Result<(), String> {
    use std::io::Write;
    if let Some(sent) = through_tls(conn, |tls| tls.write_all(raw).and_then(|()| tls.flush())) {
        return sent?.map_err(|_| other_end_closed());
    }
    let mut stream = SOCKETS.with(|s| {
        let s = s.borrow();
        let found = s.conns.get(&conn);
        found.map(|c| c.try_clone()).transpose().map_err(|e| why_not(&e))
    })?;
    let Some(stream) = stream.as_mut() else {
        return Err("it is closed".to_string());
    };
    stream.write_all(raw).map_err(|_| other_end_closed())?;
    stream.flush().map_err(|_| other_end_closed())
}

/// The most a secured connection is handed at once: one TLS record.
#[cfg(unix)]
const TLS_RECORD: usize = 16384;

/// What a connection takes of `raw` without waiting (`Executor::send_some`).
/// A TLS session writes whole records and has no word for "as much as fits",
/// so it is asked only when the socket says it has room, and handed one
/// record's worth at a time.
#[cfg(unix)]
fn send_some_raw(conn: i64, raw: &[u8]) -> Result<Option<usize>, String> {
    use std::io::Write;
    use std::os::fd::AsRawFd;
    let stream = SOCKETS.with(|s| {
        let s = s.borrow();
        let found = s.conns.get(&conn);
        found.map(|c| c.try_clone()).transpose().map_err(|e| why_not(&e))
    })?;
    let Some(mut stream) = stream else {
        return Err("it is closed".to_string());
    };
    if SOCKETS.with(|s| s.borrow().secured.contains_key(&conn)) {
        let mut room = libc::pollfd { fd: stream.as_raw_fd(), events: libc::POLLOUT, revents: 0 };
        // SAFETY: `room` is one live pollfd for the whole call.
        if unsafe { libc::poll(&mut room, 1, 0) } == 0 {
            return Ok(None);
        }
        let record = &raw[..raw.len().min(TLS_RECORD)];
        return send_raw(conn, record).map(|()| Some(record.len()));
    }
    stream.set_nonblocking(true).map_err(|e| why_not(&e))?;
    let taken = loop {
        match stream.write(raw) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            taken => break taken,
        }
    };
    stream.set_nonblocking(false).map_err(|e| why_not(&e))?;
    match taken {
        Ok(0) if !raw.is_empty() => Err(other_end_closed()),
        Ok(n) => Ok(Some(n)),
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(_) => Err(other_end_closed()),
    }
}

fn other_end_closed() -> String {
    "the other end closed it".to_string()
}

/// Runs `io` on a connection's TLS stream when `net/secured` upgraded it, and
/// answers `None` for a plain one. The session leaves the table while it is
/// in use, so the table is never borrowed across a read that blocks.
#[cfg(not(target_arch = "wasm32"))]
fn through_tls<T>(
    conn: i64,
    io: impl FnOnce(&mut rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>) -> T,
) -> Option<Result<T, String>> {
    let (tls, tcp) = SOCKETS.with(|s| {
        let mut s = s.borrow_mut();
        let tls = s.secured.remove(&conn)?;
        let tcp = s.conns.get(&conn).map(|c| c.try_clone());
        Some((tls, tcp))
    })?;
    let tcp = match tcp {
        Some(Ok(tcp)) => tcp,
        _ => return Some(Err("it is closed".to_string())),
    };
    let mut stream = rustls::StreamOwned::new(tls, tcp);
    let done = io(&mut stream);
    SOCKETS.with(|s| s.borrow_mut().secured.insert(conn, stream.conn));
    Some(Ok(done))
}

#[cfg(target_arch = "wasm32")]
fn through_tls<T>(
    _conn: i64,
    _io: impl FnOnce(&mut std::net::TcpStream) -> T,
) -> Option<Result<T, String>> {
    None
}

/// One line as `read_line` hands it over: the `\n` and a `\r` before it go,
/// and the rest must be text, worded as the native runtime words it.
pub fn line_text(mut raw: Vec<u8>) -> Result<String, String> {
    if raw.last() == Some(&b'\n') {
        raw.pop();
        if raw.last() == Some(&b'\r') {
            raw.pop();
        }
    }
    String::from_utf8(raw).map_err(|_| "the bytes are not text".to_string())
}

/// A file's last-modified time in milliseconds since the epoch, rounded down
/// as the native runtime's integer division rounds a time after the epoch.
/// A path that is not there, or that runs through a file, answers `None`:
/// the two errnos native reads as absence.
pub fn modified_millis(path: &str) -> Result<Option<i64>, String> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(why) if absent(&why) => return Ok(None),
        Err(why) => return Err(why_not(&why)),
    };
    let at = meta.modified().map_err(|e| why_not(&e))?;
    Ok(Some(match at.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => after.as_millis() as i64,
        Err(before) => -(before.duration().as_nanos().div_ceil(1_000_000) as i64),
    }))
}

/// A path whose parent is a file is not there either.
fn absent(why: &std::io::Error) -> bool {
    matches!(why.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory)
}

/// The other reader (ruled 2026-08-29): the same three answers as
/// `read_file_text`, with no test of what the bytes are. There is no
/// `InvalidData` arm because there is nothing the bytes can fail to be.
pub fn read_file_bytes(path: &str) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(raw) => Ok(Some(raw)),
        Err(why) if absent(&why) => Ok(None),
        Err(why) => Err(why_not(&why)),
    }
}

pub fn read_file_text(path: &str) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        // ABSENCE IS DATA, ruled 2026-09-03: "if you know it's possible for
        // them to not be there, you wouldn't use an exception". A file that is
        // not there is the one outcome a caller can anticipate, so it answers
        // `None` here and `file_not_found` in the language. Every other kind
        // stays a failure, because none of them is part of reading's ordinary
        // vocabulary.
        Err(why) if absent(&why) => Ok(None),
        Err(why) => Err(why_not(&why)),
    }
}

#[derive(Default)]
pub struct ScriptedExecutor {
    pub transcript: Vec<String>,
    pub script_args: Vec<String>,
    pub script_stdin: String,
    pub files: Map<String, String>,
    pub rng: Rng,
}

impl Executor for ScriptedExecutor {
    fn print(&mut self, text: &str) {
        self.transcript.push(format!("print {text:?}"));
    }

    fn write(&mut self, text: &str) {
        self.transcript.push(format!("write {text:?}"));
    }

    fn write_err(&mut self, text: &str) {
        self.transcript.push(format!("write_err {text:?}"));
    }

    fn env(&mut self, name: &str) -> Option<String> {
        self.transcript.push(format!("env {name:?}"));
        None
    }

    fn is_dir(&mut self, path: &str) -> bool {
        self.transcript.push(format!("is_dir {path:?}"));
        std::path::Path::new(path).is_dir()
    }

    fn exists(&mut self, path: &str) -> bool {
        self.transcript.push(format!("exists {path:?}"));
        false
    }

    fn now(&mut self) -> i64 {
        self.transcript.push("now".to_string());
        0
    }

    fn list_dir(&mut self, path: &str) -> Result<Option<Vec<String>>, String> {
        self.transcript.push(format!("list_dir {path:?}"));
        Ok(Some(Vec::new()))
    }

    fn random(&mut self, n: u64) -> u64 {
        self.rng.below(n)
    }

    /// Zeros, so a transcript is a function of its script.
    fn random_bytes(&mut self, n: usize) -> Result<Vec<u8>, String> {
        self.transcript.push(format!("random_bytes {n}"));
        Ok(vec![0; n])
    }

    fn args(&mut self) -> Vec<String> {
        self.script_args.clone()
    }

    fn stdin(&mut self) -> Result<String, String> {
        Ok(self.script_stdin.clone())
    }

    fn read_line(&mut self) -> Result<Option<String>, String> {
        if self.script_stdin.is_empty() {
            return Ok(None);
        }
        let end = self.script_stdin.find('\n').map_or(self.script_stdin.len(), |at| at + 1);
        let line: String = self.script_stdin.drain(..end).collect();
        line_text(line.into_bytes()).map(Some)
    }

    fn modified(&mut self, path: &str) -> Result<Option<i64>, String> {
        self.transcript.push(format!("modified {path:?}"));
        Ok(self.files.contains_key(path).then_some(0))
    }

    fn read_file(&mut self, path: &str) -> Result<Option<String>, String> {
        self.transcript.push(format!("read_file {path:?}"));
        Ok(self.files.get(path).cloned())
    }

    fn read_bytes(&mut self, path: &str) -> Result<Option<Vec<u8>>, String> {
        self.transcript.push(format!("read_bytes {path:?}"));
        Ok(self.files.get(path).map(|text| text.as_bytes().to_vec()))
    }

    fn run(&mut self, cmd: &str, args: &[String]) -> Result<(i64, String, String), String> {
        self.transcript.push(format!("run {cmd:?} {args:?}"));
        Ok((0, String::new(), String::new()))
    }

    fn make_dir(&mut self, path: &str) -> Result<(), String> {
        self.transcript.push(format!("make_dir {path:?}"));
        Ok(())
    }

    fn write_file(&mut self, path: &str, content: &str) -> Result<(), String> {
        self.transcript.push(format!("write_file {path:?} {content:?}"));
        Ok(())
    }

    fn write_bytes(&mut self, path: &str, raw: &[u8]) -> Result<(), String> {
        self.transcript.push(format!("write_file {path:?} {} bytes", raw.len()));
        Ok(())
    }
}

/// How long a connection out waits on its peer, in seconds, as native code
/// reads it: `KANSO_NET_WAIT`, or 30 (#2528).
fn net_wait() -> u64 {
    std::env::var("KANSO_NET_WAIT")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(30)
}

/// Whether a read failed because the peer said nothing for the whole wait.
fn waited_out(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)
}

/// The err a read that waited out says, in the words native code uses.
fn no_answer() -> String {
    format!("no answer within {} seconds", net_wait())
}
