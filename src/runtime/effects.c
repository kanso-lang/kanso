static long long k_fork_kid(KValue cmd, KValue argv_list);
static KValue k_kill_kid(KValue handle);

static KValue k_mkdesc(long long dtag, KValue x, KValue y) {
    KDesc* d = k_alloc(sizeof(KDesc));
    d->dtag = dtag; d->x = x; d->y = y;
    KValue v; v.tag = K_DESC; v.payload = k_ptr(d); return v;
}

KValue k_desc_print(KValue text) {
    if (!k_not_failure(text)) return text;
    if (text.tag != K_STR) k_die("print takes a string; interpolate instead");
    return k_mkdesc(0, text, k_none());
}

KValue k_desc_args(void) { return k_mkdesc(2, k_none(), k_none()); }
/* The box built by hand (ruled 2026-09-15). Nothing about it is deferred, so
   it is built holding what it was handed, value or err, and running it hands
   that over. An err arrives as content, never as a failure to propagate. */
KValue k_settled(KValue v) { return k_mkdesc(31, v, k_none()); }
/* an err out of its box goes back into one, and a failure is a box already
   (#2087) */
KValue k_b_effect(KValue v) {
    if (v.tag == K_ERRV || v.tag == K_ERR) { v.tag = K_ERR; return v; }
    return k_settled(v);
}
KValue k_desc_stdin(void) { return k_mkdesc(3, k_none(), k_none()); }
/* The next line of standard input, or done at its end (ruled 2026-10-13). */
KValue k_desc_read_line(void) { return k_mkdesc(32, k_none(), k_none()); }
KValue k_desc_now(void) { return k_mkdesc(16, k_none(), k_none()); }

KValue k_b_read_file(KValue path) {
    if (!k_not_failure(path)) return path;
    if (path.tag != K_STR) k_die("read_file takes a path string");
    return k_mkdesc(4, path, k_none());
}

/* The other reader, per the 2026-08-29 ruling: `read_file` is text and
   refuses bytes that are not, `read_bytes` hands the bytes back as they are.
   Rust ships fs::read beside fs::read_to_string and Go os.ReadFile beside an
   explicit conversion; two readers, each naming what it reads. */
KValue k_b_read_bytes(KValue path) {
    if (!k_not_failure(path)) return path;
    if (path.tag != K_STR) k_die("read_bytes takes a path string");
    return k_mkdesc(30, path, k_none());
}

/* n bytes from the operating system's secure source (#2298). `random` is a
   seeded stream that KANSO_SEED replays; these bytes are for salts and tokens,
   so nothing replays them. */
KValue k_b_random_bytes(KValue n) {
    if (!k_not_failure(n)) return n;
    if (n.tag != K_INT || n.payload < 0) k_die_got("random_bytes takes a count (an int)", n);
    return k_mkdesc(40, n, k_none());
}

/* getentropy(3) hands out at most 256 bytes a call, on glibc, wasi-libc and
   the BSDs alike; under WASI it is the host's random_get, which the page
   answers with crypto.getRandomValues. macOS has arc4random_buf, which has no
   limit and cannot fail. */
/* How long an open file says it is, or -1 when it cannot say. A pipe cannot
   seek. procfs answers 0 for a file that has bytes, so 0 is read below as
   not knowing either. */
static long k_told_size(FILE* fh) {
    if (fseek(fh, 0, SEEK_END) != 0) return -1;
    long size = ftell(fh);
    fseek(fh, 0, SEEK_SET);
    return size;
}

/* A file open for reading, or NULL with errno saying why. fopen opens a
   directory and only the read fails, so a directory is refused here as the
   interpreter refuses it. read_file used to ask for as many bytes as a
   directory reports, and read_bytes to answer none. */
static FILE* k_open_file(const char* path) {
    struct stat st;
    FILE* fh = fopen(path, "rb");
    if (!fh) return NULL;
    if (fstat(fileno(fh), &st) == 0 && S_ISDIR(st.st_mode)) {
        fclose(fh);
        errno = EISDIR;
        return NULL;
    }
    return fh;
}

/* A path whose parent is a file is not there either. */
static int k_absent(void) {
    return errno == ENOENT || errno == ENOTDIR;
}

static KValue k_unreadable(KValue path) {
    return k_err(k_concat(k_concat(k_str("cannot read "), path), k_str(": unreadable")), NULL);
}

/* Every byte of a file that could not say how long it is, in a buffer the
   caller frees: read until the file ends, with the room doubling when it
   runs out. Until #2435 both readers read exactly the size they were told,
   so a pipe or a procfs file read as nothing where the interpreter read all
   of it, and a pipe's -1 went to fread as a count. */
static __attribute__((noinline, cold)) char* k_read_unsized(FILE* fh, size_t* got) {
    size_t room = 4096;
    char* data = malloc(room);
    size_t n = 0;
    for (;;) {
        n += fread(data + n, 1, room - n, fh);
        if (n < room) break;
        room *= 2;
        data = realloc(data, room);
    }
    *got = n;
    return data;
}

static int k_entropy(unsigned char* at, long long n) {
#ifdef __APPLE__
    arc4random_buf(at, (size_t)n);
    return 0;
#else
    while (n > 0) {
        size_t k = n < 256 ? (size_t)n : 256;
        if (getentropy(at, k)) return -1;
        at += k;
        n -= (long long)k;
    }
    return 0;
#endif
}

/* argv is a kanso list of strings; the description carries it whole so the
   process is not started until the description runs. */
/* Sockets and running children live for the process. A program holds a
   handle — a small number counted from one, the same number the interpreter
   hands out, so a program that prints one reads the same on both engines. */
#define K_KIDS 64
/* A listener's queue of callers not yet accepted is as long as the system
   allows. A server's callers arrive in bursts, and one the queue has no
   room for waits a second or more to try again. wasi's headers name no
   length. */
#ifndef SOMAXCONN
#define SOMAXCONN 128
#endif
/* An open socket remembers the handle that owns it, and 0 says the slot is
   free. `tls` is the OpenSSL session of a connection `net/secured` upgraded,
   and NULL for a plain one. The table starts at K_SOCKETS_FIRST slots and
   doubles when every one is taken: a server holds a socket for each client
   connected at that moment, and how many that may be is the system's to say,
   through its limit on open files. */
#define K_SOCKETS_FIRST 64
typedef struct { long long handle; int fd; void* tls; } KSock;
static KSock* k_sockets = NULL;
static long long k_socket_cap = 0;
static struct { int used; pid_t pid; int out; int err; int started;
                char* obuf; long long olen; long long ocap;
                char* ebuf; long long elen; long long ecap; } k_kids[K_KIDS];

/* A child that could not be executed and a child that ran and answered 127
   are different answers, and an exit status cannot tell them apart: 127 is
   what a shell reports for not-found, and it is also a status a program may
   choose. So the child keeps a pipe the exec closes for it — nothing arrives
   and the parent reads end-of-file — and writes its errno through when exec
   comes back instead. Bytes on that pipe are the only evidence that the
   command never started. */
static int k_exec_pipe(int fds[2]) {
    if (pipe(fds)) return -1;
    fcntl(fds[1], F_SETFD, fcntl(fds[1], F_GETFD, 0) | FD_CLOEXEC);
    return 0;
}

static void k_exec_failed(int wfd) {
    int why = errno;
    ssize_t wrote = write(wfd, &why, sizeof why);
    (void)wrote;
}

static int k_started(int rfd) {
    int why = 0;
    ssize_t got = read(rfd, &why, sizeof why);
    close(rfd);
    return got <= 0;
}
static long long k_handles = 0;

/* A handle names its slot by the remainder it leaves, so a new one has to
   land on a slot nobody is using. Counting how many have ever been taken is
   not the same question: it made a program's sixty-fourth socket or process
   fail however many it had already closed, and say "at once" about a table
   holding nothing. A server answering requests spends two of them a turn.
   Sockets and children count from the one `k_handles`. */
static int k_kid_free(long long slot);

static long long k_kid_handle(void) {
    for (long long i = 1; i <= K_KIDS; i++) {
        long long cand = k_handles + i;
        if (k_kid_free(cand % K_KIDS)) {
            k_handles = cand;
            return cand;
        }
    }
    return -1;
}

/* Twice the slots, each open socket moved to where its handle now points.
   Two handles that left different remainders by the old size leave different
   ones by twice it, so no two land together. */
static __attribute__((noinline, cold)) void k_more_sockets(void) {
    long long cap = k_socket_cap ? k_socket_cap * 2 : K_SOCKETS_FIRST;
    KSock* grown = calloc((size_t)cap, sizeof(KSock));
    if (!grown) { fputs("out of memory\n", stderr); exit(1); }
    for (long long i = 0; i < k_socket_cap; i++)
        if (k_sockets[i].handle) grown[k_sockets[i].handle % cap] = k_sockets[i];
    free(k_sockets);
    k_sockets = grown;
    k_socket_cap = cap;
}

/* The slot a handle owns, or NULL for a handle that owns none: one never
   given, or one closed, whose slot a later socket may have taken since. */
/* Kept out of line, with the two functions that take and grow the table.
   Folded into `k_exec`, which every effect a program runs passes through,
   the lookup made that function dearer for a program that touches no
   socket: deepbench, which opens none, retired 1.3 million more. */
static __attribute__((noinline)) KSock* k_sock(long long h) {
    if (h <= 0 || !k_socket_cap) return NULL;
    KSock* at = &k_sockets[h % k_socket_cap];
    return at->handle == h ? at : NULL;
}

static __attribute__((noinline)) long long k_hold_socket(int fd) {
    for (;;) {
        for (long long i = 1; i <= k_socket_cap; i++) {
            long long cand = k_handles + i;
            KSock* at = &k_sockets[cand % k_socket_cap];
            if (at->handle) continue;
            at->handle = cand;
            at->fd = fd;
            at->tls = NULL;
            k_handles = cand;
            return cand;
        }
        k_more_sockets();
    }
}

static int k_socket_of(long long h) {
    KSock* at = k_sock(h);
    return at ? at->fd : -1;
}

KValue k_b_listen(KValue port) {
    if (!k_not_failure(port)) return port;
    if (port.tag != K_INT) k_die("listen takes a port number");
    return k_mkdesc(20, port, k_none());
}

/* Port 0 asks the operating system for a free one, and this reads back what it
   gave. Without it a caller binds 0, reads the port from a listener it then
   drops, and hands the number to something that binds it again — anything that
   binds in that gap takes it. */
KValue k_b_net_port(KValue listener) {
    if (!k_not_failure(listener)) return listener;
    if (listener.tag != K_INT) k_die("port takes a listener");
    return k_mkdesc(28, listener, k_none());
}

/* The address of the machine at the other end of a connection, which a
   server reads to tell one client from another. */
KValue k_b_net_peer(KValue conn) {
    if (!k_not_failure(conn)) return conn;
    if (conn.tag != K_INT) k_die("peer takes a connection");
    return k_mkdesc(41, conn, k_none());
}

KValue k_b_accept(KValue listener) {
    if (!k_not_failure(listener)) return listener;
    if (listener.tag != K_INT) k_die("accept takes a listener");
    return k_mkdesc(21, listener, k_none());
}

KValue k_b_net_read(KValue conn) {
    if (!k_not_failure(conn)) return conn;
    if (conn.tag != K_INT) k_die("net_read takes a connection");
    return k_mkdesc(22, conn, k_none());
}

KValue k_b_net_read_bytes(KValue conn) {
    if (!k_not_failure(conn)) return conn;
    if (conn.tag != K_INT) k_die("net_read_bytes takes a connection");
    return k_mkdesc(35, conn, k_none());
}

KValue k_b_dial(KValue host, KValue port) {
    if (__builtin_expect(!k_not_failure(host) || !k_not_failure(port), 0)) return k_failed2(host, port);
    if (host.tag != K_STR || port.tag != K_INT) k_die("dial takes a host string and a port number");
    return k_mkdesc(34, host, port);
}

KValue k_b_net_secure(KValue conn, KValue host) {
    if (__builtin_expect(!k_not_failure(conn) || !k_not_failure(host), 0)) return k_failed2(conn, host);
    if (conn.tag != K_INT || host.tag != K_STR) k_die("net_secure takes a connection and a host string");
    return k_mkdesc(36, conn, host);
}

KValue k_b_net_write(KValue conn, KValue text) {
    if (__builtin_expect(!k_not_failure(conn) || !k_not_failure(text), 0)) return k_failed2(conn, text);
    if (conn.tag != K_INT || (text.tag != K_STR && text.tag != K_BYTES))
        k_die("net_write takes a connection and a string");
    return k_mkdesc(23, conn, text);
}

KValue k_b_net_close(KValue handle) {
    if (!k_not_failure(handle)) return handle;
    if (handle.tag != K_INT) k_die("net_close takes a listener or a connection");
    return k_mkdesc(24, handle, k_none());
}

/* Pools (#2264): up to `cap` values that fibers share, taken out and given
   back. A value given is copied into storage the pool owns, malloc'd and
   outside every arena, so no rewind of the giver's beat reaches it; a take
   copies it back into the taker's arena and frees the pool's copy. Nothing
   in an arena ever points into a pool, so no carry walk meets its storage.
   A take answers the value given last, the order the interpreter keeps. */
typedef struct {
    long long cap;
    long long n;
    KValue* items;
    KCarryBuf** bufs;
} KPool;
static KPool* k_pools = NULL;
static long long k_npools = 0;
static long long k_pools_cap = 0;
/* Set by a take or give that went through, so the scheduler tries again the
   fibers parked on a pool; and set by the scheduler when every fiber is
   parked, so each parked operation answers that it never will. */
static int k_pool_moved = 0;
static int k_pool_failing = 0;
#define K_PARKED (~0ULL)

static KValue k_pool_stuck(int giving) {
    return k_err(k_str(giving ? "a give to a full pool that no fiber is left to take from"
                              : "a take from an empty pool that no fiber is left to give to"),
                 NULL);
}

static KPool* k_pool_at(KValue handle) {
    if (handle.tag != K_INT || handle.payload < 0 || handle.payload >= k_npools) return NULL;
    return &k_pools[handle.payload];
}

static KValue k_pool_make(KValue n) {
    if (n.payload < 1) return k_err(k_str("a pool holds at least one value"), NULL);
    if (k_npools == k_pools_cap) {
        k_pools_cap = k_pools_cap ? 2 * k_pools_cap : 4;
        k_pools = realloc(k_pools, sizeof(KPool) * (size_t)k_pools_cap);
        if (!k_pools) k_die("out of memory making a pool");
    }
    KPool* pool = &k_pools[k_npools];
    pool->cap = n.payload;
    pool->n = 0;
    pool->items = malloc(sizeof(KValue) * (size_t)n.payload);
    pool->bufs = malloc(sizeof(KCarryBuf*) * (size_t)n.payload);
    if (!pool->items || !pool->bufs) k_die("out of memory making a pool");
    return k_int(k_npools++);
}

/* The value, or a scalar with no storage, as the pool will hold it. */
static KValue k_pool_kept(KValue v, KCarryBuf** held) {
    *held = NULL;
    if (!k_is_heap(v.tag)) return v;
    KMark none = { NULL, NULL, 0 };
    k_ptrmap_begin(&k_copy_seen);
    k_copy_seen_live = 0;
    size_t need = k_copy_size(v, &none);
    KCarryBuf* buf = malloc(sizeof(KCarryBuf));
    if (!buf) k_die("out of memory giving to a pool");
    buf->data = malloc(need ? need : 16);
    if (!buf->data) k_die("out of memory giving to a pool");
    buf->cap = need ? need : 16;
    buf->used = 0;
    KCopy cp = { buf, &none, 0, 0, 0, 1 };
    k_ptrmap_begin(&k_copy_map);
    k_copy_map_live = 0;
    *held = buf;
    return k_deep_copy(v, &cp);
}

/* The pool's copy, copied into the taker's arena; the pool's storage goes. */
static KValue k_pool_handed(KValue v, KCarryBuf* held) {
    if (!held) return v;
    KMark none = { NULL, NULL, 0 };
    KCopy cp = { NULL, &none, 1, 0, 0 };
    k_ptrmap_begin(&k_copy_map);
    k_copy_map_live = 0;
    KValue out = k_deep_copy(v, &cp);
    free(held->data);
    free(held);
    return out;
}

/* The value a take answers, or K_NOTHING's stand-in: `*waits` set while the
   pool is empty. */
static KValue k_pool_take(KValue handle, int* waits) {
    *waits = 0;
    KPool* pool = k_pool_at(handle);
    if (!pool) return k_err(k_str("that is not a pool"), NULL);
    if (pool->n == 0) {
        *waits = 1;
        return k_none();
    }
    pool->n--;
    k_pool_moved = 1;
    return k_pool_handed(pool->items[pool->n], pool->bufs[pool->n]);
}

static KValue k_pool_give(KValue handle, KValue v, int* waits) {
    *waits = 0;
    KPool* pool = k_pool_at(handle);
    if (!pool) return k_err(k_str("that is not a pool"), NULL);
    if (pool->n >= pool->cap) {
        *waits = 1;
        return k_none();
    }
    pool->items[pool->n] = k_pool_kept(v, &pool->bufs[pool->n]);
    pool->n++;
    k_pool_moved = 1;
    return k_done();
}

KValue k_b_pool_make(KValue n) {
    if (!k_not_failure(n)) return n;
    if (n.tag != K_INT) k_die("a pool's size is a number");
    return k_mkdesc(37, n, k_none());
}

KValue k_b_pool_take(KValue handle) {
    if (!k_not_failure(handle)) return handle;
    if (handle.tag != K_INT) k_die("take takes a pool");
    return k_mkdesc(38, handle, k_none());
}

KValue k_b_pool_give(KValue handle, KValue v) {
    if (!k_not_failure(handle)) return handle;
    if (!k_not_failure(v)) return v;
    if (handle.tag != K_INT) k_die("give takes a pool");
    return k_mkdesc(39, handle, v);
}

KValue k_b_run(KValue cmd, KValue argv) {
    if (__builtin_expect(!k_not_failure(cmd) || !k_not_failure(argv), 0)) return k_failed2(cmd, argv);
    if (cmd.tag != K_STR) k_die("run takes a command string");
    if (cmd.tag == K_STR && argv.tag != K_LIST) k_die("run takes a list of argument strings");
    return k_mkdesc(17, cmd, argv);
}

KValue k_b_start(KValue cmd, KValue argv) {
    if (__builtin_expect(!k_not_failure(cmd) || !k_not_failure(argv), 0)) return k_failed2(cmd, argv);
    if (cmd.tag != K_STR) k_die("start takes a command string");
    if (cmd.tag == K_STR && argv.tag != K_LIST) k_die("start takes a list of argument strings");
    return k_mkdesc(26, cmd, argv);
}

KValue k_b_kill(KValue handle) {
    if (!k_not_failure(handle)) return handle;
    if (handle.tag != K_INT) k_die("kill takes a started process");
    return k_mkdesc(27, handle, k_none());
}

KValue k_b_write(KValue content) {
    if (!k_not_failure(content)) return content;
    if (content.tag != K_STR) k_die("write takes a string");
    return k_mkdesc(11, content, k_none());
}

KValue k_b_write_err(KValue content) {
    if (!k_not_failure(content)) return content;
    if (content.tag != K_STR) k_die("write_err takes a string");
    return k_mkdesc(12, content, k_none());
}

/* A shell keeps eight bits of a status, so `exit 256` would read as success.
   One it cannot carry is refused. */
KValue k_b_exit(KValue status) {
    if (!k_not_failure(status)) return status;
    if (status.tag != K_INT || status.payload < 0 || status.payload > 255)
        k_die_got("exit takes a status from 0 to 255", status);
    return k_mkdesc(43, status, k_none());
}

/* The harness's hole in infectiousness: this is the one builtin that must
   look at a failure rather than propagate it. */
KValue k_b_failed(KValue v) {
    return k_bool(!k_not_failure(v));
}

KValue k_b_env(KValue name) {
    if (!k_not_failure(name)) return name;
    if (name.tag != K_STR) k_die("env takes a string");
    return k_mkdesc(13, name, k_none());
}

KValue k_b_is_dir(KValue path) {
    if (!k_not_failure(path)) return path;
    if (path.tag != K_STR) k_die("is_dir takes a string");
    return k_mkdesc(18, path, k_none());
}

/* When a file last changed, in milliseconds since the epoch, or none for a
   file that is not there, which os/modified names file_not_found the way
   os/read_file names it (ruled 2026-10-13). */
KValue k_b_modified(KValue path) {
    if (!k_not_failure(path)) return path;
    if (path.tag != K_STR) k_die("modified takes a string");
    return k_mkdesc(33, path, k_none());
}

KValue k_b_exists(KValue path) {
    if (!k_not_failure(path)) return path;
    if (path.tag != K_STR) k_die("exists takes a string");
    return k_mkdesc(14, path, k_none());
}

KValue k_b_list_dir(KValue path) {
    if (!k_not_failure(path)) return path;
    if (path.tag != K_STR) k_die("list_dir takes a string");
    return k_mkdesc(15, path, k_none());
}

KValue k_b_make_dir(KValue path) {
    if (!k_not_failure(path)) return path;
    if (path.tag != K_STR) k_die("make_dir takes a path string");
    return k_mkdesc(19, path, k_none());
}

KValue k_b_write_file(KValue path, KValue content) {
    if (__builtin_expect(!k_not_failure(path) || !k_not_failure(content), 0)) return k_failed2(path, content);
    if (path.tag != K_STR || (content.tag != K_STR && content.tag != K_BYTES))
        k_die("write_file takes a path and content strings");
    return k_mkdesc(5, path, content);
}

/* Merge two failures: err + err becomes one err whose reason lists both
   reasons (origin-less: the merge has no single birthplace); a none adds
   nothing to an err; two nones stay none. Mirrors eval.rs exactly. */
/* What an err contributes to a merge: the reasons it already carries when it
   was itself merged, and otherwise itself, whatever shape its reason has. */
static long long k_reason_count(KValue e) {
    KErrBox* box = k_err_box(e);
    if (!box->merged) return 1;
    return k_as_list(box->reason)->len;
}

static long long k_spill_reasons(KValue e, KValue* into, long long at) {
    KErrBox* box = k_err_box(e);
    if (!box->merged) {
        into[at] = box->reason;
        return at + 1;
    }
    KList* held = k_as_list(box->reason);
    for (long long i = 0; i < held->len; i++) into[at + i] = held->items[i];
    return at + held->len;
}

static KValue k_accumulate_failures(KValue l, KValue r) {
    if (l.tag == K_ERR && r.tag == K_ERR) {
        long long n = k_reason_count(l) + k_reason_count(r);
        KValue* items = k_buf(n);
        long long at = k_spill_reasons(l, items, 0);
        k_spill_reasons(r, items, at);
        KValue merged = k_err(k_list_own(items, n), NULL);
        k_err_box(merged)->merged = 1;
        return merged;
    }
    if (l.tag == K_ERR) return l;
    if (r.tag == K_ERR) return r;
    return l;
}

/* a & b: join two descriptions to run with no order between them. Both sides
   are already evaluated; failures accumulate instead of short-circuiting. */
KValue k_desc_join(KValue a, KValue b) {
    int lf = !k_not_failure(a);
    int rf = !k_not_failure(b);
    if (lf && rf) return k_accumulate_failures(a, b);
    if (lf) return a;
    if (rf) return b;
    if (a.tag != K_DESC || b.tag != K_DESC) k_die("a group joins descriptions");
    return k_mkdesc(7, a, b);
}

/* A lazy binding handed on unread arrives as its cell, and is an effect only
   once forced, so each chain word forces what it is given before asking.
   Codegen calls k_bind_settled where inference rules a cell out. */
KValue k_bind_settled(KValue piped, KValue closure) {
    if (piped.tag == K_DESC) return k_mkdesc(6, piped, closure);
    return k_call1(closure, piped);
}

KValue k_maybe_bind(KValue piped, KValue closure) {
    if (piped.tag == K_THUNK) piped = k_force(piped);
    return k_bind_settled(piped, closure);
}

/* k_call1 without its argument guard, for the two callers that have already
   decided about the argument themselves.

   `rescue` is one: k_call1 refuses to hand a failure to a closure — a failure
   propagates instead of entering the body, which is what threads failures
   through a chain for free — and rescue is the step that must get past it. A
   group needs no help; dispatch already routes an err to the arm written for
   it.

   `bind` is the other, and it is there for speed rather than meaning. The
   chain loop tests the yielded value for failure before deciding whether the
   callback runs at all — that test IS the difference between the worded steps
   — so k_call1's copy of it is redundant work on the hottest path in the
   language. Measured: dropping it takes deepbench back under its pre-gavel
   count. */
KValue k_call_decided(KValue f, KValue a) {
    if (!k_not_failure(f)) return f;
    if (f.tag == K_CLOSURE) {
        KClosure* c = (KClosure*)(intptr_t)f.payload;
        if (c->arity < 0) return k_call1(f, a);
        if (c->arity != 1) k_die_arity(c->arity, 1);
        return c->fn(c->env, a);
    }
    return k_call1(f, a);
}

/* What a worded chain step answers once its subject has settled — the whole
   difference between the words of the 2026-08-26 gavel. `bind` (dtag 6) reads
   the value channel and lets a failure past untouched; `rescue` (dtag 29)
   reads the failure channel and lets a value past. The interpreter's
   `worded_step` is the oracle for both. */
static __attribute__((noinline, cold)) KValue k_insisted_step(KValue failure, KValue site);

/* Inlined into the two chain walks (k_exec, k_step), as it was before the
   insisting branch made it big enough for the inliner to decline: out of
   line it cost deepbench 2%. */
static inline __attribute__((always_inline)) KValue k_worded_step(long long dtag, KValue yielded,
                                                                 KValue callee) {
    int failed = !k_not_failure(yielded);
    if (dtag == 29) {
        if (!failed) return yielded;
        /* an insisting form's step holds its site where a rescue holds its
           function, so it builds no closure (k_b_insisted). The branch is
           kept out of line: every chain step passes through here. */
        if (__builtin_expect(callee.tag == K_INT, 0)) return k_insisted_step(yielded, callee);
        return k_call_decided(callee, yielded);
    }
    return failed ? yielded : k_call_decided(callee, yielded);
}

/* An effect defers and becomes a chain node; a value that has already settled
   decides here, which is what makes a word mean the same thing called
   prefix-style outside a chain. */
KValue k_b_bind(KValue subject, KValue callback) {
    if (subject.tag == K_DESC) return k_mkdesc(6, subject, callback);
    if (subject.tag == K_THUNK) return k_b_bind(k_force(subject), callback);
    return k_worded_step(6, subject, callback);
}

/* `rescue` and `annotate` are both a wrapper around their callback on the one
   description shape, so neither needs a description of its own — which
   matters, because both are written at a site and a description's two slots
   are already the subject and the callback. The runtime builds the wrapper
   here instead: a closure over the callback and the site, standing where the
   user's callback would.

   `rescue` needs the site for its licence. The 2026-08-29 gavel's rescue is
   foreign-only, and the 2026-09-15 ruling moved that test from the arm to
   the word: a rescue written in the package that raised the failure hands it
   on without entering the callback. The compare is the raise's package
   against the site's, both the first field of an origin literal, and a
   failure nobody can be held responsible for — merged, or raised by a host
   with no frame — carries no package and passes.

   `annotate` needs it because the err it builds is a raise, and a raise
   records where it happened.

   The site rides as an int payload. It is a static literal the collector
   never owns and never traces, and a raw pointer in a payload is already how
   `k_fnref` carries what it carries. */
static int k_own_failure(KValue failure, const char* site) {
    const char* raiser = k_err_box(failure)->hako;
    return raiser && strcmp(raiser, site) == 0;
}

static K_CLOSCC KValue k_rescue_wrap(void* env, KValue failure) {
    KValue callback = k_env_get(env, 0);
    KValue site = k_env_get(env, 1);
    if (k_own_failure(failure, (const char*)(intptr_t)site.payload)) return failure;
    /* the callback is handed the err out of its box (#2087) */
    KValue unboxed = failure; unboxed.tag = K_ERRV;
    return k_call_decided(callback, unboxed);
}

static K_CLOSCC KValue k_annotate_wrap(void* env, KValue failure) {
    KValue callback = k_env_get(env, 0);
    KValue site = k_env_get(env, 1);
    KValue unboxed = failure; unboxed.tag = K_ERRV;
    return k_b_wrap_err(k_call_decided(callback, unboxed), failure,
                        (const char*)(intptr_t)site.payload);
}

static KValue k_sited_word(KValue subject, KValue callback, const char* origin,
                           K_CLOSCC KValue (*wrap)(void*, KValue)) {
    KValue site; site.tag = K_INT; site.payload = (long long)(intptr_t)origin;
    KValue caps[2]; caps[0] = callback; caps[1] = site;
    if (subject.tag == K_THUNK) subject = k_force(subject);
    KValue wrapped = k_closure(wrap, 1, 2, caps, 0);
    if (subject.tag == K_DESC) return k_mkdesc(29, subject, wrapped);
    return k_worded_step(29, subject, wrapped);
}

KValue k_b_rescue(KValue subject, KValue callback, const char* origin) {
    return k_sited_word(subject, callback, origin, k_rescue_wrap);
}

KValue k_b_annotate(KValue subject, KValue callback, const char* origin) {
    return k_sited_word(subject, callback, origin, k_annotate_wrap);
}

/* An insisting form names its caller's line (ruled on #1975). A failure the
   form's own package raised is pointed at the call that insisted: the trace
   line moves and the package stays, so an arm asking who raised it hears the
   same answer. `site` is the literal "<form's package>\0<caller> at
   <file>:<line>\0". A box carries the site as a rescue step's callee, and
   k_worded_step hands it the failure once the box has run. */
static KValue k_insisted_err(KValue failure, const char* site) {
    if (failure.tag != K_ERR) return failure;
    KErrBox* old = k_err_box(failure);
    if (!old->hako || strcmp(old->hako, site) != 0) return failure;
    KErrBox* box = k_err_box_new(old->reason, site + strlen(site) + 1, old->hako, old->hops,
                                 old->cause, old->merged);
    KValue v; v.tag = K_ERR; v.payload = k_ptr(box); return v;
}

static __attribute__((noinline, cold)) KValue k_insisted_step(KValue failure, KValue site) {
    return k_insisted_err(failure, (const char*)(intptr_t)site.payload);
}

KValue k_b_insisted(KValue answer, const char* site) {
    if (answer.tag != K_DESC) return k_insisted_err(answer, site);
    /* a box that has already settled, as `effect` builds one, is decided
       here: its value passes, and its failure is pointed now */
    KDesc* d = k_as_desc(answer);
    if (d->dtag == 31) {
        if (k_not_failure(d->x)) return answer;
        return k_settled(k_insisted_err(d->x, site));
    }
    KValue s; s.tag = K_INT; s.payload = (long long)(intptr_t)site;
    return k_mkdesc(29, answer, s);
}

/* The work-ahead pool (#1856): the compiler defines it. At the first park it
   forces each constant it lifted out of the work that follows a park; at
   every park it drains the cells the program's functions handed over. */
void k_ahead_pool(int first);

/* Cells a parked sleep carried, waiting for the pool. Each holds a reference
   until the drain lets go of it. */
static KValue* k_ahead_queue = NULL;
static long long k_ahead_queued = 0, k_ahead_room = 0;

/* One piece of pooled work: `run` builds a cell. A death on the way jumps
   back here. The cells table pairs each constant's cell with its ready flag;
   a cell still holding its builder's blackhole was being built when the work
   died, and clearing its flag leaves it unbuilt. A run-time cell the work
   died in is left as it was, unforced, so the read that demands it runs the
   work again and dies where the program as written dies. Answers whether the
   pool may go on. */
static int k_ahead_guard(void (*run)(void*), void* arg, void** cells, long long n) {
#ifdef __wasm__
    (void)run; (void)arg; (void)cells; (void)n;
    return 0;
#else
    int depth = k_beat_depth;
    /* a jump out of pooled work skips the put-backs of the calls it unwinds,
       so the overflow record is put back here (src/deep.rs) */
    const char* deep_site = k_deep_site;
    fflush(stderr);
    int err = dup(2);
    int quiet = open("/dev/null", O_WRONLY);
    if (err >= 0 && quiet >= 0) dup2(quiet, 2);
    int ok = 1;
    k_ahead_pooling = 1;
    if (sigsetjmp(k_ahead_out, 1) == 0) {
        run(arg);
        if (K_COUNTING) k_stat_ahead_forced++;
    } else {
        ok = 0;
        if (K_COUNTING) k_stat_ahead_dropped++;
        for (long long i = 0; i < n; i++) {
            KValue* cell = (KValue*)cells[2 * i];
            char* ready = (char*)cells[2 * i + 1];
            if (*ready && cell->tag == K_THUNK
                && ((KThunk*)cell->payload)->site == K_SITE_BLACKHOLE
                && ((KThunk*)cell->payload)->forced == K_MEMO_NONE) {
                *ready = 0;
            }
        }
        /* the beats the work died inside were never popped; what they held
           died with the work */
        for (int d = K_BEAT_MAX - 1; d >= depth; d--) k_cellreg_end(d);
        k_beat_set_depth(depth);
        k_deep_site = deep_site;
    }
    k_ahead_pooling = 0;
    fflush(stderr);
    if (err >= 0) { dup2(err, 2); close(err); }
    if (quiet >= 0) close(quiet);
    return ok;
#endif
}

static void k_ahead_run_constant(void* force) {
    ((void (*)(void))force)();
}

static void k_ahead_run_cell(void* cell) {
    (void)k_force(*(KValue*)cell);
}

/* One pooled constant: `force` reads it, which builds its cell. */
int k_ahead_try(void (*force)(void), void** cells, long long n) {
    return k_ahead_guard(k_ahead_run_constant, (void*)force, cells, n);
}

/* A parked sleep's cells join the queue in the order the chain names them. */
static __attribute__((unused)) void k_ahead_enqueue(KValue cells) {
    if (cells.tag != K_LIST) return;
    KList* l = (KList*)(intptr_t)cells.payload;
    for (long long i = 0; i < l->len; i++) {
        KValue c = l->items[i];
        if (c.tag != K_THUNK) continue;
        if (k_ahead_queued == k_ahead_room) {
            k_ahead_room = k_ahead_room ? 2 * k_ahead_room : 8;
            k_ahead_queue = (KValue*)realloc(k_ahead_queue, sizeof(KValue) * k_ahead_room);
            if (!k_ahead_queue) { fputs("out of memory\n", stderr); exit(1); }
        }
        ((KThunk*)c.payload)->rc++;
        k_ahead_queue[k_ahead_queued++] = c;
    }
}

/* The compiled pool calls this at every park: each waiting cell is forced in
   the order it joined, under the same try as a constant, and let go of. A
   cell some earlier read already forced costs nothing here. */
void k_ahead_drain(void** cells, long long n) {
    for (long long i = 0; i < k_ahead_queued; i++) {
        KValue c = k_ahead_queue[i];
        KThunk* t = (KThunk*)c.payload;
        if (t->forced != K_MEMO_KEPT) k_ahead_guard(k_ahead_run_cell, &c, cells, n);
        k_thunk_release_cell(t);
    }
    k_ahead_queued = 0;
}

/* A sleep carrying the cells `ahead::pool` bound ahead of its chain. The
   cells ride in the descriptor's second slot, where a plain sleep keeps
   none, and reach the queue only when the sleep parks: a chain that is never
   run hands its work to nobody. */
KValue k_desc_sleep(KValue ms);

KValue k_desc_sleep_pooled(KValue ms, int n, ...) {
    KValue d = k_desc_sleep(ms);
    if (d.tag != K_DESC) return d;
    KValue held[8];
    va_list ap;
    va_start(ap, n);
    for (int i = 0; i < n && i < 8; i++) {
#ifdef __wasm__
        held[i].tag = va_arg(ap, long long);
        held[i].payload = va_arg(ap, long long);
#else
        held[i] = va_arg(ap, KValue);
#endif
    }
    va_end(ap);
    k_as_desc(d)->y = k_mklist(n < 8 ? n : 8, held);
    return d;
}

static long long k_ahead_now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

KValue k_desc_sleep(KValue ms) {
    if (!k_not_failure(ms)) return ms;
    /* a count past a word reads as none at all, as the interpreter reads it */
    if (ms.tag == K_BIG) ms = k_int(0);
    if (ms.tag != K_INT) k_die_got("sleep takes milliseconds (an int)", ms);
    return k_mkdesc(8, ms, k_none());
}

KValue k_desc_random(KValue n) {
    if (!k_not_failure(n)) return n;
    if (n.tag == K_BIG) n = k_int(0);
    if (n.tag != K_INT) k_die_got("random takes a bound (an int)", n);
    return k_mkdesc(9, n, k_none());
}

static KValue k_desc_nil(void) { return k_mkdesc(10, k_none(), k_none()); }

/* SplitMix64, matching the interpreter's Rng. A real run seeds from
   entropy so dice roll differently each time; KANSO_SEED pins the stream,
   which is how the differential lattice and the goldens hold a concurrent
   program's output byte-identical across runs and engines. */
static uint64_t k_rng_state = 0;
static int k_rng_ready = 0;

static void k_rng_seed(void) {
    const char* s = getenv("KANSO_SEED");
    if (s) {
        k_rng_state = strtoull(s, NULL, 10);
    } else {
        struct timespec ts;
        clock_gettime(CLOCK_REALTIME, &ts);
        uint64_t nanos = (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
        k_rng_state = nanos ^ ((uint64_t)getpid() << 32);
    }
    k_rng_ready = 1;
}

static uint64_t k_rng_next(void) {
    if (!k_rng_ready) k_rng_seed();
    k_rng_state += 0x9E3779B97F4A7C15ULL;
    uint64_t z = k_rng_state;
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
    z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
    return z ^ (z >> 31);
}

static long long k_rng_below(long long n) {
    return n <= 0 ? 0 : (long long)(k_rng_next() % (uint64_t)n);
}

/* One step of a fiber: it finished (blocked=0, value set), blocked on a
   `sleep` (blocked=1, ms + cont), or reached a join (blocked=2: `join` holds
   the group, `cont` the work after it, and `hole` the settled node in that
   work the group's result goes into, #2263). Blocking threads the
   continuation up through Bind, so `sleep` may sit anywhere and suspension
   needs no coroutine. Mirrors eval.rs's Step exactly, with one addition the
   interpreter has no use for: blocked=3 is a chain that ran long within its
   step and stopped so the scheduler could reclaim what the links before left
   behind. `cont` is the rest of it, and the scheduler picks the same fiber
   again at once, so nothing about the order of the program changes (#2276).
   blocked=4 is a fiber parked on a pool: a take found it empty, or a give
   found it full. It waits with no deadline until a take or a give moves the
   pool, and `cont` retries the operation (#2264). */
typedef struct {
    int blocked;
    unsigned long long ms;
    KValue cont;
    KValue value;
    KDesc* join;
    KDesc* hole;
} KStep;

static KValue k_schedule(KDesc* join);
static KStep k_step(KDesc* d);
/* Set when an accept found nobody calling or a read found nothing arrived,
   and put down when the scheduler next looks and finds no fiber waiting on a
   socket. While it is down the scheduler has no reason to look. */
static int k_sock_waiting = 0;
static int k_sched_due(void);

static int k_argc_global = 0;
static char** k_argv_global = NULL;

/* TLS for `net/secured` (#2178), through the machine's OpenSSL, opened the
   first time a program secures a connection. Linking libssl would put it in
   every binary's start-up, and most programs never speak TLS. The calls are
   OpenSSL 3's, looked up by name; the numbers are its constants
   (SSL_VERIFY_PEER, SSL_CTRL_SET_TLSEXT_HOSTNAME, TLSEXT_NAMETYPE_host_name).
   The handshake checks the server against the default roots, which
   `SSL_CERT_FILE` replaces, as rustls reads them in the interpreter. */
#ifndef __wasm__
static struct {
    int tried;
    void* ctx;
    void* (*ssl_new)(void*);
    int (*set_fd)(void*, int);
    long (*ctrl)(void*, int, long, void*);
    int (*set1_host)(void*, const char*);
    void* (*get0_param)(void*);
    int (*set1_ip_asc)(void*, const char*);
    int (*connect)(void*);
    int (*read)(void*, void*, int);
    int (*write)(void*, const void*, int);
    int (*pending)(const void*);
    int (*shutdown)(void*);
    void (*free)(void*);
} k_ssl;

static int k_ssl_opened(void) {
    if (k_ssl.tried) return k_ssl.ctx != NULL;
    k_ssl.tried = 1;
    const char* names[] = {"libssl.so.3", "libssl.3.dylib",
                           "/opt/homebrew/opt/openssl@3/lib/libssl.3.dylib",
                           "/usr/local/opt/openssl@3/lib/libssl.3.dylib", NULL};
    void* lib = NULL;
    for (int i = 0; names[i] && !lib; i++) lib = dlopen(names[i], RTLD_NOW);
    if (!lib) return 0;
    void* (*method)(void) = (void* (*)(void))dlsym(lib, "TLS_client_method");
    void* (*ctx_new)(void*) = (void* (*)(void*))dlsym(lib, "SSL_CTX_new");
    int (*roots)(void*) = (int (*)(void*))dlsym(lib, "SSL_CTX_set_default_verify_paths");
    void (*verify)(void*, int, void*) = (void (*)(void*, int, void*))dlsym(lib, "SSL_CTX_set_verify");
    k_ssl.ssl_new = (void* (*)(void*))dlsym(lib, "SSL_new");
    k_ssl.set_fd = (int (*)(void*, int))dlsym(lib, "SSL_set_fd");
    k_ssl.ctrl = (long (*)(void*, int, long, void*))dlsym(lib, "SSL_ctrl");
    k_ssl.set1_host = (int (*)(void*, const char*))dlsym(lib, "SSL_set1_host");
    k_ssl.get0_param = (void* (*)(void*))dlsym(lib, "SSL_get0_param");
    k_ssl.set1_ip_asc = (int (*)(void*, const char*))dlsym(lib, "X509_VERIFY_PARAM_set1_ip_asc");
    k_ssl.connect = (int (*)(void*))dlsym(lib, "SSL_connect");
    k_ssl.read = (int (*)(void*, void*, int))dlsym(lib, "SSL_read");
    k_ssl.write = (int (*)(void*, const void*, int))dlsym(lib, "SSL_write");
    k_ssl.pending = (int (*)(const void*))dlsym(lib, "SSL_pending");
    k_ssl.shutdown = (int (*)(void*))dlsym(lib, "SSL_shutdown");
    k_ssl.free = (void (*)(void*))dlsym(lib, "SSL_free");
    if (!method || !ctx_new || !roots || !verify || !k_ssl.ssl_new || !k_ssl.set_fd
        || !k_ssl.ctrl || !k_ssl.set1_host || !k_ssl.get0_param || !k_ssl.set1_ip_asc
        || !k_ssl.connect || !k_ssl.read || !k_ssl.write || !k_ssl.pending
        || !k_ssl.shutdown || !k_ssl.free)
        return 0;
    void* ctx = ctx_new(method());
    if (!ctx || roots(ctx) != 1) return 0;
    verify(ctx, 1, NULL);
    k_ssl.ctx = ctx;
    return 1;
}

/* The reason names the host and nothing from OpenSSL, so both engines word a
   refusal alike. A host written as an address is checked against the
   certificate's addresses and sent no server name, as rustls does. */
static __attribute__((noinline)) KValue k_secure(long long h, KValue host) {
    const char* name = k_cstr(k_as_str(host));
    char said[512];
    snprintf(said, sizeof said, "cannot secure the connection to %s", name);
    int fd = k_socket_of(h);
    if (fd < 0) return k_err(k_str("that is not a connection"), NULL);
    if (!k_ssl_opened()) return k_err(k_str(said), NULL);
    void* ssl = k_ssl.ssl_new(k_ssl.ctx);
    if (!ssl) return k_err(k_str(said), NULL);
    unsigned char addr[16];
    int literal = inet_pton(AF_INET, name, addr) == 1 || inet_pton(AF_INET6, name, addr) == 1;
    int named = literal ? k_ssl.set1_ip_asc(k_ssl.get0_param(ssl), name)
                        : k_ssl.ctrl(ssl, 55, 0, (void*)name) == 1 && k_ssl.set1_host(ssl, name);
    k_out_settle();
    if (!named || k_ssl.set_fd(ssl, fd) != 1 || k_ssl.connect(ssl) != 1) {
        k_ssl.free(ssl);
        return k_err(k_str(said), NULL);
    }
    k_sock(h)->tls = ssl;
    return k_int(h);
}
#else
static KValue k_secure(long long h, KValue host) {
    (void)h;
    return k_err(k_concat(k_str("cannot secure the connection to "), host), NULL);
}
#endif

/* Bytes from a connection, through its TLS session when it has one. */
static ssize_t k_conn_take(long long h, int fd, char* buf, size_t n) {
#ifndef __wasm__
    KSock* at = k_sock(h);
    void* ssl = at ? at->tls : NULL;
    if (ssl) {
        /* 0 is the peer's goodbye or its close without one, read as the end
           the way a plain socket's close is; below 0 is a failure. */
        int got = k_ssl.read(ssl, buf, (int)n);
        if (got < 0) return -1;
        return got;
    }
#else
    (void)h;
#endif
    return read(fd, buf, n);
}

/* Bytes to a connection, through its TLS session when it has one. A peer
   that has gone makes the write raise SIGPIPE, which ends the program
   without a word, so the signal is ignored for the write: it fails with
   EPIPE instead, and the program gets an err it can rescue. The runtime runs
   one thread, so the handler it sets around the write is its own. */
static ssize_t k_conn_give(long long h, int fd, const char* buf, size_t n) {
#ifndef __wasm__
    KSock* at = k_sock(h);
    void* ssl = at ? at->tls : NULL;
    void (*was)(int) = signal(SIGPIPE, SIG_IGN);
    ssize_t r = ssl ? k_ssl.write(ssl, buf, (int)n) : write(fd, buf, n);
    signal(SIGPIPE, was);
    return r;
#else
    (void)h;
    return write(fd, buf, n);
#endif
}

/* What a connection takes of `n` bytes without waiting: how many, 0 when it
   would take none yet, and -1 when the write failed. A scheduled fiber writes
   this way, so one client that has stopped reading holds its own fiber and no
   other (#2407). A TLS session writes whole records and has no word for "as
   much as fits", so it is asked only when the socket says it has room, and
   handed one record's worth at a time. */
#define K_TLS_RECORD 16384
static ssize_t k_conn_give_some(long long h, int fd, const char* buf, size_t n) {
#ifndef __wasm__
    KSock* at = k_sock(h);
    void* ssl = at ? at->tls : NULL;
    void (*was)(int) = signal(SIGPIPE, SIG_IGN);
    ssize_t r;
    if (ssl) {
        struct pollfd room = { fd, POLLOUT, 0 };
        if (poll(&room, 1, 0) == 0) {
            r = 0;
        } else {
            r = k_ssl.write(ssl, buf, (int)(n < K_TLS_RECORD ? n : K_TLS_RECORD));
            if (r <= 0) r = -1;
        }
    } else {
        /* `send` with MSG_DONTWAIT says this in one call, and would be one
           more name for the loader to find at every program's start, 443
           instructions whether or not the program opens a socket. `fcntl`
           and `write` are here already. */
        int flags = fcntl(fd, F_GETFL, 0);
        fcntl(fd, F_SETFL, flags | O_NONBLOCK);
        do r = write(fd, buf, n);
        while (r < 0 && errno == EINTR);
        int said = errno;
        fcntl(fd, F_SETFL, flags);
        if (r < 0) r = said == EAGAIN || said == EWOULDBLOCK ? 0 : -1;
        else if (r == 0) r = -1;
    }
    signal(SIGPIPE, was);
    return r;
#else
    (void)h;
    ssize_t r = write(fd, buf, n);
    return r <= 0 ? -1 : r;
#endif
}

/* The bytes a write was asked to send, whichever value carries them. */
static const char* k_write_data(KValue v, long long* len) {
    if (v.tag == K_BYTES) {
        KBytes* b = k_as_bytes(v);
        *len = b->len;
        return (const char*)b->data;
    }
    KStr* t = k_as_str(v);
    *len = t->len;
    return t->data;
}

static int k_net_wait(void);

/* A read from a connection, out of line for its 64 KiB buffer. Inside k_exec
   the buffer was part of every k_exec frame, and a bind chain built from the
   left enters k_exec once a link, so each link held 64 KiB of stack it never
   used and 8 MiB ran out near the 120th. */
static __attribute__((noinline)) KValue k_conn_read(long long h, int raw) {
    int fd = k_socket_of(h);
    if (fd < 0) return k_err(k_str("that is not a connection"), NULL);
    char buf[65536];
    k_out_settle();
    ssize_t got = k_conn_take(h, fd, buf, sizeof(buf));
    if (got < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
        char said[64];
        snprintf(said, sizeof said, "no answer within %d seconds", k_net_wait());
        return k_err(k_str(said), NULL);
    }
    if (got < 0) return k_err(k_str("cannot read"), NULL);
    if (!raw) return k_str_n(buf, (long long)got);
    unsigned char* data = (unsigned char*)k_alloc((size_t)(got > 0 ? got : 1));
    memcpy(data, buf, (size_t)got);
    return k_bytes_view(data, (long long)got);
}

/* How long a connection out waits on its peer, in seconds: to connect, and
   then for each read and write, after which the call is an err. A peer that
   stops answering would otherwise hold the program forever, and a server
   runs every request and job on one thread, so one silent peer stopped
   every other caller (#2528). KANSO_NET_WAIT names the seconds; without it
   they are 30. */
static int k_net_wait(void) {
    static int wait = 0;
    if (!wait) {
        const char* s = getenv("KANSO_NET_WAIT");
        int n = s ? atoi(s) : 0;
        wait = n > 0 ? n : 30;
    }
    return wait;
}

/* A connect that gives up after the wait, leaving the socket blocking with
   the wait as its read and write timeout. 0 when connected. */
static int k_connect_within(int fd, const struct sockaddr* to, socklen_t len) {
#ifndef __wasm__
    int wait = k_net_wait();
    int flags = fcntl(fd, F_GETFL, 0);
    fcntl(fd, F_SETFL, flags | O_NONBLOCK);
    int r = connect(fd, to, len);
    if (r != 0 && errno == EINPROGRESS) {
        struct pollfd out = {fd, POLLOUT, 0};
        int failed = 0;
        socklen_t sz = sizeof failed;
        r = poll(&out, 1, wait * 1000) == 1
                && getsockopt(fd, SOL_SOCKET, SO_ERROR, &failed, &sz) == 0 && failed == 0
            ? 0 : -1;
    }
    fcntl(fd, F_SETFL, flags);
    if (r != 0) return -1;
    struct timeval tv = {wait, 0};
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof tv);
    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof tv);
    return 0;
#else
    return connect(fd, to, len);
#endif
}

/* A connection out. The reason names the address and nothing from the
   operating system, so both engines word a refusal alike. */
static __attribute__((noinline)) KValue k_dial(KValue host, long long port) {
    char said[512];
    snprintf(said, sizeof said, "cannot connect to %s:%lld", k_cstr(k_as_str(host)), port);
    if (port <= 0 || port > 65535) return k_err(k_str(said), NULL);
    char service[8];
    snprintf(service, sizeof service, "%lld", port);
    struct addrinfo hints, *found = NULL;
    memset(&hints, 0, sizeof hints);
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    k_out_settle();
    if (getaddrinfo(k_cstr(k_as_str(host)), service, &hints, &found) != 0)
        return k_err(k_str(said), NULL);
    int fd = -1;
    for (struct addrinfo* a = found; a; a = a->ai_next) {
        fd = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
        if (fd < 0) continue;
        if (k_connect_within(fd, a->ai_addr, a->ai_addrlen) == 0) break;
        close(fd);
        fd = -1;
    }
    freeaddrinfo(found);
    if (fd < 0) return k_err(k_str(said), NULL);
    return k_int(k_hold_socket(fd));
}

static KValue k_exec(KDesc* d);

/* A listener k_step polled was left non-blocking, so the flag comes off
   before the wait, and the connection is handed over blocking, as k_step's
   are. */
static __attribute__((noinline)) KValue k_accept_waiting(int fd) {
    int flags = fcntl(fd, F_GETFL, 0);
    fcntl(fd, F_SETFL, flags & ~O_NONBLOCK);
    k_out_settle();
    int taken = accept(fd, NULL, NULL);
    if (taken < 0) return k_err(k_str("cannot accept"), NULL);
    return k_int(k_hold_socket(taken));
}

/* A bind chain entered past the beat stack's last mark. A chain built from the
   left runs each link inside the one before it, so a fold of a hundred effects
   is a hundred chains deep, and the stack holds sixty-four marks. Past the
   last one there is no mark to rewind to and no carry pair to stage through,
   and a beat there keeps count and nothing else, as k_beat_push_deep says: the
   steps run and their garbage stays for an outer mark to take. The chain below
   used to index the carries at the depth regardless, and wrote past their end. */
/* A callback may answer a lazy binding it was handed. Forcing it is rare, so
   it sits out of line, where it costs the executor's loop nothing. */
static __attribute__((noinline, cold)) KValue k_settled_answer(KValue v) {
    return k_force(v);
}

static __attribute__((noinline)) KValue k_exec_unmarked(KDesc* d) {
    k_beat_push();
    KValue cur;
    cur.tag = K_DESC;
    cur.payload = k_ptr(d);
    for (;;) {
        KDesc* dd = k_as_desc(cur);
        if (dd->dtag != 6 && dd->dtag != 29) return k_beat_pop(k_exec(dd));
        KValue yielded = k_exec(k_as_desc(dd->x));
        KValue next = k_worded_step(dd->dtag, yielded, dd->y);
        if (next.tag != K_DESC) {
            if (__builtin_expect(next.tag != K_THUNK, 1)) return k_beat_pop(next);
            next = k_settled_answer(next);
            if (next.tag != K_DESC) return k_beat_pop(next);
        }
        cur = next;
    }
}

static KValue k_exec(KDesc* d) {
    switch (d->dtag) {
        case 31: return d->x;
        case 0: {
            KStr* s = k_as_str(d->x);
            fwrite(s->data, 1, s->len, stdout);
            fputc('\n', stdout);
            return k_done();
        }
        case 2: {
            long long n = k_argc_global > 1 ? k_argc_global - 1 : 0;
            KValue* items = k_alloc(sizeof(KValue) * (n ? n : 1));
            for (long long i = 0; i < n; i++) items[i] = k_str(k_argv_global[i + 1]);
            return k_mklist(n, items);
        }
        case 3: {
            size_t cap = 1 << 16, len = 0;
            char* data = malloc(cap);
            size_t got;
            k_out_settle();
            while ((got = fread(data + len, 1, cap - len, stdin)) > 0) {
                len += got;
                if (len == cap) { cap *= 2; data = realloc(data, cap); }
            }
            KValue out = k_str_n(data, (long long)len);
            free(data);
            return out;
        }
        case 4: {
            /* The text, or none, which os/read_file names: the file being
               absent is DATA, ruled 2026-09-03, and everything else about
               reading it is still a failure. errno separates them — ENOENT
               (and ENOTDIR, a path whose parent is a file, which is the same
               "it is not there") answers none, and any other reason the open
               failed is an err. The interpreter's read_file_text makes the
               identical split on ErrorKind::NotFound.

               `none` and not a two-element list, which this was for a day:
               the list cost the caller the string's type, because inference
               gives a list index the top set, and the loop analyses read that
               set. jsonbench's decode loop stopped rewinding. */
            KStr* p = k_as_str(d->x);
            FILE* fh = k_open_file(k_cstr(p));
            if (!fh) return k_absent() ? k_none() : k_unreadable(d->x);
            long size = k_told_size(fh);
            size_t got;
            char* data;
            if (size > 0) {
                data = malloc((size_t)size + 1);
                got = fread(data, 1, (size_t)size, fh);
            } else {
                data = k_read_unsized(fh, &got);
            }
            fclose(fh);
            /* A file that is there, readable and not text is a failure on
               every engine, worded as the interpreter's read_file_text words
               it. Ruled 2026-08-29: read_file is text; the bytes are
               read_bytes's to hand back. Until 2026-09-09 native read any
               file and printed its bytes back unchanged, the one divergence
               the differential law let stand only for a refusal. */
            long long chars;
            if (k_utf8_bad(data, (long long)got, NULL, &chars).tag == K_ERR) {
                free(data);
                return k_err(k_concat(k_concat(k_str("cannot read "), d->x),
                                      k_str(": the bytes are not text")), NULL);
            }
            KValue out = k_str_n(data, (long long)got);
            k_str_seed_count(k_as_str(out), chars);
            free(data);
            return out;
        }
        case 30: {
            /* The same three answers as case 4 -- the bytes, none for a file
               that is not there, an err for anything else -- with no test
               of what the bytes are. A file that says how long it is goes
               straight into the arena, the way to_bytes builds a value, so
               nothing is copied twice. One that cannot say is read to its
               end first and copied in once its length is known. */
            KStr* p = k_as_str(d->x);
            FILE* fh = k_open_file(k_cstr(p));
            if (!fh) return k_absent() ? k_none() : k_unreadable(d->x);
            long size = k_told_size(fh);
            if (size > 0) {
                unsigned char* data = (unsigned char*)k_alloc((size_t)size);
                size_t got = fread(data, 1, (size_t)size, fh);
                fclose(fh);
                return k_bytes_view(data, (long long)got);
            }
            size_t got;
            char* read = k_read_unsized(fh, &got);
            fclose(fh);
            unsigned char* data = (unsigned char*)k_alloc(got > 0 ? got : 1);
            memcpy(data, read, got);
            free(read);
            return k_bytes_view(data, (long long)got);
        }
        case 40: {
            long long n = d->x.payload;
            unsigned char* data = (unsigned char*)k_alloc((size_t)(n > 0 ? n : 1));
            if (k_entropy(data, n))
                return k_err(k_str("cannot read the system's random source"), NULL);
            return k_bytes_view(data, n);
        }
        case 20: {
            int fd = socket(AF_INET, SOCK_STREAM, 0);
            if (fd < 0) return k_err(k_str("cannot open a socket"), NULL);
            int yes = 1;
            setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof(yes));
            struct sockaddr_in addr;
            memset(&addr, 0, sizeof(addr));
            addr.sin_family = AF_INET;
            addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
            addr.sin_port = htons((unsigned short)d->x.payload);
            if (bind(fd, (struct sockaddr*)&addr, sizeof(addr)) || listen(fd, SOMAXCONN)) {
                close(fd);
                return k_err(k_str("cannot listen on that port"), NULL);
            }
            return k_int(k_hold_socket(fd));
        }
        case 21: {
            /* Only reached outside a parallel group; k_step yields instead of
               arriving here. No other fiber can connect then, but a client
               outside the program can, and a server is usually one statement,
               so this waits for one the way accept(2) does.

               The handle is checked first, with the string k_step uses for the
               same fault: clang folds the two returns together, and a distinct
               wording costs 128 bytes of .text in every binary. */
            int fd = k_socket_of(d->x.payload);
            if (fd < 0) return k_err(k_str("that is not a listener"), NULL);
            return k_accept_waiting(fd);
        }
        case 22:
            return k_conn_read(d->x.payload, 0);
        case 35:
            return k_conn_read(d->x.payload, 1);
        case 34:
            return k_dial(d->x, d->y.payload);
        case 36:
            return k_secure(d->x.payload, d->y);
        case 23: {
            int fd = k_socket_of(d->x.payload);
            if (fd < 0) return k_err(k_str("that is not a connection"), NULL);
            const char* tdata;
            long long tlen;
            if (d->y.tag == K_BYTES) {
                KBytes* b = k_as_bytes(d->y);
                tdata = (const char*)b->data;
                tlen = b->len;
            } else {
                KStr* t = k_as_str(d->y);
                tdata = t->data;
                tlen = t->len;
            }
            long long sent = 0;
            while (sent < tlen) {
                ssize_t n = k_conn_give(d->x.payload, fd, tdata + sent, (size_t)(tlen - sent));
                if (n <= 0) return k_err(k_str("cannot write"), NULL);
                sent += n;
            }
            return k_done();
        }
        case 24: {
            long long h = d->x.payload;
            int fd = k_socket_of(h);
            if (fd < 0) return k_err(k_str("that is not an open socket"), NULL);
#ifndef __wasm__
            void* ssl = k_sock(h)->tls;
            if (ssl) {
                k_ssl.shutdown(ssl);
                k_ssl.free(ssl);
            }
#endif
            close(fd);
            k_sock(h)->handle = 0;
            return k_done();
        }
        case 19: {
            KStr* p = k_as_str(d->x);
            char* work = malloc(p->len + 1);
            if (!work) { fputs("out of memory\n", stderr); exit(1); }
            memcpy(work, p->data, p->len);
            work[p->len] = 0;
            /* Make each parent in turn. EEXIST is the ordinary case for a
               generator run twice, so only a real failure stops the walk. */
            for (size_t i = 1; i <= p->len; i++) {
                if (work[i] != '/' && work[i] != 0) continue;
                char held = work[i];
                work[i] = 0;
                if (mkdir(work, 0777) != 0 && errno != EEXIST) {
                    free(work);
                    return k_err(k_concat(k_str("cannot make "), d->x), NULL);
                }
                work[i] = held;
            }
            free(work);
            return k_done();
        }
        case 5: {
            KStr* p = k_as_str(d->x);
            FILE* fh = fopen(k_cstr(p), "wb");
            if (!fh) {
                return k_err(k_concat(k_str("cannot write "), d->x), NULL);
            }
            /* text or bytes: what read_bytes handed back writes back as it
               was, which is how the site's wasm module is digested */
            if (d->y.tag == K_BYTES) {
                KBytes* b = k_as_bytes(d->y);
                fwrite(b->data, 1, (size_t)b->len, fh);
            } else {
                KStr* c = k_as_str(d->y);
                fwrite(c->data, 1, c->len, fh);
            }
            fclose(fh);
            return k_done();
        }
        case 7: {
            /* no order between the sides, and both always run — a failure on
               one never abandons the other; failures accumulate. each side is
               a beat: its yield is discarded on success, so only a failing
               side keeps its region. */
            return k_schedule(d);
        }
        case 8: {
            /* a bare sleep executed outside a group: pause for real. It runs
               the work-ahead pool first (#1856): the constants at the first
               park, and the cells this sleep and any before it carried. The
               time the pool took comes off the wait, so the work hides inside
               it. Which work runs is decided by the program and never by the
               clock; only the length of the physical wait reads it. */
            long long ms = d->x.tag == K_INT ? d->x.payload : 0;
            k_out_settle();
#ifndef __wasm__
            /* The tab's runtime is linked apart from the program and its
               sleep is the host's, so it has no pool to run. */
            k_ahead_enqueue(d->y);
            int first = !k_ahead_ran;
            k_ahead_ran = 1;
            long long before = k_ahead_now_ms();
            k_ahead_pool(first);
            ms -= k_ahead_now_ms() - before;
#endif
            if (ms > 0) usleep((useconds_t)(ms * 1000));
            return k_done();
        }
        case 9: {
            long long n = d->x.tag == K_INT ? d->x.payload : 0;
            return k_int(k_rng_below(n));
        }
        case 10: {
            return k_done();
        }
        case 11: {
            KStr* s = k_as_str(d->x);
            fwrite(s->data, 1, s->len, stdout);
            return k_done();
        }
        case 12: {
            KStr* s = k_as_str(d->x);
            k_out_settle();
            fwrite(s->data, 1, s->len, stderr);
            return k_done();
        }
        /* flushes stdout and runs the exit handlers, as answering from main does */
        case 43: exit((int)d->x.payload);
        case 13: {
            const char* found = getenv(k_cstr(k_as_str(d->x)));
            return found ? k_str(found) : k_none();
        }
        case 26: {
            long long h = k_fork_kid(d->x, d->y);
            if (h < 0) return k_err(k_concat(k_str("cannot start "), d->x), NULL);
            return k_int(h);
        }
        case 28: {
            long long h = d->x.payload;
            int fd = k_socket_of(h);
            if (fd < 0) return k_err(k_str("that is not an open socket"), NULL);
            struct sockaddr_in addr;
            socklen_t len = sizeof addr;
            if (getsockname(fd, (struct sockaddr*)&addr, &len) < 0)
                return k_err(k_str("cannot read the port of that socket"), NULL);
            return k_int(ntohs(addr.sin_port));
        }
        case 41: {
            /* The address at the other end, as text. Either family prints the
               way inet_ntop writes it, which is how the interpreter's
               IpAddr prints it too. */
            int fd = k_socket_of(d->x.payload);
            if (fd < 0) return k_err(k_str("that is not an open socket"), NULL);
#ifndef __wasm__
            struct sockaddr_storage addr;
            socklen_t len = sizeof addr;
            char text[INET6_ADDRSTRLEN];
            if (getpeername(fd, (struct sockaddr*)&addr, &len) == 0) {
                const void* at = addr.ss_family == AF_INET6
                    ? (const void*)&((struct sockaddr_in6*)&addr)->sin6_addr
                    : (const void*)&((struct sockaddr_in*)&addr)->sin_addr;
                if (inet_ntop(addr.ss_family, at, text, sizeof text)) return k_str(text);
            }
#endif
            return k_err(k_str("cannot read the address at the other end"), NULL);
        }
        case 27: return k_kill_kid(d->x);
        case 17: {
            /* Two pipes rather than popen, because both streams are wanted and
               popen gives one. A non-zero status is an answer the caller reads,
               so only a process that never starts is a failure. */
            KList* args = k_as_list(d->y);
            long long argc = args->len;
            char** argv = malloc(sizeof(char*) * (size_t)(argc + 2));
            argv[0] = k_cstr(k_as_str(d->x));
            for (long long i = 0; i < argc; i++) {
                KValue item = args->items[i];
                if (item.tag != K_STR) k_die("run takes a list of argument strings");
                argv[i + 1] = k_cstr(k_as_str(item));
            }
            argv[argc + 1] = NULL;
            int outp[2], errp[2], gonep[2];
            if (pipe(outp) || pipe(errp) || k_exec_pipe(gonep)) {
                free(argv);
                return k_err(k_concat(k_str("cannot start "), d->x), NULL);
            }
            k_out_settle();
            pid_t kid = fork();
            if (kid < 0) {
                free(argv);
                close(outp[0]); close(outp[1]); close(errp[0]); close(errp[1]);
                close(gonep[0]); close(gonep[1]);
                return k_err(k_concat(k_str("cannot start "), d->x), NULL);
            }
            if (kid == 0) {
                dup2(outp[1], 1);
                dup2(errp[1], 2);
                close(outp[0]); close(outp[1]); close(errp[0]); close(errp[1]);
                close(gonep[0]);
                execvp(argv[0], argv);
                k_exec_failed(gonep[1]);
                _exit(127);
            }
            free(argv);
            close(outp[1]);
            close(errp[1]);
            close(gonep[1]);
            int started = k_started(gonep[0]);
            char* buf[2] = {NULL, NULL};
            long long len[2] = {0, 0}, cap[2] = {0, 0};
            int fds[2] = {outp[0], errp[0]};
            for (int s = 0; s < 2; s++) {
                cap[s] = 4096;
                buf[s] = malloc((size_t)cap[s]);
                for (;;) {
                    if (len[s] == cap[s]) {
                        cap[s] *= 2;
                        buf[s] = realloc(buf[s], (size_t)cap[s]);
                    }
                    ssize_t got = read(fds[s], buf[s] + len[s], (size_t)(cap[s] - len[s]));
                    if (got <= 0) break;
                    len[s] += got;
                }
                close(fds[s]);
            }
            int status = 0;
            waitpid(kid, &status, 0);
            long long code = WIFEXITED(status) ? WEXITSTATUS(status) : 128;
            if (!started) {
                free(buf[0]);
                free(buf[1]);
                return k_err(k_concat(k_str("cannot start "), d->x), NULL);
            }
            KValue triple[3];
            triple[0] = k_int(code);
            triple[1] = k_str_n(buf[0], len[0]);
            triple[2] = k_str_n(buf[1], len[1]);
            free(buf[0]);
            free(buf[1]);
            return k_mklist(3, triple);
        }
        case 16: {
            const char* pinned = getenv("KANSO_NOW");
            if (pinned) return k_int(atoll(pinned));
            struct timespec ts;
            clock_gettime(CLOCK_REALTIME, &ts);
            return k_int((long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000);
        }
        case 14: {
            struct stat st;
            return k_bool(stat(k_cstr(k_as_str(d->x)), &st) == 0);
        }
        case 18: {
            struct stat st;
            int seen = stat(k_cstr(k_as_str(d->x)), &st) == 0;
            return k_bool(seen && S_ISDIR(st.st_mode));
        }
        case 33: {
            /* The same split case 4 makes: ENOENT and ENOTDIR are the file
               not being there, which is data, and any other reason is an
               err worded as reading words it. */
            struct stat st;
            if (stat(k_cstr(k_as_str(d->x)), &st) != 0) {
                return k_absent() ? k_none() : k_unreadable(d->x);
            }
#ifdef __APPLE__
            struct timespec at = st.st_mtimespec;
#else
            struct timespec at = st.st_mtim;
#endif
            /* a time before the epoch has a negative second and a positive
               nanosecond, so this rounds down, as the interpreter does */
            return k_int((long long)at.tv_sec * 1000 + at.tv_nsec / 1000000);
        }
        case 32: {
            /* One line, its \n and a \r before that dropped. stdout goes out
               first, so a prompt reaches a person before the program waits on
               them. A stream that fails has ended, as it has for case 3. A
               last line with no ending is a line; the read after it is done. */
            k_out_settle();
            size_t cap = 128, len = 0;
            char* data = malloc(cap);
            int c = EOF;
            while ((c = getc(stdin)) != EOF) {
                if (len == cap) { cap *= 2; data = realloc(data, cap); }
                data[len++] = (char)c;
                if (c == '\n') break;
            }
            if (len == 0) {
                free(data);
                return k_done();
            }
            if (data[len - 1] == '\n') {
                len--;
                if (len > 0 && data[len - 1] == '\r') len--;
            }
            long long chars;
            if (k_utf8_bad(data, (long long)len, NULL, &chars).tag == K_ERR) {
                free(data);
                return k_err(k_str("cannot read standard input: the bytes are not text"), NULL);
            }
            KValue out = k_str_n(data, (long long)len);
            k_str_seed_count(k_as_str(out), chars);
            free(data);
            return out;
        }
        case 15: {
            DIR* dh = opendir(k_cstr(k_as_str(d->x)));
            if (!dh) {
                return k_err(k_concat(k_concat(k_str("cannot list "), d->x),
                                      k_str(": no such directory or unreadable")), NULL);
            }
            long long cap = 16, n = 0;
            KValue* items = malloc(sizeof(KValue) * cap);
            struct dirent* e;
            while ((e = readdir(dh))) {
                if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
                if (n == cap) { cap *= 2; items = realloc(items, sizeof(KValue) * cap); }
                items[n++] = k_str(e->d_name);
            }
            closedir(dh);
            /* sorted, so what a program prints never depends on the order a
               filesystem happened to hand the names back */
            for (long long i = 1; i < n; i++) {
                KValue key = items[i];
                long long j = i - 1;
                while (j >= 0 && strcmp(k_cstr(k_as_str(items[j])), k_cstr(k_as_str(key))) > 0) {
                    items[j + 1] = items[j];
                    j--;
                }
                items[j + 1] = key;
            }
            /* k_mklist copies into an arena buffer; k_list_own would demand
               that this array already be one */
            KValue out = k_mklist(n, items);
            free(items);
            return out;
        }
        /* Outside a group no other fiber can take or give, so a pool that
           cannot answer now never will. */
        case 37: return k_pool_make(d->x);
        case 38: {
            int waits;
            KValue v = k_pool_take(d->x, &waits);
            return waits ? k_pool_stuck(0) : v;
        }
        case 39: {
            int waits;
            KValue v = k_pool_give(d->x, d->y, &waits);
            return waits ? k_pool_stuck(1) : v;
        }
        default: {
            /* a bind chain is the program's outer pulse, so it runs as one
               bracketed loop: each step executes, hands its yield to the
               continuation, and the returned description is evacuated
               through the carry buffers before the step's garbage is swept.
               memory stays flat across any chain length, and the chain
               costs constant C stack. the final result goes through the
               pop, which copies a heap survivor out of the buffers. */
            if (k_beat_depth >= K_BEAT_MAX) return k_exec_unmarked(d);
            k_beat_push();
            /* The drift is measured from where this chain began: the
               depth's last stage, if any, was another chain's. */
            k_carries[k_beat_depth - 1].at_arena = k_arena;
            k_carries[k_beat_depth - 1].at_blocks = (const void*)k_blocks;
            KValue cur;
            cur.tag = K_DESC;
            cur.payload = k_ptr(d);
            for (;;) {
                KDesc* dd = k_as_desc(cur);
                if (dd->dtag != 6 && dd->dtag != 29) {
                    return k_beat_pop(k_exec(dd));
                }
                KValue yielded = k_exec(k_as_desc(dd->x));
                KValue next = k_worded_step(dd->dtag, yielded, dd->y);
                if (next.tag != K_DESC) {
                    if (__builtin_expect(next.tag != K_THUNK, 1)) return k_beat_pop(next);
                    next = k_settled_answer(next);
                    if (next.tag != K_DESC) return k_beat_pop(next);
                }
                /* A step whose region has not drifted far since the last
                   stage leaves its value where it is, and it decides that
                   before sizing anything. The walk used to run every step,
                   and the leave was taken only for a value it measured at
                   4 KB or under: deepbench's 384,000 steps each walked a
                   closure over a short list at a thousand instructions to
                   learn what the previous step had learnt, 64% of the
                   program. What the size test protected against was a
                   large value re-walked every step; a step that does not
                   walk cannot re-walk. The drift test alone keeps the mark
                   inside its block and the garbage under a quarter
                   megabyte past the last staged top, and the stage that
                   ends a drift sizes and copies whatever the steps since
                   left, small or large: the same choices as before, made
                   once a drift instead of once a step. */
                KCarry* kc = &k_carries[k_beat_depth - 1];
                if (kc->at_blocks == (const void*)k_blocks
                    && kc->at_arena
                    && (size_t)(k_arena - kc->at_arena) < (size_t)(1 << 18)) {
                    kc->skipped = 1;
                    cur = next;
                    continue;
                }
                /* a large survivor — a continuation holding a decoded
                   document, say — would ride the carry pair on every step
                   of the chain, and even one evacuation doubles it while
                   the step's region is still live. Size it first (the
                   budgeted pass from the cohort guard): past the
                   threshold, skip the evacuation and floor the region
                   under it — the survivors sit below a fresh mark, every
                   later step shares them, and the ping-pong resumes for
                   the small per-step junk. The step's garbage joins the
                   floor, the same trade the cohort's keep makes. */
                k_ptrmap_begin(&k_copy_seen);
                k_copy_seen_live = 0;
                k_copy_size_budget = (size_t)(1 << 18);
                k_copy_size_spent = 0;
                size_t nsz = k_copy_size(next, &k_beat_stack[k_beat_depth - 1]);
                k_copy_size_budget = 0;
                if (nsz > (size_t)(1 << 18)) {
                    k_beat_set_depth(k_beat_depth - 1);
                    k_chunkreg_migrate(k_beat_depth);
                    k_viewreg_migrate(k_beat_depth);
                    k_permreg_migrate(k_beat_depth);
                    k_cellreg_migrate(k_beat_depth);
                    k_beat_push();
                    k_carries[k_beat_depth - 1].at_arena = NULL;
                    cur = next;
                } else {
                    /* The drift test above already said no, so a value that
                       is not floored is staged: copied out through the
                       carry pair, the region rewound to the mark, and the
                       next drift measured from here. The mark advances
                       whenever the copy walk repairs an interior, a rewind
                       can only return the arena to the mark, and a mark
                       that crosses a block leaves everything behind it
                       stranded, which is what the drift test's block
                       comparison guards. */
                    k_carry_reset();
                    k_carry_stage(next);
                    k_beat_iter_carry();
                    cur = k_carry_take(0);
                    kc->at_arena = k_arena;
                    kc->at_blocks = (const void*)k_blocks;
                }
            }
        }
    }
}

/* Drain what a child has written so far. A pipe nobody reads fills, and a
   child blocked on a full pipe never exits, so every poll takes what is
   there. */
static void k_drain(int fd, char** buf, long long* len, long long* cap) {
    for (;;) {
        if (*len + 4096 > *cap) {
            *cap = *cap ? *cap * 2 : 8192;
            *buf = realloc(*buf, (size_t)*cap);
        }
        ssize_t got = read(fd, *buf + *len, (size_t)(*cap - *len));
        if (got <= 0) return;
        *len += got;
    }
}

/* Forks a child with both pipes registered and non-blocking, answering the
   handle a later await or kill names. -1 is the fork or the pipes failing. */
static int k_kid_free(long long slot) { return !k_kids[slot].used; }

static long long k_fork_kid(KValue cmd, KValue argv_list) {
    KList* args = k_as_list(argv_list);
    long long argc = args->len;
    char** argv = malloc(sizeof(char*) * (size_t)(argc + 2));
    argv[0] = k_cstr(k_as_str(cmd));
    for (long long i = 0; i < argc; i++) {
        KValue item = args->items[i];
        if (item.tag != K_STR) k_die("run takes a list of argument strings");
        argv[i + 1] = k_cstr(k_as_str(item));
    }
    argv[argc + 1] = NULL;
    int outp[2], errp[2], gonep[2];
    if (pipe(outp) || pipe(errp) || k_exec_pipe(gonep)) {
        free(argv);
        return -1;
    }
    k_out_settle();
    pid_t kid = fork();
    if (kid < 0) {
        free(argv);
        close(outp[0]); close(outp[1]); close(errp[0]); close(errp[1]);
        close(gonep[0]); close(gonep[1]);
        return -1;
    }
    if (kid == 0) {
        dup2(outp[1], 1);
        dup2(errp[1], 2);
        close(outp[0]); close(outp[1]); close(errp[0]); close(errp[1]);
        close(gonep[0]);
        execvp(argv[0], argv);
        k_exec_failed(gonep[1]);
        _exit(127);
    }
    free(argv);
    close(outp[1]);
    close(errp[1]);
    close(gonep[1]);
    int started = k_started(gonep[0]);
    fcntl(outp[0], F_SETFL, fcntl(outp[0], F_GETFL, 0) | O_NONBLOCK);
    fcntl(errp[0], F_SETFL, fcntl(errp[0], F_GETFL, 0) | O_NONBLOCK);
    long long h = k_kid_handle();
    if (h < 0) k_die("too many processes at once");
    long long slot = h % K_KIDS;
    k_kids[slot].used = 1;
    k_kids[slot].started = started;
    k_kids[slot].pid = kid;
    k_kids[slot].out = outp[0];
    k_kids[slot].err = errp[0];
    k_kids[slot].obuf = NULL; k_kids[slot].olen = 0; k_kids[slot].ocap = 0;
    k_kids[slot].ebuf = NULL; k_kids[slot].elen = 0; k_kids[slot].ecap = 0;
    return h;
}

/* Ends a process the program is holding and reaps it, so a child that ignores
   its own exit budget does not outlive the run that started it. */
static KValue k_kill_kid(KValue handle) {
    long long slot = handle.payload % K_KIDS;
    if (!k_kids[slot].used) {
        return k_err(k_str("that is not a running process"), NULL);
    }
    int status = 0;
    kill(k_kids[slot].pid, SIGKILL);
    waitpid(k_kids[slot].pid, &status, 0);
    close(k_kids[slot].out);
    close(k_kids[slot].err);
    free(k_kids[slot].obuf);
    free(k_kids[slot].ebuf);
    k_kids[slot].used = 0;
    return k_done();
}

/* A write inside the scheduler (23), or the rest of one (42). A write the
   connection has no room for waits as a read with nothing arrived does. The
   bytes it did take are counted in the description the fiber is left holding
   (42: the write, and how much of it has gone), so the fiber picks up where
   it stopped and no byte is copied to remember the rest.
   Out of line, and `k_exec` is left as it was: a write outside the scheduler
   has no other fiber to yield to and waits where it stands, and a part-done
   one (42) never reaches it, because only the scheduler steps a fiber it
   holds. Written into both switches this cost deepbench, which opens no
   socket, 1.87 million instructions. 1.2 million of them were one `mov` at
   `k_exec`'s entry, where a changed switch made clang keep its argument in
   a second register. */
static __attribute__((noinline)) KStep k_step_write(KDesc* d) {
    KDesc* w = d->dtag == 42 ? k_as_desc(d->x) : d;
    long long sent = d->dtag == 42 ? d->y.payload : 0;
    int fd = k_socket_of(w->x.payload);
    if (fd < 0) {
        KStep s = {0, 0, k_none(), k_err(k_str("that is not a connection"), NULL)};
        return s;
    }
    long long tlen;
    const char* tdata = k_write_data(w->y, &tlen);
    while (sent < tlen) {
        ssize_t n = k_conn_give_some(w->x.payload, fd, tdata + sent, (size_t)(tlen - sent));
        if (n < 0) {
            KStep s = {0, 0, k_none(), k_err(k_str("cannot write"), NULL)};
            return s;
        }
        if (n == 0) {
            k_sock_waiting = 1;
            KValue whole = d->dtag == 42 ? d->x : k_mkdesc(23, d->x, d->y);
            KStep s = {1, 1, k_mkdesc(42, whole, k_int(sent)), k_none()};
            return s;
        }
        sent += n;
    }
    KStep s = {0, 0, k_none(), k_done()};
    return s;
}

/* Links walked inside steps, so the drift test below runs on one link in 256:
   asked after every link it cost runbench 650,000 instructions, and a stage
   that comes 255 links late still keeps the region inside its budget. */
static unsigned k_step_links;

static KStep k_step(KDesc* d) {
    /* A chain whose steps never block runs inside one step, and each link
       that answers another description goes round this loop rather than into
       a deeper call: the recursion it replaced held a C frame per link and ran
       out of stack at a hundred thousand of them (#2276). */
    for (;;) switch (d->dtag) {
        case 21: {
            /* A fiber waiting for a connection has nothing to do: it goes back
               in the queue and the group's other statements run, which is how
               anything ever connects to it. */
            int fd = k_socket_of(d->x.payload);
            if (fd < 0) {
                KStep s = {0, 0, k_none(), k_err(k_str("that is not a listener"), NULL)};
                return s;
            }
            int flags = fcntl(fd, F_GETFL, 0);
            fcntl(fd, F_SETFL, flags | O_NONBLOCK);
            int taken = accept(fd, NULL, NULL);
            if (taken < 0) {
                /* Nobody calling is waited for on the listener. Any other
                   refusal, such as the system having no file to give, is
                   asked again after a tick and marked so, by an int where
                   the description holds none: the listener stays ready
                   through it, and a wait on it would come straight back. */
                int nobody = errno == EAGAIN || errno == EWOULDBLOCK;
                if (nobody) k_sock_waiting = 1;
                KStep s = {1, 1, k_mkdesc(21, d->x, nobody ? k_none() : k_int(1)), k_none()};
                return s;
            }
            int tf = fcntl(taken, F_GETFL, 0);
            fcntl(taken, F_SETFL, tf & ~O_NONBLOCK);
            KStep s = {0, 0, k_none(), k_int(k_hold_socket(taken))};
            return s;
        }
        case 22:
        case 35: {
            /* A read with nothing arrived yet waits the same way, so a program
               can be both ends of a connection: the fiber reading yields, and
               the one that will write runs. A closed peer reads as ready, and
               the read answers what it always did. */
#ifndef __wasm__
            int fd = k_socket_of(d->x.payload);
            void* ssl = fd >= 0 ? k_sock(d->x.payload)->tls : NULL;
            char one;
            if (fd >= 0 && !(ssl && k_ssl.pending(ssl) > 0)
                && recv(fd, &one, 1, MSG_PEEK | MSG_DONTWAIT) < 0
                && (errno == EAGAIN || errno == EWOULDBLOCK)) {
                k_sock_waiting = 1;
                KStep s = {1, 1, k_mkdesc(d->dtag, d->x, d->y), k_none()};
                return s;
            }
#endif
            KStep s = {0, 0, k_none(), k_conn_read(d->x.payload, d->dtag == 35)};
            return s;
        }
        case 23:
        case 42:
            return k_step_write(d);
        case 17: {
            /* Same shape for a process: start it, then wait by yielding, so
               the other statements of the group run while it does. */
            long long h = k_fork_kid(d->x, d->y);
            if (h < 0) {
                KStep s = {0, 0, k_none(),
                           k_err(k_concat(k_str("cannot start "), d->x), NULL)};
                return s;
            }
            KStep s = {1, 1, k_mkdesc(25, k_int(h), k_none()), k_none()};
            return s;
        }
        case 26: {
            long long h = k_fork_kid(d->x, d->y);
            if (h < 0) {
                KStep s = {0, 0, k_none(),
                           k_err(k_concat(k_str("cannot start "), d->x), NULL)};
                return s;
            }
            KStep s = {0, 0, k_none(), k_int(h)};
            return s;
        }
        case 27: {
            KStep s = {0, 0, k_none(), k_kill_kid(d->x)};
            return s;
        }
        case 25: {
            long long slot = d->x.payload % K_KIDS;
            if (!k_kids[slot].used) {
                KStep s = {0, 0, k_none(),
                           k_err(k_str("that is not a running process"), NULL)};
                return s;
            }
            k_drain(k_kids[slot].out, &k_kids[slot].obuf, &k_kids[slot].olen,
                    &k_kids[slot].ocap);
            k_drain(k_kids[slot].err, &k_kids[slot].ebuf, &k_kids[slot].elen,
                    &k_kids[slot].ecap);
            int status = 0;
            pid_t done = waitpid(k_kids[slot].pid, &status, WNOHANG);
            if (done == 0) {
                KStep s = {1, 1, k_mkdesc(25, d->x, d->y), k_none()};
                return s;
            }
            k_drain(k_kids[slot].out, &k_kids[slot].obuf, &k_kids[slot].olen,
                    &k_kids[slot].ocap);
            k_drain(k_kids[slot].err, &k_kids[slot].ebuf, &k_kids[slot].elen,
                    &k_kids[slot].ecap);
            close(k_kids[slot].out);
            close(k_kids[slot].err);
            k_kids[slot].used = 0;
            long long code = WIFEXITED(status) ? WEXITSTATUS(status) : 128;
            if (!k_kids[slot].started) {
                free(k_kids[slot].obuf);
                free(k_kids[slot].ebuf);
                KStep s = {0, 0, k_none(), k_err(k_str("cannot start that"), NULL)};
                return s;
            }
            KValue triple[3];
            triple[0] = k_int(code);
            triple[1] = k_str_n(k_kids[slot].obuf ? k_kids[slot].obuf : "",
                                k_kids[slot].olen);
            triple[2] = k_str_n(k_kids[slot].ebuf ? k_kids[slot].ebuf : "",
                                k_kids[slot].elen);
            free(k_kids[slot].obuf);
            free(k_kids[slot].ebuf);
            KStep s = {0, 0, k_none(), k_mklist(3, triple)};
            return s;
        }
        case 8: {
            long long ms = d->x.tag == K_INT ? d->x.payload : 0;
#ifndef __wasm__
            k_ahead_enqueue(d->y);
#endif
            KStep s = {1, (unsigned long long)(ms < 0 ? 0 : ms), k_desc_nil(), k_none()};
            return s;
        }
        case 6:
        case 29: {
            KStep in = k_step(k_as_desc(d->x));
            if (in.blocked) {
                in.cont = k_mkdesc(d->dtag, in.cont, d->y);
                return in;
            }
            KValue next = k_worded_step(d->dtag, in.value, d->y);
            if (next.tag != K_DESC) {
                if (__builtin_expect(next.tag == K_THUNK, 0)) next = k_settled_answer(next);
                if (next.tag != K_DESC) {
                    KStep s = {0, 0, k_none(), next};
                    return s;
                }
            }
            if ((++k_step_links & 255) == 0 && k_sched_due()) {
                KStep s = {3, 0, next, k_none()};
                return s;
            }
            d = k_as_desc(next);
            continue;
        }
        case 7: {
            /* A join the fiber reaches is the scheduler's to run beside the
               fibers already running, rather than a second scheduler inside
               this step that the others wait on (#2263). The work after it
               starts as a settled node the group's result is written into. */
            KValue hole = k_settled(k_none());
            KStep s = {2, 0, hole, k_none(), d, k_as_desc(hole)};
            return s;
        }
        /* A take from an empty pool, or a give to a full one, parks the
           fiber until another fiber gives or takes. When every fiber is
           parked the scheduler sets k_pool_failing, and each parked
           operation answers a failure that names it. */
        case 38:
        case 39: {
            int waits;
            KValue v = d->dtag == 38 ? k_pool_take(d->x, &waits)
                                     : k_pool_give(d->x, d->y, &waits);
            if (waits && k_pool_failing) v = k_pool_stuck(d->dtag == 39);
            else if (waits) {
                KStep s = {4, 0, k_mkdesc(d->dtag, d->x, d->y), k_none()};
                return s;
            }
            KStep s = {0, 0, k_none(), v};
            return s;
        }
        default: {
            /* leaf effect: run to completion synchronously */
            KStep s = {0, 0, k_none(), k_exec(d)};
            return s;
        }
    }
}

/* The members of a (possibly nested) group left to right, appended to a
   growable array: the spawn order ties are broken by. */
static void k_flatten_join(KDesc* d, KValue** out, int* n, int* cap) {
    if (d->dtag == 7) {
        k_flatten_join(k_as_desc(d->x), out, n, cap);
        k_flatten_join(k_as_desc(d->y), out, n, cap);
    } else {
        if (*n >= *cap) {
            *cap = *cap ? *cap * 2 : 8;
            *out = realloc(*out, sizeof(KValue) * (size_t)*cap);
            if (!*out) k_die("out of memory growing a parallel group");
        }
        KValue v; v.tag = K_DESC; v.payload = k_ptr(d);
        (*out)[(*n)++] = v;
    }
}

/* A fiber: when it may run next, what it has left, and the group it counts
   toward. */
typedef struct {
    unsigned long long wake;
    KValue work;
    int group;
} KFiber;

/* The fibers a scheduler holds, in spawn order. One array of records, so a
   fork moves the fibers after it once: kept as an array per field, each
   insert and each remove called memmove once per field. */
typedef struct {
    KFiber* at;
    int n;
    int cap;
} KFibers;

static void k_fibers_insert(KFibers* f, int at, unsigned long long wake, KValue work, int group) {
    if (f->n >= f->cap) {
        f->cap = f->cap ? f->cap * 2 : 8;
        f->at = realloc(f->at, sizeof(KFiber) * (size_t)f->cap);
        if (!f->at) k_die("out of memory growing a parallel group");
    }
    memmove(f->at + at + 1, f->at + at, sizeof(KFiber) * (size_t)(f->n - at));
    f->at[at].wake = wake;
    f->at[at].work = work;
    f->at[at].group = group;
    f->n++;
}

static void k_fibers_remove(KFibers* f, int at) {
    memmove(f->at + at, f->at + at + 1, sizeof(KFiber) * (size_t)(f->n - at - 1));
    f->n--;
}

/* The socket a fiber is waiting on, by its handle, or 0: a listener nobody
   has called (21), a connection nothing has arrived on (22, 35), or one with
   no room for the rest of a write (42, which sets `writing`), found under
   the chain words (6, 29) around it. A fiber the scheduler holds with one of
   these at the bottom of its work asked it and was told not yet. An accept
   the system refused for another reason carries an int and is left to its
   tick. */
static long long k_waited_socket(KValue work, int* writing) {
    KDesc* d = k_as_desc(work);
    while (d->dtag == 6 || d->dtag == 29) d = k_as_desc(d->x);
    *writing = d->dtag == 42;
    if (d->dtag == 42) return k_as_desc(d->x)->x.payload;
    if (d->dtag == 22 || d->dtag == 35) return d->x.payload;
    if (d->dtag == 21 && d->y.tag != K_INT) return d->x.payload;
    return 0;
}

/* The scheduler's wait when a fiber is waiting on a socket. Every fiber is
   waiting by now: some on a socket, the rest on the clock or a pool. Asking
   each socket again every millisecond answered a read up to a millisecond
   late and woke an idle server a thousand times a second (#2405), so the
   wait is on the sockets themselves, for as long as the earliest fiber on
   the clock allows. A socket that is ready makes its fiber due now; one that
   is not stays a tick away, which is where the next wait finds it. The clock
   moves to the time that passed, and no further than the fiber it was
   waiting for, so that fiber runs at its own time as it did before.
   What a fiber waits on is read from the work it has left, so nothing is
   kept per fiber and nothing is done per step. A socket another fiber closed
   has no descriptor: poll passes over the -1 asked in its place, and its
   fiber is woken to be told so.
   Answers 0, having waited for nothing, when no fiber waits on a socket, and
   then puts the flag down that brought the scheduler here. */
static long long k_ms_since(const struct timespec* t0);
#ifndef __wasm__
/* Out of line and cold, as the interpreter's `awaited` is: a program that
   opens no socket never comes here, and folded into the scheduler's loop
   this body decided how the loop's own registers were kept. */
static __attribute__((noinline, cold)) int k_sched_await(KFibers* f, unsigned long long* now, struct timespec* t0) {
    struct pollfd* fds = malloc(sizeof(struct pollfd) * (size_t)f->n);
    int* who = malloc(sizeof(int) * (size_t)f->n);
    if (!fds || !who) k_die("out of memory growing a parallel group");
    int nfds = 0;
    int clocked = 0;
    int gone = 0;
    unsigned long long due = 0;
    for (int i = 0; i < f->n; i++) {
        int writing;
        long long h = k_waited_socket(f->at[i].work, &writing);
        if (h) {
            who[nfds] = i;
            fds[nfds].fd = k_socket_of(h);
            fds[nfds].events = writing ? POLLOUT : POLLIN;
            fds[nfds].revents = 0;
            if (fds[nfds].fd < 0) gone = 1;
            nfds++;
            continue;
        }
        if (f->at[i].wake == K_PARKED) continue;
        if (!clocked || f->at[i].wake < due) due = f->at[i].wake;
        clocked = 1;
    }
    k_sock_waiting = nfds > 0;
    if (!nfds) {
        free(fds);
        free(who);
        return 0;
    }
    if (K_COUNTING) k_stat_sock_waits++;
    /* Until a socket is ready or the fiber on the clock is due. A poll that
       comes back a moment early, or for a signal, is not either, and waits
       again, so one wait is one thing waited for. */
    for (;;) {
        long long elapsed = k_ms_since(t0);
        int wait = -1;
        if (clocked) wait = (long long)due > elapsed ? (int)((long long)due - elapsed) : 0;
        if (gone) wait = 0;
        int ready = poll(fds, (nfds_t)nfds, wait);
        if (ready > 0 || gone) break;
        if (ready < 0 && errno != EINTR) break;
        if (ready == 0 && clocked && k_ms_since(t0) >= (long long)due) break;
    }
    unsigned long long passed = (unsigned long long)k_ms_since(t0);
    if (passed > *now) *now = passed;
    if (clocked && *now > due) *now = due;
    for (int k = 0; k < nfds; k++)
        f->at[who[k]].wake = fds[k].fd < 0 || fds[k].revents ? *now : *now + 1;
    free(fds);
    free(who);
    return 1;
}
#else
static int k_sched_await(KFibers* f, unsigned long long* now, struct timespec* t0) {
    (void)f; (void)now; (void)t0;
    return 0;
}
#endif

/* A parallel group: members still running, the failures the finished ones
   yielded, and for a join a fiber reached, the work after it, the settled
   node the result goes into, and the group that fiber counted toward. The
   group a scheduler starts with has no parent (-1), and so does a slot whose
   group has finished, which the next join takes. A tail group's join was all
   its fiber had left, so its continuation is the settled node alone. */
typedef struct {
    int remaining;
    KValue result;
    KValue cont;
    KDesc* hole;
    int parent;
    int tail;
} KGroup;

static KValue k_failed_too(KValue so_far, KValue v) {
    if (k_not_failure(v)) return so_far;
    return so_far.tag == K_ERR ? k_accumulate_failures(so_far, v) : v;
}

/* Run a parallel group as cooperative green threads: each member a fiber,
   deterministic earliest-wake scheduling (ties by spawn order), `sleep`
   yields. Values are discarded (a group yields none); failures accumulate.
   The whole group runs under one beat — grow-only inside, everything the
   fibers allocate reclaimed at the end (their yields are garbage), which
   sidesteps any interaction between suspension and the beat mark-stack. */
/* signed milliseconds since a monotonic mark — the nsec delta may be
   negative when the nanosecond field wraps, so the math stays signed */
static long long k_ms_since(const struct timespec* t0) {
    struct timespec tn;
    clock_gettime(CLOCK_MONOTONIC, &tn);
    return (long long)(tn.tv_sec - t0->tv_sec) * 1000LL
        + (long long)(tn.tv_nsec - t0->tv_nsec) / 1000000LL;
}

/* The settled node a join's continuation was built around. Only binds and
   rescues wrap one (k_step's cases 6 and 29), and each keeps what it wraps in
   x, so the walk down x ends there. */
static KDesc* k_hole_of(KValue cont) {
    KDesc* d = k_as_desc(cont);
    while (d->dtag == 6 || d->dtag == 29) d = k_as_desc(d->x);
    return d;
}

/* What a scheduler holds, carried across a rewind of its beat. A server runs
   inside one scheduler for its whole life, and everything its requests
   allocated stayed in the arena until the scheduler returned. Once the arena
   has drifted as far past the last stage as the bind chain waits, the fibers'
   work and the live groups' continuations and results are copied out through
   the carry pair as one list, the beat is rewound, and the copies are read
   back. A continuation's settled node is found again by walking the copy
   rather than carried as a root of its own, so the copy cannot split it from
   the continuation it was written for. */
/* Whether the region has drifted far enough since the last stage that the
   next one would reclaim something. A chain inside one step asks too, so it
   can stop and let the stage run. */
static int k_sched_due(void) {
    long long d = k_beat_depth - 1;
    if (d < 0 || d >= K_BEAT_MAX) return 0;
    KCarry* kc = &k_carries[d];
    size_t wait = (size_t)1 << 18;
    if (2 * kc->last_copy > wait) wait = 2 * kc->last_copy;
    return !(kc->at_arena && kc->at_blocks == (const void*)k_blocks
             && (size_t)(k_arena - kc->at_arena) < wait);
}

static void k_sched_stage(KFibers* f, KGroup* groups, int ngroups) {
    if (!k_sched_due()) return;
    long long d = k_beat_depth - 1;
    KCarry* kc = &k_carries[d];
    long long n = f->n;
    for (int g = 0; g < ngroups; g++) {
        if (g > 0 && groups[g].parent < 0) continue;
        n += 1 + (g > 0);
    }
    KValue* items = k_buf(n);
    long long at = 0;
    for (int i = 0; i < f->n; i++) items[at++] = f->at[i].work;
    for (int g = 0; g < ngroups; g++) {
        if (g > 0 && groups[g].parent < 0) continue;
        items[at++] = groups[g].result;
        if (g > 0) items[at++] = groups[g].cont;
    }
    k_carry_reset();
    k_carry_stage(k_list_own(items, n));
    k_beat_iter_carry();
    KValue held = k_carry_take(0);
    if (held.tag != K_LIST) return;
    KValue* back = ((KList*)(intptr_t)held.payload)->items;
    at = 0;
    for (int i = 0; i < f->n; i++) f->at[i].work = back[at++];
    for (int g = 0; g < ngroups; g++) {
        if (g > 0 && groups[g].parent < 0) continue;
        groups[g].result = back[at++];
        if (g > 0) {
            groups[g].cont = back[at++];
            groups[g].hole = k_hole_of(groups[g].cont);
        }
    }
    kc->at_arena = k_arena;
    kc->at_blocks = (const void*)k_blocks;
}

/* Kept out of line natively: k_exec is the one caller, and inlining this
   loop there widens every k_exec call's frame and prologue, which a program
   that never forks pays on each effect it runs. Under wasm the inlined loop
   is the cheaper one, so the tab keeps it. */
#ifdef __wasm__
static KValue k_schedule(KDesc* join) {
#else
static __attribute__((noinline)) KValue k_schedule(KDesc* join) {
#endif
    /* The live fibers in spawn order, which breaks ties between equal wake
       times. A join a fiber reaches puts its members where that fiber stood,
       so a nested group that never waits runs as it would inline, and the
       work after the join takes the place of the member that finishes last. */
    KValue* first = NULL;
    int n = 0, cap = 0;
    k_flatten_join(join, &first, &n, &cap);
    KFibers f = {NULL, 0, 0};
    for (int i = 0; i < n; i++) k_fibers_insert(&f, i, 0, first[i], 0);
    free(first);
    int ngroups = 1, gcap = 8;
    KGroup* groups = malloc(sizeof(KGroup) * (size_t)gcap);
    if (!groups) k_die("out of memory growing a parallel group");
    groups[0].remaining = n;
    groups[0].result = k_none();
    groups[0].cont = k_none();
    groups[0].hole = NULL;
    groups[0].parent = -1;
    groups[0].tail = 0;
    int* spare = NULL;
    int nspare = 0, sparecap = 0;
    unsigned long long now = 0;
    /* wall-credit: real time spent computing counts against a pending
       wait, so compute overlaps sleeps in wall-clock. the transcript
       stays purely logical — only the physical wait shrinks. */
    struct timespec sched_t0;
    clock_gettime(CLOCK_MONOTONIC, &sched_t0);
    k_beat_push();
    k_carries[k_beat_depth - 1].at_arena = k_arena;
    k_carries[k_beat_depth - 1].at_blocks = (const void*)k_blocks;
    /* A fiber whose chain stopped to be staged (step kind 3) is still inside
       its step, so the pool's waking waits until the chain has finished: the
       interpreter runs the whole chain before any fiber a give woke. */
    int resuming = 0;
    while (f.n > 0) {
        k_sched_stage(&f, groups, ngroups);
        /* A take or give went through: the fibers parked on a pool try
           again, in spawn order, and nothing is stuck any more. */
        if (__builtin_expect(k_pool_moved, 0) && !resuming) {
            k_pool_moved = 0;
            k_pool_failing = 0;
            for (int i = 0; i < f.n; i++)
                if (f.at[i].wake == K_PARKED) f.at[i].wake = now;
        }
        resuming = 0;
        int pick = 0;
        for (int i = 1; i < f.n; i++) {
            if (f.at[i].wake < f.at[pick].wake) pick = i;
        }
        if (f.at[pick].wake > now) {
            /* Every fiber is parked on a pool: nothing can give or take, so
               each parked operation is woken to answer that it never will.
               The parked mark is later than any clock, so this is only ever
               asked on the way to a wait. */
            if (f.at[pick].wake == K_PARKED) {
                k_pool_failing = 1;
                for (int i = 0; i < f.n; i++) f.at[i].wake = now;
                continue;
            }
            if (getenv("KANSO_SCHED_DEBUG")) {
                fprintf(stderr, "[sched] pick=%d wake=%llu elapsed=%lld\n",
                        pick, f.at[pick].wake, k_ms_since(&sched_t0));
            }
            /* loop to the deadline: usleep may return early on a signal */
            k_out_settle();
#ifndef __wasm__
            /* Every side is waiting: an idle point runs the work-ahead pool
               (#1856), as a bare sleep does. The wall-credit below counts the
               pool's time against the wait. */
            int first_idle = !k_ahead_ran;
            k_ahead_ran = 1;
            k_ahead_pool(first_idle);
#endif
            /* a wait on sockets may leave the fiber picked still waiting,
               so the pick is made again */
            if (k_sock_waiting) {
                /* Copies go to the wait and come back, so the loop's own
                   table and clock never have their addresses taken and stay
                   in registers. The wait changes the clock and the fibers'
                   wake times, which live behind the table's pointer. */
                KFibers waited = f;
                unsigned long long then = now;
                int waited_for = k_sched_await(&waited, &then, &sched_t0);
                now = then;
                if (waited_for) continue;
            }
            for (;;) {
                long long elapsed = k_ms_since(&sched_t0);
                if ((long long)f.at[pick].wake <= elapsed) break;
                usleep((useconds_t)(((long long)f.at[pick].wake - elapsed) * 1000));
            }
            now = f.at[pick].wake;
        }
        KStep s = k_step(k_as_desc(f.at[pick].work));
        /* A chain that stopped to be staged (3) keeps its wake time. The
           stage at the top of the loop reclaims, and the pick that follows
           falls on this fiber again, since nothing else moved. A loop here
           of its own did the same and cost runbench 2.5 million
           instructions in the scheduler's code around it. */
        if (s.blocked == 1 || s.blocked == 3) {
            if (s.blocked == 1) f.at[pick].wake = now + s.ms;
            else resuming = 1;
            f.at[pick].work = s.cont;
        } else if (__builtin_expect(s.blocked == 4, 0)) {
            /* parked on a pool: it waits for a take or give to move it */
            f.at[pick].wake = K_PARKED;
            f.at[pick].work = s.cont;
        } else if (s.blocked == 2) {
            int g;
            if (nspare > 0) {
                g = spare[--nspare];
            } else {
                if (ngroups >= gcap) {
                    gcap *= 2;
                    groups = realloc(groups, sizeof(KGroup) * (size_t)gcap);
                    if (!groups) k_die("out of memory growing a parallel group");
                }
                g = ngroups++;
            }
            KValue* members = NULL;
            int m = 0, mcap = 0;
            k_flatten_join(s.join, &members, &m, &mcap);
            groups[g].remaining = m;
            groups[g].result = k_none();
            groups[g].cont = s.cont;
            groups[g].hole = s.hole;
            groups[g].parent = f.at[pick].group;
            groups[g].tail = s.cont.tag == K_DESC && k_as_desc(s.cont) == s.hole;
            k_fibers_remove(&f, pick);
            for (int i = 0; i < m; i++) k_fibers_insert(&f, pick + i, now, members[i], g);
            free(members);
        } else {
            int g = f.at[pick].group;
            k_fibers_remove(&f, pick);
            groups[g].result = k_failed_too(groups[g].result, s.value);
            groups[g].remaining--;
            /* The member that finishes a group hands its place to the work
               after the join, in the group the fiber that reached the join
               counted toward; that fiber still counts there. */
            int parent = groups[g].parent;
            if (parent < 0) continue;
            int done = groups[g].remaining == 0;
            /* One member left, nothing failed and nothing after the join:
               what the group will yield is what that member yields, so the
               member counts toward the parent from here and the group goes. A
               server's loop is this shape, each request a group the next
               request is a member of, and keeping the groups kept every
               request it had answered. */
            int passes = groups[g].remaining == 1 && groups[g].tail
                && k_not_failure(groups[g].result);
            if (done) {
                groups[g].hole->x = groups[g].result;
                k_fibers_insert(&f, pick, now, groups[g].cont, parent);
            } else if (passes) {
                int moved = 0;
                for (int i = 0; i < f.n && !moved; i++) {
                    if (f.at[i].group == g) { f.at[i].group = parent; moved = 1; }
                }
                for (int h = 1; h < ngroups && !moved; h++) {
                    if (groups[h].remaining > 0 && groups[h].parent == g) {
                        groups[h].parent = parent;
                        moved = 1;
                    }
                }
                if (!moved) k_die("a group's last member is neither a fiber nor a group");
            }
            if (done || passes) {
                groups[g].parent = -1;
                groups[g].remaining = 0;
                groups[g].cont = k_none();
                groups[g].hole = NULL;
                if (nspare >= sparecap) {
                    sparecap = sparecap ? sparecap * 2 : 8;
                    spare = realloc(spare, sizeof(int) * (size_t)sparecap);
                    if (!spare) k_die("out of memory growing a parallel group");
                }
                spare[nspare++] = g;
            }
        }
    }
    KValue result = groups[0].result;
    free(f.at); free(groups); free(spare);
    return k_beat_pop(result);
}

/* Exported (not static): the codegen prelude's inline k_truthy calls this on
   its cold path, so the die message lives in exactly one place. */
long long k_truthy_bad(KValue v) {
    /* A subtype of bool is a condition like the bool it wraps; the inline
       test sees only the wrapper's tag, so it lands here. */
    if (v.tag == K_SUB) {
        KValue b = k_sub_base(v);
        if (b.tag == K_TRUE) return 1;
        if (b.tag == K_FALSE) return 0;
    }
    k_die_got("an if condition is true or false", v);
    return 0;
}

/* Fires on every `if` condition. The codegen prelude carries an
   alwaysinline IR twin of this body (internal linkage, so the symbols never
   collide) — LTO declined to inline across the .ll/.o boundary, leaving a
   real call on the hottest path; the IR twin makes the inline deterministic.
   This copy remains for the runtime's own internal callers. */
long long k_truthy(KValue v) {
    if (v.tag == K_TRUE) return 1;
    if (v.tag == K_FALSE) return 0;
    return k_truthy_bad(v);
}

