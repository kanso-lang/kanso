#include <stdio.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <stdint.h>
#include <errno.h>
#include <time.h>
#include <dirent.h>
#include <sys/stat.h>
#include <unistd.h>

/* Whether this runtime object carries its twenty-seven counter sites. The
   `-DKANSO_COUNTERS_BUILD` comes from the caller, so `cached_runtime_object`
   keys on it; an object built one way handed to a build that wanted the other
   is a binary whose counters are half there.

   Each of the twenty-seven asks this before it asks `k_stats_on`. In a
   counting build that is a constant 1 and the test reads exactly as it did;
   in a shipped build it is a constant 0 and the compiler folds the whole
   condition away, which is worth 13,187,834 instructions on the run program
   (0.6159%) and 2,944 bytes of .text, measured by compiling this file both
   ways and linking the same IR against each.

   It sits this high up because `k_stats_dump` reads it too, and a macro used
   before it is defined is a build error rather than a wrong answer -- which is
   how the first cut of the refusal below was caught.

   `k_stats_on` itself stays defined either way. The emitted IR declares it
   `external global` in both builds -- the shipped one just has no reader
   left -- and removing the definition would be a link error rather than a
   saving. */
#ifdef KANSO_COUNTERS_BUILD
#define K_COUNTING 1
#else
#define K_COUNTING 0
#endif
/* KANSO_STRESS is set by scripts/asan/sweep.sh and by nothing that ships. A
   loop holds its garbage until a quarter megabyte has gathered, so most
   programs never rewind at all, and what a rewind frees keeps its bytes until
   something else is written there. A stress build rewinds wherever the
   compiler said it may, and overwrites what it frees. */
#ifdef KANSO_STRESS
#define K_DRIFT_MIN ((size_t)1)
#define K_DRIFT_WAIT(kc) K_DRIFT_MIN
#define K_CHAIN_WAIT(kc) K_DRIFT_MIN
#define K_FLOOR_MIN ((size_t)1 << 10)
#define K_FLOOR_WAIT(read) K_DRIFT_MIN
#define K_COHORT_MIN 1LL
#define K_SCRUB(at, n) do { if (n) memset((at), 0xA5, (size_t)(n)); } while (0)
#else
#define K_DRIFT_MIN ((size_t)1 << 18)
#define K_LAST(kc) ((kc)->last_copy + (kc)->last_read)
#define K_DRIFT_WAIT(kc) (2 * K_LAST(kc) > K_DRIFT_MIN ? 2 * K_LAST(kc) : K_DRIFT_MIN)
/* A list copied to fit takes up to four times its bytes when it next grows.
   A chain that waited for that much and no more copied the list again a few
   steps after it grew, so the wait has room for the growth and for the quarter
   megabyte any chain waits. What a stage read where it stands is not copied and
   grows in place, and waiting for as much again pays for the reading. */
#define K_CHAIN_WAIT(kc) (4 * (kc)->last_copy + 2 * (kc)->last_read + K_DRIFT_MIN)
/* A chain step whose value would copy more than this leaves it in the arena
   and takes its next mark above it. */
#define K_FLOOR_MIN ((size_t)1 << 18)
#define K_FLOOR_WAIT(read) (4 * (read) > K_DRIFT_MIN ? 4 * (read) : K_DRIFT_MIN)
#define K_COHORT_MIN (1LL << 19)
#define K_SCRUB(at, n) ((void)0)
#endif

#include <fcntl.h>
#include <signal.h>
/* A page has no processes and no sockets, and wasi has no headers for them. */
#ifndef __wasm__
#include <arpa/inet.h>
#include <dlfcn.h>
#include <netdb.h>
#include <netinet/in.h>
#include <poll.h>
#include <sys/socket.h>
#include <sys/wait.h>
#endif

#ifndef __wasm__
#include <setjmp.h>
/* Work-ahead's catch (#1856, ruled 2026-10-11). Pooled work runs while a
   fiber is parked, ahead of output the program as written prints first, so a
   death inside it cannot be allowed to end the process there. While the pool
   runs, every exit in this file comes back to `k_ahead_try` instead; the try
   empties the cells the work left half-built, and the program as written
   computes them again where it reads them and fails at that point, as it
   would have without the pool. */
static volatile int k_ahead_pooling = 0;
static sigjmp_buf k_ahead_out;
__attribute__((noreturn)) static void k_ahead_exit(int code) {
    if (k_ahead_pooling) siglongjmp(k_ahead_out, 1);
    exit(code);
}
#define exit(c) k_ahead_exit(c)
#endif

/* Contained work (#2581, ruled 2026-12-24): where a crash inside it goes. A
   step of the work sets one before it starts and takes it down when it ends;
   `up` is the work around it. Null is a crash that ends the program, and so is
   running out of stack or memory wherever it happens: those paths call
   `exit` and never ask. */
#ifndef __wasm__
typedef struct KContain { jmp_buf out; struct KContain* up; } KContain;
static KContain* k_containing = NULL;
#endif

#if defined(__aarch64__)
#include <arm_neon.h>
#elif defined(__x86_64__)
#include <tmmintrin.h>
#endif

/* ABI shared with emitted LLVM IR: %KValue = type { i64, i64 } */
typedef struct { long long tag; long long payload; } KValue;

enum { K_INT, K_FLOAT, K_TRUE, K_FALSE, K_NONE, K_REFUSED, K_STR, K_REC, K_DESC, K_LIST, K_MAP, K_CLOSURE, K_FNREF, K_BYTES, K_THUNK, K_SUB, K_DONE, K_BIG };
/* K_REFUSED is what an effect answers when the system would not do it. Its
   payload is a KStr, the reason, which `std/os` and `std/net` turn into the
   types they declare; a builtin cannot name a type a program declares. */
/* An int of either kind: a word, or a bignum past one. */
#define K_IS_INT(v) ((v).tag == K_INT || (v).tag == K_BIG)

/* `cap` is spare room the string may grow into. Zero for every string built
   the ordinary way; positive only for a builder, whose storage is malloc'd
   rather than taken from the arena so a rewind cannot reach it — the byte
   builder's arrangement. Fields are ordered and narrowed to hold the header at
   sixteen bytes: a string is the most numerous heap object a decode makes, and
   widening it moves the survivor ratio the cohort guard reads. */
typedef struct { char* data; int len; int cap; } KStr;

/* A builder's storage carries its character count in the eight bytes before
   the data, where `k_buf_of` keeps a list's header for the same reason. A
   string that will not grow caches its count in `cap`; a builder's `cap` is
   already spoken for by the room, so without this a read walks the whole
   string every time — linear per read, quadratic in a loop, and invisible to
   every allocation counter because the walk allocates nothing. The count is
   kept as bytes arrive, so nothing ever walks a builder at all. */
#define K_STR_HEAD ((long long)sizeof(long long))
#define k_str_count(s) (((long long*)(void*)(s)->data)[-1])
static long long k_str_chars(KStr* s);
static long k_str_seek(KStr* s, long long from);
/* `capw` is the capacity doubled, plus one when the storage came from malloc
   rather than the arena. The regime used to be the sign, and every push asked
   for the magnitude with a negate and a conditional move before it could
   compare; doubled, the question "is there room for `need`" is `2 * need <=
   capw` in either regime, one shifted add. Nothing else reads the word: the
   capacity goes through k_buf_cap and the regime through k_buf_malloced. */
typedef struct { long long capw; long long used; } KBuf;
static inline long long k_buf_cap(const KBuf* b) { return b->capw >> 1; }
static inline int k_buf_malloced(const KBuf* b) { return (int)(b->capw & 1); }
static inline void k_buf_set_cap(KBuf* b, long long cap, int malloced) {
    b->capw = 2 * cap + (malloced ? 1 : 0);
}
static KBuf* k_buf_of(KValue* items);
/* cap == 0 is a borrowed view; cap != 0 marks data as the body of a
   KBuf-headed buffer this value may extend at its frontier. */
typedef struct { long long len; const unsigned char* data; long long cap; } KBytes;

/* `cap` carries the room and the regime in one field, and the regime rides in
   BIT 0 rather than in the sign. Bit 0 is free because every capacity this
   field ever holds comes from k_b_append_grow's `2 * (len + n)`, clamped up to
   64 -- always even. Reading the room is then one `and` where stripping a sign
   was a `neg` and a `cmovs`, and the emitter inlines that read at ninety-three
   sites: on the run program they cost 18,024,553 instructions, 0.86%.

   0 is still a borrowed view, so `cap != 0` reads as it always did. A set bit
   marks arena storage, which the innermost rewind reclaims wholesale; a clear
   bit on a non-zero cap marks malloc, which this file frees by hand. That is
   the one question the sign used to answer, and `k_bytes_malloced` is now the
   only place that asks it. */
static inline int k_bytes_malloced(const KBytes* b) {
    return b->cap != 0 && !(b->cap & 1);
}

/* Lazy v1 (design/lazy-v1-plan.md): a conditionally-demanded binding's
   pending computation. RC'd, malloc-backed, recycled through a free list --
   never the beat arenas, so a pending thunk can't pin a rewindable region.
   Captured args are copied in at creation; the site dispatcher
   (codegen-emitted d_thunk_eval) runs the computation at first force. */
/* `forced` carries three states rather than two. See k_force for why the
   third one is a flag on the cell and not a list somewhere else. */
#define K_MEMO_NONE 0
#define K_MEMO_KEPT 1
#define K_MEMO_AT_RISK 2

typedef struct KThunk {
    long long rc;
    long long site;
    int forced;
    int argc;
    KValue result;
    /* A cell on the free list has a next one. A live cell whose answer is at
       risk has the count of laps when the answer was made (k_memo_note). */
    union {
        struct KThunk* next_free;
        long long lap;
    };
    KValue args[8];
    /* A cell the work-ahead pool made (#1856). It is how the pool holds its
       work, not a lazy binding the program has, so the thunk counters, which
       both engines must agree on, leave it out. Last, so no field the
       emitted code reads moves. */
    short pooled;
    /* The beat whose storage an at-risk answer sits in, by depth. */
    short at_depth;
    /* Who answers for this cell when no frame does (K_CELL_*, below). Zero
       for a cell its frame releases, and for one made outside every beat. */
    int held;
} KThunk;

/* A lazy binding its frame cannot release — a callback captured it, or it
   rode out in a tail call's arguments — is held by the beat it was made in.
   The beat's rewind frees every held cell no survivor reached, which the
   copy walk says by marking each cell it passes. Until then such a cell
   lived to exit, and a server made one for every request it answered. */
#define K_CELL_HELD    1 /* in a beat's registry, which owns one reference */
#define K_CELL_SEEN    2 /* a carry walk reached it since the last rewind */
#define K_CELL_TENURED 4 /* reached under tenured storage, which no later walk
                            enters: kept until the beat ends */
#define K_CELL_KEPT    8 /* copied into storage no beat owns: kept for good */
#define K_CELL_LISTED 16 /* passed once by a walk of the born list, below */
#define K_CELL_COUNTED 32 /* and what it holds counted */
#define K_CELL_DEPTH   8 /* above the flags, one more than the beat that has it */
static void k_cell_hold(KThunk* t);

/* The cells a step of contained work has made, while one is running. A frame
   that dies never releases what it held, so the crash gives these to the
   scheduler's beat, which frees the ones nothing reached (#2581). */
static KThunk** k_born = NULL;
static long long k_born_n = 0, k_born_cap = 0, k_born_from = -1;

static __attribute__((noinline)) void k_born_note(KThunk* t) {
    if (k_born_n == k_born_cap) {
        /* a cell freed and made again is listed twice, and once is enough */
        long long w = k_born_from;
        for (long long i = w; i < k_born_n; i++) {
            KThunk* b = k_born[i];
            if (b->rc > 0 && !(b->held & K_CELL_LISTED)) {
                b->held |= K_CELL_LISTED;
                k_born[w++] = b;
            }
        }
        for (long long i = k_born_from; i < w; i++) k_born[i]->held &= ~K_CELL_LISTED;
        k_born_n = w;
        if (2 * w >= k_born_cap) {
            k_born_cap = k_born_cap ? 2 * k_born_cap : 256;
            k_born = (KThunk**)realloc(k_born, sizeof(KThunk*) * (size_t)k_born_cap);
            if (!k_born) { fputs("out of memory\n", stderr); exit(1); }
        }
    }
    k_born[k_born_n++] = t;
}

static KThunk* k_thunk_free = 0;
static long long k_stat_thunk_allocs = 0;
static long long k_stat_thunk_forces = 0;
static long long k_stat_thunk_evals = 0;
static long long k_stat_thunk_frees = 0;
static long long k_stat_thunk_escaped = 0;
long long k_stat_el_parses = 0;
static long long k_stat_ryu_renders = 0;
/* renders whose digits the short path found, without ryu's multiplies; a
   merge that loses the path takes this to zero */
static long long k_stat_ryu_short = 0;
static long long k_stat_utf8_bytes = 0;
long long k_stat_find2_calls = 0;
/* JSON number spans classified by k_b_number_span, the presence counter for
   that scan: a decoder that walks its numbers a byte at a time again reads
   zero here. */
long long k_stat_number_spans = 0;
static long long k_stat_append_fast = 0;
static long long k_stat_append_rendered = 0;
static long long k_stat_append_grow = 0;
/* The tenure allocator mallocs outside every other accounting: its blocks
   move no allocation counter, no arena counter and no peak. So a change that
   released none of them read GREEN on all nine counter gates and read as a
   WIN on the instruction vein, because skipping the frees is cheaper than
   doing them. Found on 2026-09-01 by breaking k_ten_release on purpose. A
   free counter is what makes the leak visible: the block count is unmoved by
   it, the free count goes to nought. */
static long long k_stat_ten_blocks = 0;
static long long k_stat_ten_frees = 0;
/* Where a tenure block dies, which the pair above cannot say. A hand-up moves
   a depth's blocks to the depth outside, which frees them later; a release
   frees them here. Either way the block was allocated once and freed once, so
   `ten_blocks` and `ten_frees` read the same on both. Replacing the hand-up
   with a release therefore left every .mem golden byte-identical -- including
   the fixture whose own comment said such a change would turn it red. Found
   on 2026-09-22 by making the change and running the vein. */
static long long k_stat_ten_handups = 0;
static long long k_stat_chain_finds = 0;
static long long k_stat_utf8_zerocopy = 0;
/* Characters counted by walking, which a string that can cache its count
   pays once and a builder pays on every read. Quadratic when a builder is
   read in a loop, and invisible to every allocation counter — the scan
   allocates nothing. */
static long long k_stat_str_scans = 0;
static long long k_stat_str_scan_bytes = 0;
/* A position-to-offset walk that started from the remembered cursor instead
   of from the front of the string. A scan that rewinds between positions
   loses the cursor if the rewind forgets it, and the walk then starts from
   the front at every position: nothing else moves, and this reads nought. */
long long k_stat_seek_resumes = 0;
/* Indexes answered by stepping the cursor one character on, without the
   general seek: a walk by index takes this path at every character after its
   first. A merge that loses the step reads zero here. */
long long k_stat_seek_steps = 0;
static long long k_stat_carry_dedup = 0;
static long long k_stat_bytes_malloc = 0;
/* Where arena bytes go, by value shape. The totals above say how much was
   allocated; these say what it was, which is the first question every memory
   diagnosis asks. Headers and payloads count into the shape that owns them. */
static long long k_stat_sh_str = 0;
static long long k_stat_sh_rec = 0;
static long long k_stat_sh_buf = 0;
static long long k_stat_sh_map = 0;
static long long k_stat_sh_bytes = 0;
/* Bytes of block the spare list holds at its fullest. A rewind hands its
   blocks there and the next allocation takes them back, so a program whose
   blocks are reused keeps this near one block; a block nothing can reuse
   stays until the cohort ends, and this is the only counter that sees it,
   since the arena's own peak counts only blocks in use. */
static long long k_spare_bytes = 0;
static long long k_stat_spare_peak = 0;
/* Work-ahead (#1856): constants the pool forced while a fiber was parked, and
   those it dropped because the work died. A program whose pool never ran
   prints neither, so every vein without a sleep reads as it did. */
static long long k_stat_ahead_forced = 0, k_stat_ahead_dropped = 0;
static int k_ahead_ran = 0;
static long long k_stat_bytes_freed = 0;
static long long k_stat_buf_reuse = 0;
/* A map's cached sorted view is malloc'd, so no rewind reclaims it and only an
   explicit free ever will. Counting both ends makes the gap a diffed fact
   rather than a belief: view_allocs minus view_frees is memory the process is
   still holding, and on a program that builds a map per loop iteration it grew
   without bound before anything could see it. */
static long long k_stat_view_allocs = 0;
static long long k_stat_view_frees = 0;
/* Malloc-backed storage currently live, and its high-water mark. Arena
   storage rewinds away; these bytes only leave through free(), so a peak that
   scales with iteration count is a leak by definition.

   Builder buffers and map views both. The definition above always covered
   views — they are malloc'd and only free() releases them — and for a while
   the implementation counted only builders, which left the objective weighing
   memory it could not see. A term that measures less than it claims is worse
   than a missing one, because the gap reads as a zero. */
static long long k_stat_held_live = 0;
static long long k_stat_held_peak = 0;

extern KValue d_thunk_eval(long long site, KValue* args);

static KValue k_thunk_vnew(long long site, int argc, int pooled, va_list ap) {
    KThunk* t = k_thunk_free;
    if (t) {
        k_thunk_free = t->next_free;
    } else {
        t = (KThunk*)malloc(sizeof(KThunk));
    }
    if (K_COUNTING && !pooled) {
        k_stat_thunk_allocs++;
        /* A cell is malloc'd, so it is held storage like a builder's buffer
           or a map's view, and until this counted it the memory terms could
           not see a cell nobody frees. */
        k_stat_held_live += (long long)sizeof(KThunk);
        if (k_stat_held_live > k_stat_held_peak) k_stat_held_peak = k_stat_held_live;
    }
    t->rc = 1;
    t->site = site;
    t->forced = K_MEMO_NONE;
    t->argc = argc;
    t->next_free = 0;
    t->pooled = pooled;
    t->held = 0;
    if (__builtin_expect(k_born_from >= 0, 0) && !pooled) k_born_note(t);
    for (int i = 0; i < argc; i++) {
#ifdef __wasm__
        /* The emitted IR passes each argument as a first-class `%KValue`,
           which the wasm backend writes into the variadic buffer as its two
           words. The wasm32 C ABI would read a struct through a pointer, so
           the words are read as the backend wrote them. */
        t->args[i].tag = va_arg(ap, long long);
        t->args[i].payload = va_arg(ap, long long);
#else
        t->args[i] = va_arg(ap, KValue);
#endif
        /* a cell holding another cell keeps it alive */
        if (t->args[i].tag == K_THUNK) ((KThunk*)t->args[i].payload)->rc++;
    }
    KValue v;
    v.tag = K_THUNK;
    v.payload = (long long)t;
    return v;
}

KValue k_thunk_new(long long site, int argc, ...) {
    va_list ap;
    va_start(ap, argc);
    KValue v = k_thunk_vnew(site, argc, 0, ap);
    va_end(ap);
    return v;
}

/* A cell no frame releases: the beat it is made in holds it. */
KValue k_thunk_new_held(long long site, int argc, ...) {
    va_list ap;
    va_start(ap, argc);
    KValue v = k_thunk_vnew(site, argc, 0, ap);
    va_end(ap);
    k_cell_hold((KThunk*)v.payload);
    return v;
}

/* A cell `ahead::pool` binds ahead of a chain, for the pool to force. */
KValue k_thunk_new_pooled(long long site, int argc, ...) {
    va_list ap;
    va_start(ap, argc);
    KValue v = k_thunk_vnew(site, argc, 1, ap);
    va_end(ap);
    return v;
}

/* A constant that names itself hands its own cell out while it is still
   being built, and the cell has to answer for itself. `k_caf_init` seeds
   every cell with one of these before it runs any builder, so a mention
   during the build loads a thunk rather than the zeroed global — which is an
   integer zero, and reads as one. Demanding it is the failure the oracle
   reports; holding it without demanding it renders as any pending cell. */
/* It calls exit, and saying so is worth instructions rather than tidiness.
   Unmarked, clang inlines the fprintf and the exit into every caller that
   validates a tag — so a hot runtime entry builds a frame and saves the
   registers that error path needs before it can test anything, and pays for
   them on the path that never dies. */
__attribute__((noreturn, noinline)) void k_die(const char* msg);
/* What a crash says, in printf's words: the message, and the place under it.
   It ends the program, or the contained work it happened in. */
__attribute__((noreturn, noinline, cold, format(printf, 1, 2))) static void k_crash(const char* fmt, ...);
/* The runtime ran out of memory. Nothing contains that. */
__attribute__((noreturn, noinline, cold)) static void k_out_of_memory(const char* doing);
/* The runtime disagrees with itself, and nothing it says after is to be
   trusted. Nothing contains that either. */
__attribute__((noreturn, noinline, cold)) void k_broken(const char* how);
extern const char* k_site;
extern int k_site_id;
/* The site last stamped. Compiled code stores an id, which the program's
   own table maps to the literal; a runtime path that carries the literal
   stores it in k_site and zeroes the id. */
extern const char* k_site_name(long long id);
static inline const char* k_site_now(void) {
    return k_site_id ? k_site_name(k_site_id) : k_site;
}
/* The place a stack overflow names: the outermost cycle that grows the stack
   and is still active (src/deep.rs). */
extern const char* k_deep_site;

/* The place spelled for a reader, or NULL when no growing cycle was entered.
   The page's host calls it after the wasm call stack traps. */
const char* k_deep_place(void) {
    return k_deep_site;
}
const char* k_deep_place(void);

enum { K_SITE_BLACKHOLE = -1, K_SITE_LET_GO = -2 };

/* A counting build run with KANSO_CELL_CHECK set never hands a freed cell out
   again. It marks the cell instead, and a read of a marked cell dies saying
   so, where a cell handed out again would answer with some other binding's
   value. It is how a rewind that frees a cell something still holds is
   found. */
static int k_cell_check = 0;
#define K_CELL_CHECKING (K_COUNTING && k_cell_check)

/* The constants being built, innermost last, each by its ready flag. A
   constant that dies half-built and is caught goes back to unbuilt, so what
   reads it next builds it again and dies as it would have. */
static char** k_caf_building = NULL;
static long long k_caf_depth = 0, k_caf_room = 0;

static __attribute__((noinline, cold)) void k_caf_abandon(long long depth) {
    while (k_caf_depth > depth) *k_caf_building[--k_caf_depth] = 0;
}

KValue k_caf_begin(char* ready) {
    if (k_caf_depth == k_caf_room) {
        k_caf_room = k_caf_room ? 2 * k_caf_room : 8;
        k_caf_building = (char**)realloc(k_caf_building, sizeof(char*) * (size_t)k_caf_room);
        if (!k_caf_building) { fputs("out of memory\n", stderr); exit(1); }
    }
    k_caf_building[k_caf_depth++] = ready;
    *ready = 1;
    KThunk* t = (KThunk*)malloc(sizeof(KThunk));
    if (!t) { fputs("out of memory\n", stderr); exit(1); }
    t->rc = 1;
    t->site = K_SITE_BLACKHOLE;
    t->forced = K_MEMO_NONE;
    t->argc = 0;
    t->next_free = 0;
    t->pooled = 0;
    t->held = 0;
    KValue v;
    v.tag = K_THUNK;
    v.payload = (long long)t;
    return v;
}

static void k_thunk_drop_args(KThunk* t);

static void k_thunk_release_cell(KThunk* t) {
    if (--t->rc > 0) return;
    k_thunk_drop_args(t);
    if (K_COUNTING && !t->pooled) {
        k_stat_thunk_frees++;
        k_stat_held_live -= (long long)sizeof(KThunk);
    }
    if (K_CELL_CHECKING) {
        t->site = K_SITE_LET_GO;
        t->forced = K_MEMO_NONE;
        return;
    }
    t->next_free = k_thunk_free;
    k_thunk_free = t;
}

static void k_thunk_drop_args(KThunk* t) {
    for (int i = 0; i < t->argc; i++) {
        if (t->args[i].tag == K_THUNK) k_thunk_release_cell((KThunk*)t->args[i].payload);
    }
    t->argc = 0;
}

/* The frame epilogue for a releasable lazy binding: free the cell unless
   the frame's result IS the cell — the returned-thunk case, which escapes
   upward and is counted rather than freed. */
/* A cell handed onward in a tail call outlives its frame by design;
   count it so live-to-exit cells are always attributable. */
void k_thunk_note_escape(KValue cell) {
    if (cell.tag != K_THUNK) return;
    if (K_COUNTING) k_stat_thunk_escaped++;
    k_cell_hold((KThunk*)cell.payload);
}

KValue k_thunk_release_unless(KValue cell, KValue result) {
    if (cell.tag != K_THUNK) return result;
    if (result.tag == K_THUNK && result.payload == cell.payload) {
        if (K_COUNTING) k_stat_thunk_escaped++;
        k_cell_hold((KThunk*)cell.payload);
        return result;
    }
    k_thunk_release_cell((KThunk*)cell.payload);
    return result;
}

KValue k_render(KValue v, long long quote);
static KValue k_bytes_view(const unsigned char* data, long long len);
/* Whether `from..to`, 1-based and inclusive, lies inside `len` elements:
   1 <= from <= to <= len. A length is never negative, so as unsigned
   compares this is `from - 1 < to` and `to <= len`: a `from` below one wraps
   to the top of the range and fails the first, a negative `to` fails the
   second. The signed spelling was three compares folded through `setcc` and
   `or`, 861,498 times a run at the head of the decoder's token path. */
/* Where a slice may start: from position 1 to one past the end, where the
   empty range sits. A start before 1 is outside the value, as a start past
   that empty range is (#1890, and bc's report on #2088). One unsigned compare
   answers both, because a `from` below 1 wraps to the top of the range. */
static inline __attribute__((always_inline)) int k_starts_outside(long long from,
                                                                  long long len) {
    return (unsigned long long)from - 1 > (unsigned long long)len;
}

static inline __attribute__((always_inline)) int k_span_in(long long from, long long to,
                                                           long long len) {
    return (unsigned long long)from - 1 < (unsigned long long)to &&
           (unsigned long long)to <= (unsigned long long)len;
}

static int k_utf8_bad(const char* data, long long len, long long* chars);
static inline void k_str_seed_count(KStr* s, long long chars);
KValue k_render(KValue v, long long quote);
KValue k_b_render_value(KValue v);

/* A cell whose value was built inside the innermost beat cannot be memoized
   outright: the loop rewinds between iterations, and the memo would point at
   reclaimed arena while the cell still said it was forced. Declining it
   outright is what that used to mean, and the cost is one whole evaluation on
   every later force — in the streaming shape, once a block. sha256 forces one
   cell sixty-four times a block and evaluated it sixty-four times.

   So the memo is kept and marked AT RISK instead, with the depth of the beat
   whose storage it sits in and the count of laps when it was made. That beat's
   next rewind counts a lap, and so does the rewind of any beat outside it. The
   next force compares the two, so it learns whether the answer is still there
   without the rewind looking for the cell.

   The address alone cannot say. After a rewind the loop hands the same
   addresses out again, and until 2026-12-26 a force that found its answer's
   address in the live arena read whatever the lap had written there (#2649).

   A list of at-risk cells checked at each rewind would be the other shape and
   is worse: a cell is refcounted and can be freed and handed out again while
   the list still names it, so the list would have to be kept in step with the
   free list. The flag rides on the cell and cannot go stale.

   The captures are NOT dropped for an at-risk memo, because a cell that may be
   asked to run again has to still have them. */
static int k_memo_outlives(KValue result);

/* Is an at-risk memo's answer still where it was left? No beat from its own
   outwards may have counted a lap since. Storage outside the arena — a
   builder's malloc, tenured bytes — reads as gone, which costs a recompute and
   is never wrong. */
static int k_memo_still_there(KThunk* t);
static void k_memo_note(KThunk* t);

/* Whether a force has read an at-risk answer. That answer may sit in the
   storage of a beat further out than the innermost, so a cell whose own answer
   came from one is asked about every mark; any other answer that outlives the
   innermost beat was handed to the cell, and lives as long as the cell. */
static int k_memo_met = 0;

/* The cold half, kept out of line. Everything but "the memo is standing" is
   here, because k_force is called once per demanded cell and the caller pays
   for its size: growing it past what the inliner will take cost deepbench
   4,375,985 instructions, 0.60% of the run, with no counter moving at all. */
KValue k_force(KValue v);

static __attribute__((noinline)) KValue k_force_slow(KThunk* t) {
    if (t->forced == K_MEMO_AT_RISK) {
        if (k_memo_still_there(t)) { k_memo_met = 1; return t->result; }
        t->forced = K_MEMO_NONE;
    }
    if (t->site == K_SITE_BLACKHOLE) { k_site = 0; k_site_id = 0; k_die("a lazy binding demands its own value"); }
    if (K_CELL_CHECKING && t->site == K_SITE_LET_GO) k_broken("a lazy binding was read after its cell was freed");
    if (K_COUNTING && !t->pooled) k_stat_thunk_evals++;
    int met = k_memo_met;
    k_memo_met = 0;
    KValue answer = d_thunk_eval(t->site, t->args);
    /* The computation can answer with a cell of its own: a deferred binding
       handed back through a pass-through arm is the next call's deferred
       binding. Scrutiny wants the value at the end of that chain, which is
       what the interpreter's force has always walked to. */
    answer = k_force(answer);
    t->result = answer;
    int outlives = k_memo_outlives(answer);
    k_memo_met |= met;
    if (!outlives) {
        k_memo_note(t);
        return t->result;
    }
    t->forced = K_MEMO_KEPT;
    /* the computation ran; its captures are done */
    k_thunk_drop_args(t);
    return t->result;
}

KValue k_force(KValue v) {
    if (v.tag != K_THUNK) return v;
    KThunk* t = (KThunk*)v.payload;
    if (K_COUNTING && !t->pooled) k_stat_thunk_forces++;
    if (t->forced == K_MEMO_KEPT) return t->result;
    return k_force_slow(t);
}

/* A constructor slot is where a knot ties, so a field still being computed is
   stored rather than demanded. Every other site demands: reaching a blackhole
   anywhere else is the error the blackhole exists to report. */
KValue k_force_unless_black(KValue v) {
    if (v.tag == K_THUNK) {
        KThunk* t = (KThunk*)v.payload;
        if (!t->forced && t->site == K_SITE_BLACKHOLE) return v;
    }
    return k_force(v);
}

typedef struct { long long len; KValue* items; } KList;
/* A map is built by appending pairs to a frontier-shared buffer in O(1) (like
   lists), leaving them unsorted with possible duplicate keys. The canonical
   sorted-and-deduped view is computed once on first read and cached; appends
   invalidate it. Appending never reorders, so older shorter views stay valid;
   the sorted view is a fresh buffer, so no shared mutation. This turns object
   construction from O(n^2) copies into O(n) appends plus one O(n log n) sort. */
typedef struct {
    long long len;        /* raw appended pair count (unsorted, dups allowed) */
    KValue* pairs;        /* k_buf-backed, frontier-shared like list items */
    KValue* sorted;       /* cached sorted+deduped [k v k v...], or NULL */
    long long sorted_len; /* deduped entry count */
} KMap;
/* The closure calling convention. `preserve_none` (LLVM 19) lets a closure
   body clobber every register, so its callee-saved prologue disappears and
   the caller keeps what it needs instead -- worth 3.06% of encodebench and
   1.57% of the consolidated run program, measured 2026-09-06. The host's
   clang is whatever the host has, so the build PROBES for the keyword and
   defines this to nothing when it is absent; every site that stores, passes
   or calls a closure pointer carries it, and a mismatch is a miscompile
   rather than a slowdown. The fnref family (`r->fn`, no env parameter) is
   deliberately NOT converted: the emitted fast arm tests for a closure tag
   before it calls, so the two families never meet. */
#ifdef KANSO_PRESERVE_NONE
#define K_CLOSCC __attribute__((preserve_none))
#else
#define K_CLOSCC
#endif

/* A few of the doors the program calls take the same convention, so they
   save nothing the caller does not keep. Each was measured on its own on the
   run program under clang 19, against the program's functions already on
   preserve_none: `append_rendered` -4,998,510 instructions, `entries`
   -4,571,478, `utf8` -2,157,799 and `to_float_slice` -1,113,156. The same
   trial made `at` dearer by 9,209,935 and `utf8_slice_raw` by 4,306,698,
   because their callers keep more live across the call than the callee used
   to save, so they stay on the C convention. `append_string_mut` joined
   later, measured the same way on the run program: -2,228,335. The two slice
   parsers the decoder's number twins call are inlined into them in a release
   build, so their convention is the C one. build.rs reads the functions
   defined with `K_DOORCC` into `PRESERVE_NONE_DOORS`, and the emitter writes
   the keyword on the declares and calls of exactly those. */
#define K_DOORCC K_CLOSCC

/* `fn` is the wrapper C calls through. `body` is the lambda itself on the
   tailcc convention, for a call in tail position to jump to: the wrapper is
   a frame of its own, and a loop that hands itself on through a lambda ran
   the toml port out of stack. Runtime-built closures have no body, and a
   call to one goes through `fn`. The two counts are ints so the body fits
   in the 32 bytes the struct already took, and no allocation grows. */
typedef struct {
    KValue (K_CLOSCC *fn)(void*, KValue);
    void* env;
    int ncaps;
    int arity;
    void* body;
} KClosure;
/* A named group handed out as a value. The emitter writes one of these per
   wrapper as a static, so the collector never sees it, and it carries the
   name because the group's diagnostic says which group. `builtin` says which
   sentence a wrong argument count gets: a group's arms are what did not
   match, where a builtin takes one count and can say which. A group whose
   arms take more than one count is handed out as one value, as the
   interpreter hands it out: `next` names the same group's wrapper at the
   next count, and a call walks to the one it was given arguments for. */
typedef struct { void* fn; long long arity; const char* name; long long builtin; const void* next; } KFnref;
typedef struct { long long type_id; long long nfields; KValue* fields; } KRec;
/* A nominal subtype wrapper: transparent to every consumer, visible only
   to dispatch, which walks the chain and prefers nearer declarations. */
typedef struct { long long type_id; KValue inner; } KSub;
typedef struct KDesc KDesc;
struct KDesc { long long dtag; KValue x; KValue y; };
/* dtag: 0 print, 2 args, 3 stdin, 4 read_file, 5 write_file, 6 bind,
   7 join, 8 sleep, 9 random, 10 nil, 11 write (stdout, no newline),
   12 write_err, 13 env, 14 exists, 15 list_dir, 16 now, 17 run,
   18 is_dir, 19 make_dir, 20 listen, 21 accept, 22 net_read, 23 net_write,
   24 net_close, 25 await (a started child, inside a group), 26 start,
   27 kill, 28 net_port,
   30 read_bytes,
   31 settled (a box already holding its answer: what `effect v` was handed),
   32 read_line, 33 modified, 34 dial, 35 net_read_bytes, 36 net_secure,
   37 pool_make, 38 pool_take, 39 pool_give, 40 random_bytes, 41 net_peer,
   42 a net_write the scheduler holds part done (x: the write, y: bytes gone),
   43 exit, 44 contain (x: what is left of the contained work),
   45 concur (x: list of member descs/values, y: continuation),
   46 concur_resume (x: list of settled results, y: continuation) */

static KValue k_mklist(long long n, KValue* items);
static KValue* k_buf(long long cap);
static KValue k_list_own(KValue* items, long long n);
KValue k_call0(KValue f);
KValue k_call1(KValue f, KValue a);
static KValue k_call_chunked(KValue k, long long n, KValue* vals);
static KValue k_partial_apply(KClosure* p, long long n, KValue* fresh);
static KValue k_partial_run(KClosure* p);
KValue k_closure(KValue (K_CLOSCC *fn)(void*, KValue), long long arity, long long ncaps, KValue* caps, void* body);
KValue k_env_get(void* env, long long i);
static KValue* k_map_sorted(KMap* m, long long* out_len);
static inline int k_map_has_gone(KMap* m);
static void k_map_close_gone(KMap* m);

/* The arena is a chain of blocks, newest first; allocation bumps in the head
   block. k_beat_boundary rewinds the chain to a snapshot taken on its first
   call, retiring newer blocks to a spare pool for reuse — a steady-state loop
   recycles the same warm pages instead of marching through cold memory. If no
   boundary is ever signalled the arena only grows, exactly as before. */
/* `host` is set on a tail: the unused end of a block, split off to stay the
   bump region when an oversize allocation is given a block of its own. Real
   blocks leave it null. `below` counts the blocks under this one. `unused` is
   what was left of the block when a newer one was opened, and says nothing
   while it is the newest. */
typedef struct KBlock { struct KBlock* next; size_t cap; struct KBlock* host; unsigned below, unused; } KBlock;
KBlock* k_blocks = NULL;
extern int k_beat_depth;

/* Where the innermost mark's lap begins in the block the arena is in, and the
   bytes from there to the block's end: at the mark, or at the block's start
   once the lap has opened one. Too high is safe and too low is not, so a depth
   with no mark of its own says the bump pointer. Outside every loop it is the
   whole address space. */
const char* k_lap_from = NULL;
unsigned long long k_lap_room = ~0ull;
static const void* k_lap_young = NULL;
static const char* k_lap_young_ptr = NULL;

static KBlock* k_spare = NULL;

/* The live chain sorted by address, for the survival questions once the chain
   is long. Each block's `pad` holds its position in the chain counted from the
   oldest, so "is this block older than the mark's" is one compare. A program
   whose arena only grows -- an interpreter that never frees its heap -- built
   a chain of hundreds of blocks, and every survival check walked it: the lox
   port's loop of 40,000 passes took 30.6 s with the lap carry and 1.9 s with
   64 MiB blocks. Below K_BIDX_WALK blocks the walk is kept, because the hot
   paths ask with a chain of one or two and a search would only cost them. */
#define K_BIDX_WALK 8
static KBlock** k_bidx = NULL;
static long long k_bidx_n = 0, k_bidx_cap = 0;

static void k_bidx_link(KBlock* b) {
    b->below = b->next ? b->next->below + 1 : 0;
    if (k_bidx_n == k_bidx_cap) {
        k_bidx_cap = k_bidx_cap ? 2 * k_bidx_cap : 64;
        k_bidx = realloc(k_bidx, sizeof(KBlock*) * (size_t)k_bidx_cap);
        if (!k_bidx) { fputs("out of memory\n", stderr); exit(1); }
    }
    long long i = k_bidx_n;
    while (i > 0 && k_bidx[i - 1] > b) { k_bidx[i] = k_bidx[i - 1]; i--; }
    k_bidx[i] = b;
    k_bidx_n++;
}

static void k_bidx_unlink(KBlock* b) {
    long long i = 0;
    while (i < k_bidx_n && k_bidx[i] != b) i++;
    if (i == k_bidx_n) return;
    for (; i + 1 < k_bidx_n; i++) k_bidx[i] = k_bidx[i + 1];
    k_bidx_n--;
}

/* The live block holding q, or NULL. */
static __attribute__((noinline)) KBlock* k_bidx_find(const char* q) {
    if (K_COUNTING) k_stat_chain_finds++;
    long long lo = 0, hi = k_bidx_n;
    while (hi - lo > 1) {
        long long mid = (lo + hi) / 2;
        if ((const char*)k_bidx[mid] <= q) lo = mid; else hi = mid;
    }
    if (k_bidx_n == 0 || (const char*)k_bidx[lo] > q) return NULL;
    KBlock* b = k_bidx[lo];
    const char* start = (const char*)(b + 1);
    return q >= start && q < start + b->cap ? b : NULL;
}

static inline int k_chain_long(void) {
    return k_blocks && k_blocks->below >= K_BIDX_WALK;
}
/* bytes held by the live chain, and the most it ever held: the process's
   deterministic peak, the number the one-shot welfare term watches */
long long k_live_block_bytes = 0;
static long long k_stat_peak_block_bytes = 0;
static long long k_stat_cohort_frees = 0;
static long long k_stat_cohort_kept = 0;
/* One remembered position, so a forward sweep over a string does not restart
   at the front. It names its string by address, which is only meaningful for
   as long as that address means that string — so `k_beat_rewind` forgets it
   when the string sits above the mark, because the arena hands those
   addresses back and the next allocation there is a different string.

   This used to say a reset was unnecessary, on the grounds that a string
   whose bytes changed is a builder and a builder never qualifies. The string
   whose bytes change across a rewind is not a builder; it is somebody else,
   wearing the address. `text/slice s 5 5` then answered `g` where the
   interpreter answered `e`.

   A single cell is safe because the scheduler is green — every fibre runs on
   the one thread — and it would need to move into the fibre if that ever
   stopped being true. */
KStr* k_seek_str = NULL;
long long k_seek_char = 0;
long k_seek_byte = 0;

char* k_arena = NULL;

static inline void k_lap_at(const char* from, unsigned long long room) {
    k_lap_from = from;
    k_lap_room = room;
}
/* The emitted IR reads and writes this as an i64, which is size_t on a 64-bit
   host and twice it on wasm32. The native declaration stays size_t: spelled
   `unsigned long long`, the same width under another name, it took 16 bytes
   off every benchmark's machine code and moved twelve of the fourteen work
   rows, deepbench up by 324,000 instructions. */
#ifdef __wasm__
unsigned long long k_arena_left = 0;
#else
size_t k_arena_left = 0;
#endif

/* Cost counters: every value is an exact, machine-independent constant for a
   deterministic program, so they golden like output does. KANSO_COUNTERS=1
   dumps them to stderr at exit; CI diffs the dump against a committed cost
   golden — a performance ratchet with no clock in it. */
static long long k_stat_allocs = 0;
static long long k_stat_alloc_bytes = 0;
static long long k_stat_blocks = 0;
static long long k_stat_perm_allocs = 0;
long long k_stat_beat_iters = 0;
static long long k_stat_evac_bytes = 0;
static long long k_stat_evac_allocs = 0;
/* What DECIDING costs, where evac_allocs and evac_bytes count what copying
   costs. k_slots_survive reads a node's whole immediate interior on every ask
   and nothing in the tree bounds how often it is asked, so a loop carrying a
   list that grows with its input asks a question that grows with it. On the
   8,192-byte digest, with the carry tier admitted on the branch that was
   declined for other reasons, that was 33,024 asks of 8,256 slots —
   272,646,144 examinations finding zero heap slots — against 33,827
   allocations that actually evacuated. Every counter beside this one read that
   workload as nearly free.

   Slots examined rather than calls made, because the calls were linear and the
   slots were not; and slots rather than bytes, because this counts an
   algorithm-level step that no platform can widen.

   It costs about two retired instructions per slot examined, which is the
   branch itself: basket rises 32,004 on 16,002 slots and pendbench 236,166 on
   118,087, both exactly twice. Accumulating once at the exit instead was
   measured and is not cheaper — same two per slot on both — so the count
   stays where it is read. */
static long long k_stat_survive_slots = 0;
/* The two in-place writers are the decode kernels, and neither had a presence
   counter: a doubling of either is invisible to `allocs`, because the fast
   path allocates nothing. Counted by PATH, so the diff also says when a write
   stops taking the fast one. */
static long long k_stat_put_mut_fast = 0;
static long long k_stat_put_mut_grow = 0;
static long long k_stat_push_mut_fast = 0;
static long long k_stat_push_mut_slow = 0;
/* Pairs `k_b_delete_mut` marked dead where they stand: the in-place delete's
   presence. Printed only by a run that made one, so the many veins that
   never delete in place read as they did before it existed. */
static long long k_stat_delete_marks = 0;
/* A wait the scheduler made on the sockets its fibers were waiting for,
   rather than asking each again a millisecond later (#2405). */
static long long k_stat_sock_waits = 0;
/* Crashes that contained work ended with (#2581), counted by both engines. */
static long long k_stat_crashes_contained = 0;
/* `list/tie` calls now building (numbers.c), which a caught crash puts back. */
static long long k_tie_depth = 0;
/* Calls `std/base64` made on the runtime's two kernels: their presence.
   Printed only by a run that made one. */
static long long k_stat_base64 = 0;
/* Calls `text/replace` made on the runtime's kernel: its presence. Printed
   only by a run that made one. */
static long long k_stat_replace = 0;

static void k_stats_dump(void);

static void k_stats_on_signal(int sig) {
    (void)sig;
    fprintf(stderr, "--- counters on request ---\n");
    k_stats_dump();
}

/* Live and peak bytes of malloc-backed accumulator storage — the dimension
   every counter here was blind to while a real workload held 3.6 GB. */
static long long k_perm_live = 0, k_perm_peak = 0;

static void k_stats_dump(void) {
    /* A shipped binary has no counters to report, and the dangerous answer is
       not zero -- it is a block that looks right. The runtime's own sites are
       what this function prints, and they are compiled out here while the
       emitted fast paths were already gone, so every row a runtime site owns
       would read correctly and the ones an inlined path owns would not. On
       escapebench that was push_mut_fast 0 against 3,000 and push_mut_slow
       12,000 against 1,200,000, with twenty-odd rows agreeing either way: a
       reader has no reason to distrust the two that do not. So say so and
       print nothing. */
    if (!K_COUNTING) {
        fprintf(stderr,
            "counters: this binary was built without them, so there is "
            "nothing to report.\nbuild it with `kanso build --counters` "
            "and run that.\n");
        return;
    }
    fprintf(stderr, "allocs=%lld\n", k_stat_allocs);
    fprintf(stderr, "alloc_bytes=%lld\n", k_stat_alloc_bytes);
    fprintf(stderr, "arena_blocks=%lld\n", k_stat_blocks);
    fprintf(stderr, "arena_peak_bytes=%lld\n", k_stat_peak_block_bytes);
    fprintf(stderr, "cohort_frees=%lld\ncohort_kept=%lld\n", k_stat_cohort_frees, k_stat_cohort_kept);
    fprintf(stderr, "perm_allocs=%lld\n", k_stat_perm_allocs);
    fprintf(stderr, "beat_iters=%lld\n", k_stat_beat_iters);
    fprintf(stderr, "evac_allocs=%lld\nevac_bytes=%lld\nsurvive_slots=%lld\n",
            k_stat_evac_allocs, k_stat_evac_bytes, k_stat_survive_slots);
    fprintf(stderr,
        "put_mut_fast=%lld\nput_mut_grow=%lld\npush_mut_fast=%lld\npush_mut_slow=%lld\n",
        k_stat_put_mut_fast, k_stat_put_mut_grow,
        k_stat_push_mut_fast, k_stat_push_mut_slow);
    fprintf(stderr,
        "thunk_allocs=%lld\nthunk_forces=%lld\nthunk_evals=%lld\n"
        "thunk_frees=%lld\nthunk_escaped=%lld\nthunk_live_exit=%lld\n"
        "el_parses=%lld\nryu_renders=%lld\nryu_short=%lld\nutf8_bytes=%lld\n"
        "find2_calls=%lld\nnumber_spans=%lld\nappend_fast=%lld\nappend_grow=%lld\n"
        "append_rendered=%lld\n"
        "utf8_zerocopy=%lld\ncarry_dedup=%lld\nbytes_malloc=%lld\nbytes_freed=%lld\n"
        "perm_live_bytes=%lld\nperm_peak_bytes=%lld\n",
        k_stat_thunk_allocs, k_stat_thunk_forces, k_stat_thunk_evals,
        k_stat_thunk_frees, k_stat_thunk_escaped,
        k_stat_thunk_allocs - k_stat_thunk_frees, k_stat_el_parses,
        k_stat_ryu_renders, k_stat_ryu_short, k_stat_utf8_bytes, k_stat_find2_calls,
        k_stat_number_spans,
        k_stat_append_fast, k_stat_append_grow, k_stat_append_rendered,
        k_stat_utf8_zerocopy,
        k_stat_carry_dedup, k_stat_bytes_malloc, k_stat_bytes_freed,
        k_perm_live, k_perm_peak);
    fprintf(stderr, "str_scans=%lld\nstr_scan_bytes=%lld\nseek_resumes=%lld\nseek_steps=%lld\n",
            k_stat_str_scans, k_stat_str_scan_bytes, k_stat_seek_resumes, k_stat_seek_steps);
    fprintf(stderr, "buf_reuse=%lld\nheld_peak_bytes=%lld\n", k_stat_buf_reuse, k_stat_held_peak);
    fprintf(stderr, "view_allocs=%lld\nview_frees=%lld\n",
            k_stat_view_allocs, k_stat_view_frees);
    fprintf(stderr, "ten_blocks=%lld\nten_frees=%lld\nten_handups=%lld\nchain_finds=%lld\n",
            k_stat_ten_blocks, k_stat_ten_frees, k_stat_ten_handups, k_stat_chain_finds);
    fprintf(stderr,
        "sh_str=%lld\nsh_rec=%lld\nsh_buf=%lld\nsh_map=%lld\nsh_bytes=%lld\n",
        k_stat_sh_str, k_stat_sh_rec, k_stat_sh_buf, k_stat_sh_map, k_stat_sh_bytes);
    fprintf(stderr, "spare_peak_bytes=%lld\n", k_stat_spare_peak);
    if (k_stat_delete_marks) fprintf(stderr, "delete_marks=%lld\n", k_stat_delete_marks);
    if (k_stat_sock_waits) fprintf(stderr, "sock_waits=%lld\n", k_stat_sock_waits);
    if (k_stat_crashes_contained)
        fprintf(stderr, "crashes_contained=%lld\n", k_stat_crashes_contained);
    if (k_stat_base64) fprintf(stderr, "base64_calls=%lld\n", k_stat_base64);
    if (k_stat_replace) fprintf(stderr, "replace_calls=%lld\n", k_stat_replace);
    if (k_ahead_ran) {
        fprintf(stderr, "ahead_forced=%lld\nahead_dropped=%lld\n",
                k_stat_ahead_forced, k_stat_ahead_dropped);
    }
}

/* A one-shot boundary returns its garbage to the allocator. A cohort
   rewind's spare blocks have no hot loop waiting to recycle them, and
   megabytes of dead pages held in spare are exactly the peak the license
   exists to cut. Hot-loop rewinds never call this; they keep their warm
   pages. */
static void k_spare_release(int keep) {
    KBlock** link = &k_spare;
    for (KBlock* b = *link; b; b = *link) {
        if (keep > 0) {
            keep--;
            link = &b->next;
            continue;
        }
        *link = b->next;
        if (K_COUNTING) k_spare_bytes -= (long long)b->cap;
        free(b);
    }
}

/* An oversize block is the exact size of the value it was opened for, so a
   value that grows a little each pass -- a string a loop appends to -- asks
   for a few bytes more than any block the last rewind gave back. Every pass
   opened a new block while the old ones waited in the spare list for the
   cohort to end. A loop appending a byte a pass to a 1 MiB string held 777 MB
   at 6,000 passes with an arena peak of 3 MB. So when an oversize request
   misses, the oversize spares smaller than it are freed. Standard 1 MiB spares
   are kept for the refills they serve. */
static __attribute__((noinline, cold)) void k_spare_drop_short(size_t need) {
    KBlock** link = &k_spare;
    for (KBlock* b = *link; b; b = *link) {
        if (b->cap > (size_t)(1 << 20) && b->cap < need) {
            *link = b->next;
            if (K_COUNTING) k_spare_bytes -= (long long)b->cap;
            free(b);
            continue;
        }
        link = &b->next;
    }
}

/* A newer block is about to be opened on top of the newest. */
static inline void k_block_leave(size_t left) {
    k_blocks->unused = left < ~0u ? (unsigned)left : ~0u;
}

static void k_arena_push(size_t need) {
    KBlock** link = &k_spare;
    while (*link && (*link)->cap < need) link = &(*link)->next;
    KBlock* b = *link;
    if (b) {
        *link = b->next;
        if (K_COUNTING) k_spare_bytes -= (long long)b->cap;
    } else {
        if (need > (size_t)(1 << 20)) k_spare_drop_short(need);
        b = malloc(sizeof(KBlock) + need);
        if (!b) { fputs("out of memory\n", stderr); exit(1); }
        b->cap = need;
        b->host = NULL;
        if (K_COUNTING) k_stat_blocks++;
    }
    if (k_blocks) k_block_leave(k_arena_left);
    b->next = k_blocks;
    k_blocks = b;
    k_bidx_link(b);
    k_live_block_bytes += (long long)b->cap;
    if (K_COUNTING && k_live_block_bytes > k_stat_peak_block_bytes) {
        k_stat_peak_block_bytes = k_live_block_bytes;
    }
    k_arena = (char*)(b + 1);
    k_arena_left = b->cap;
    if (k_beat_depth) k_lap_at(k_arena, k_arena_left);
}

int k_stats_on = -1;

static inline void k_buf_drop(KBuf* b) {
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) k_stat_bytes_freed++;
    k_perm_live -= (long long)(sizeof(KBuf) + sizeof(KValue) * (size_t)k_buf_cap(b));
    free(b);
}

/* The outgrown buffer of an accumulator came from malloc, and its release
   is the rare arm of a grow: one call in sixteen on the run program. */
static __attribute__((noinline, cold, preserve_most)) void k_buf_release(KBuf* b) {
    k_buf_drop(b);
}

/* The counter switch is read once, before main and before anything a program
   does can consult it.

   It used to initialise itself lazily on the first allocation, inside
   k_alloc — which is inlined into every hot caller there is. So every loop
   that allocated carried a WRITE to this global, and a loop that writes a
   global cannot have any read of that global hoisted out of it. Every
   counter check in every hot loop reloaded and re-tested it once an
   iteration, on release runs where the counters are off and the answer never
   changes. Setting it here, from a constructor that runs ahead of every entry
   point this file has, leaves the global written-once and lets the loads
   hoist.

   It also fixes what the counted run reports. Every counting site tests
   `k_stats_on > 0`, and -1 fails that test, so everything that happened
   before the first arena allocation went uncounted — one byte malloc and
   sixteen bytes of shared string on basket, and thirty-two to forty-eight
   bytes of shared buffer on three others. Those are the counters moving to
   what was always true. */
__attribute__((constructor)) static void k_stats_switch(void) {
    k_stats_on = getenv("KANSO_COUNTERS") != NULL;
    k_cell_check = K_COUNTING && getenv("KANSO_CELL_CHECK") != NULL;
}

/* The refill path stays out of line; the bump inlines into every hot
   caller. Counters, when enabled, are exact: both paths count.

   preserve_most makes the refill save every register it touches, so a
   caller keeps its live values in caller-saved registers across the call.
   Without it a hot function whose only call was this one pinned its values
   in callee-saved registers and opened with pushes for a path a run takes
   about a thousand times: four instructions a call left k_b_slice_raw,
   k_map_lit, k_rec, k_b_append_slice and k_b_push on runbench, and the
   refill paid twelve a call over 1,278 calls. The six cold helpers that
   carry the attribute are the ones a hot function calls and nothing else. */
/* An allocation larger than a block gets a block of exactly its size, and
   that block used to become the bump region with nothing left in it, so the
   next small allocation opened a fresh 1 MiB block while the one before still
   had room. The run program's index shape builds a 1,572,864-byte string and
   then allocates a header, and that header's block was the top of the whole
   program's peak. So when the current block has a useful tail, the tail is
   split off as a block of its own -- its host shrinks to the part in use, so
   no two blocks cover the same bytes -- and pushed back on top of the
   oversize block to go on serving small allocations. A rewind that pops a
   tail gives its bytes back to the host rather than to the spare list, since
   they were never a block malloc handed out. */
#define K_TAIL_MIN 4096
static __attribute__((noinline)) void* k_alloc_oversize(size_t n) {
    KBlock* host = k_blocks;
    char* tail = k_arena;
    size_t left = k_arena_left;
    if (!host || left < K_TAIL_MIN + sizeof(KBlock)) {
        k_arena_push(n);
        void* p = k_arena;
        k_arena += n;
        k_arena_left -= n;
        return p;
    }
    /* The host keeps the bytes in use and the tail takes the rest, header
       and all, so the split leaves the live total where it was. */
    host->cap = (size_t)(tail - (char*)(host + 1));
    k_arena_push(n);
    host->unused = 0;
    void* p = k_arena;
    k_block_leave(k_arena_left - n);
    KBlock* t = (KBlock*)tail;
    t->cap = left - sizeof(KBlock);
    t->host = host;
    t->next = k_blocks;
    k_blocks = t;
    k_bidx_link(t);
    k_arena = (char*)(t + 1);
    k_arena_left = t->cap;
    if (k_beat_depth) k_lap_at(k_arena, k_arena_left);
    return p;
}

static __attribute__((noinline, preserve_most)) void* k_alloc_refill(size_t n) {
    if (n > (1 << 20)) return k_alloc_oversize(n);
    k_arena_push((size_t)(1 << 20));
    void* p = k_arena;
    k_arena += n;
    k_arena_left -= n;
    return p;
}

static inline __attribute__((always_inline)) void* k_alloc(size_t n) {
    n = (n + 15) & ~(size_t)15;
    /* The same `> 0` test every other counting site makes. Written as
       `!= 0` around a second `if`, it compiled to a compare and two branches
       at every inlined allocation, one of them for the -1 the switch has
       not held since the constructor above began setting it: 7.3 million
       allocations a run on the run program, one instruction each. */
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) {
        if (K_COUNTING) k_stat_allocs++;
        k_stat_alloc_bytes += (long long)n;
    }
    if (__builtin_expect(n > k_arena_left, 0)) {
        return k_alloc_refill(n);
    }
    void* p = k_arena;
    k_arena += n;
    k_arena_left -= n;
    return p;
}

/* Beat marks form a stack, bracketing every entry into a compiler-proven
   beat loop. k_beat_push snapshots the frontier at entry; k_beat_iter rewinds
   to the innermost mark between iterations (the analysis guarantees the only
   values crossing an iteration are entry-threaded or scalar); k_beat_pop
   closes the entry, rewinding only when the loop's result is a non-heap
   scalar — a heap result keeps its region alive (a leak until an outer beat,
   traded knowingly for never freeing live data). Every operation is O(1) and
   every reclamation is a pointer reset; retired blocks recycle warm through
   the spare pool. Programs with no beat loop never call any of this and the
   arena only grows, exactly as before. */
static int k_is_heap(long long tag);

/* `reg_any` summarises the three registries for THIS mark: a bitmask of
   K_REG_CHUNK/VIEW/PERM, set when something is registered at this depth and
   cleared by the rewind. It lived in a parallel `k_reg_any[K_BEAT_MAX]` until
   2026-09-17. The rewind's fast path had the mark pointer in hand and had to
   turn it back into a depth to index that array -- a subtract and a shift on
   the hot path, once an iteration -- and reading it off the mark costs one
   displacement instead. */
typedef struct { KBlock* block; char* ptr; size_t left; long long bytes;
                 int reg_any; } KMark;
#define K_BEAT_MAX 64
KMark k_beat_stack[K_BEAT_MAX];
int k_beat_depth = 0;
/* The innermost mark, or `k_beat_none` where there is no mark to rewind to:
   at depth zero, and past the deepest mark the stack holds. It is what
   `k_beat_depth` says and is kept beside it because the rewind's fast path
   wants the pointer and never the number: deriving it took a load, a
   decrement, a range test and three address instructions, once an iteration,
   to arrive at a value that does not change for the life of the loop. Every
   write to the depth goes through `k_beat_set_depth`, and the counting build
   checks the two agree at every iteration -- see
   `tests/the_cached_beat_top_tracks_the_depth.rs`.

   `k_beat_none` stands where NULL used to, so the rewind asks no null
   question at every iteration. Its `reg_any` is set, which sends it past the
   fast path to `k_beat_rewind_slow`, and the slow path returns at once for
   it: a beat past the deepest mark keeps count and rewinds nothing, as it
   always did. */
KMark k_beat_none = { .ptr = (char*)&k_beat_none, .reg_any = 1 };
KMark* k_beat_top = &k_beat_none;

/* An in-place write put `v` into a list or map. A container older than the lap
   that now holds something the lap built is remembered: the walk before a
   rewind stops at a survivor whose own slots survive, so a container two
   levels under what the loop carries is one it would never open. The usual
   container is the lap's own, and one compare answers for it. The emitter
   writes the same compare beside the pushes and puts it inlines. */
void k_wrote_old(KValue holder, KValue v);

static inline int k_lap_built(const void* p) {
    return (uintptr_t)p - (uintptr_t)k_lap_from < k_lap_room;
}

static inline void k_wrote(KValue holder, KValue v) {
    const void* hp = (const void*)(intptr_t)holder.payload;
    if (!k_lap_built(hp) && (k_is_heap(v.tag) || v.tag == K_THUNK)
        && !(hp == k_lap_young && k_beat_top->ptr == k_lap_young_ptr)) k_wrote_old(holder, v);
}

/* The same for a buffer cut from the lap and given to a container that grew. */
static inline void k_wrote_buf(KValue holder, const KValue* buf) {
    KValue v = { K_LIST, (long long)(intptr_t)buf };
    k_wrote(holder, v);
}

/* The innermost mark the seek cursor's string lies under: allocated before
   that mark was pushed, so a rewind to it or to any mark pushed later cannot
   hand the string's address back. A rewind to an outer mark can, and forgets
   the cursor. Working this out when the cursor is set, which a scan does once
   per string it starts on, leaves the rewind one comparison, which every loop
   pays at every iteration.

   At depth zero no mark exists yet, so every mark ever pushed comes after the
   string. Past the deepest mark the stack holds, nothing is known, and the
   answer is one past the stack's end so that every rewind forgets. With a
   mark in hand, a string in the range the mark would hand back sits above it,
   and so does any string once a new block has been taken, since the range is
   then more than one block and one test cannot bound it. */
KMark* k_seek_under = k_beat_stack;

static inline void k_seek_note(KStr* s) {
    k_seek_str = s;
    KMark* top = k_beat_top;
    if (k_beat_depth == 0) { k_seek_under = k_beat_stack; return; }
    if (top == &k_beat_none) { k_seek_under = k_beat_stack + K_BEAT_MAX; return; }
    int above = k_blocks != top->block
        || (uintptr_t)s - (uintptr_t)top->ptr < (uintptr_t)k_arena - (uintptr_t)top->ptr;
    k_seek_under = above ? top + 1 : top;
}

static inline void k_beat_set_depth(int d) {
    k_beat_depth = d;
    /* `d > 0 && d <= K_BEAT_MAX` as one unsigned compare: a depth of zero
       wraps to a huge index and fails the same test a depth past the top
       does. */
    if (__builtin_expect((unsigned)(d - 1) < (unsigned)K_BEAT_MAX, 1)) {
        KMark* m = &k_beat_stack[d - 1];
        k_beat_top = m;
        if (__builtin_expect(m->block == k_blocks, 1)) k_lap_at(m->ptr, m->left);
        else k_lap_at((const char*)(k_blocks + 1), k_blocks->cap);
        return;
    }
    k_beat_top = &k_beat_none;
    if (d) k_lap_at(k_arena, k_arena_left);
    else k_lap_at(NULL, ~0ull);
}

/* Whether anything is on the buffer shelf. The shelf is twelve pointers and
   the flush is a 96-byte memset, which a beat loop paid once an iteration to
   clear a shelf that was already empty. Programs that never donate a buffer
   never write it, so the memset becomes one test. */
int k_buf_dirty = 0;
static void k_buf_flush(void);

/* Malloc-backed builder chunks handed to strings by the zerocopy finish.
   The string dies at its frame's rewind; the chunk would outlive it as a
   leak — one burned buffer per iteration was 85 MB of encodebench RSS.
   Registration happens at the handoff, and the rewind frees the frame's
   chunks wholesale: the carry copy-out never shares malloc'd data (it
   fails k_survives and is copied), so nothing can point here afterward. */
/* The same shape for a map's sorted view, and for the same reason. The view
   is malloc'd so a below-mark header can never hold a pointer a rewind frees,
   and the price was that a transient map's view had no owner at all: a loop
   building one map per iteration allocated 200,000 views and freed none.

   A header born this beat dies at the rewind, and both copy paths null the
   view rather than share it, so the rewind is exactly where the view can go.
   HEADERS are registered rather than views, which buys two things: a view
   that outgrows its buffer is followed without a fixup, and freeing through
   the header nulls it, so a header registered twice frees once. */
/* Both registries grow rather than spilling. A fixed bank with an overflow
   counter silently went back to leaking past its cap — first seen in the
   corpus for views and later in kq for chunks past 256 per bind-chain window.
   A cap that quietly stops working is worse than no cap, so neither has one. */
/* One word per depth standing for the three per-depth registries, so a rewind
   reads one array element where it read four. Each registry owns a bit and
   clears its own: a summary that any of them could clear would go stale the
   first time a pop emptied one and left another holding entries.

   It says only whether a registry HAS entries, never how many, because that is
   the whole of what the fast path asks. The counts stay where they were — the
   flush loops need them, and a summary that tried to carry them would be a
   second copy of state to keep honest. */
#define K_REG_CHUNK 1
#define K_REG_VIEW  2
#define K_REG_PERM  4
#define k_reg_any_at(d) (k_beat_stack[d].reg_any)

static KMap** k_viewreg[K_BEAT_MAX + 1];
static long long k_viewreg_n[K_BEAT_MAX + 1];
static long long k_viewreg_cap[K_BEAT_MAX + 1];
static void k_view_free(KValue* view);
static void k_map_view_free(KValue* view);

static void k_viewreg_push(int d, KMap* m) {
    if (k_viewreg_n[d] == k_viewreg_cap[d]) {
        long long grown = k_viewreg_cap[d] ? k_viewreg_cap[d] * 2 : 256;
        KMap** wider = realloc(k_viewreg[d], sizeof(KMap*) * (size_t)grown);
        if (!wider) { fputs("out of memory\n", stderr); exit(1); }
        k_viewreg[d] = wider;
        k_viewreg_cap[d] = grown;
    }
    k_viewreg[d][k_viewreg_n[d]++] = m;
    if (d < K_BEAT_MAX) k_reg_any_at(d) |= K_REG_VIEW;
}

static void k_viewreg_flush(int d) {
    for (long long i = 0; i < k_viewreg_n[d]; i++) {
        KMap* m = k_viewreg[d][i];
        if (m->sorted) {
            if (m->sorted != m->pairs) k_map_view_free(m->sorted);
            m->sorted = NULL;
            m->sorted_len = 0;
        }
    }
    k_viewreg_n[d] = 0;
}

/* A pop that keeps its region keeps its maps, so their views hand up with
   the frame's chunks rather than being freed under a live header.
   The registry is empty on every pop a decode makes — no map it builds is
   ever asked for a sorted view — so the test that finds it empty is worth
   more inline than the call that would find it empty. Measured on the decode
   benchmark: 632,550 pops, every one of them over an empty registry. */
static void k_viewreg_migrate_held(int d) {
    if (d > 0) {
        for (long long i = 0; i < k_viewreg_n[d]; i++) k_viewreg_push(d - 1, k_viewreg[d][i]);
    }
    k_viewreg_n[d] = 0;
}

static inline __attribute__((always_inline)) void k_viewreg_migrate(int d) {
    if (d < 0 || d >= K_BEAT_MAX || k_viewreg_n[d] == 0) return;
    k_reg_any_at(d) &= ~K_REG_VIEW;
    k_viewreg_migrate_held(d);
}

/* A beat whose storage holds an at-risk answer says so in its registry word,
   which sends its next rewind to the slow path, and that counts a lap here. A
   loop that holds no such answer never comes. */
#define K_REG_MEMO 16
static long long k_memo_laps = 0;
static long long k_memo_lapped[K_BEAT_MAX];

static inline __attribute__((always_inline)) void k_memo_lap(int d) {
    if (k_reg_any_at(d) & K_REG_MEMO) k_memo_lapped[d] = ++k_memo_laps;
}

/* The cells each beat holds (K_CELL_HELD). It grows rather than spilling, for
   the view registry's reason: a bank that quietly stops taking entries goes
   back to the leak this exists to remove. */
#define K_REG_CELL 8
static KThunk** k_cellreg[K_BEAT_MAX];
static long long k_cellreg_n[K_BEAT_MAX];
static long long k_cellreg_cap[K_BEAT_MAX];

static void k_cellreg_push(int d, KThunk* t) {
    if (k_cellreg_n[d] == k_cellreg_cap[d]) {
        long long grown = k_cellreg_cap[d] ? k_cellreg_cap[d] * 2 : 64;
        KThunk** wider = realloc(k_cellreg[d], sizeof(KThunk*) * (size_t)grown);
        if (!wider) { fputs("out of memory\n", stderr); exit(1); }
        k_cellreg[d] = wider;
        k_cellreg_cap[d] = grown;
    }
    k_cellreg[d][k_cellreg_n[d]++] = t;
    t->held = (t->held & ((1 << K_CELL_DEPTH) - 1)) | ((d + 1) << K_CELL_DEPTH);
    k_reg_any_at(d) |= K_REG_CELL;
}

/* The innermost beat takes the cell. Outside every beat, or past the last
   mark the stack keeps, nothing rewinds and the cell lives to exit as it
   always did. A cell the work-ahead pool made is the pool's. */
static __attribute__((noinline)) void k_cell_hold(KThunk* t) {
    int d = k_beat_depth - 1;
    if (t->held || t->pooled || d < 0 || d >= K_BEAT_MAX) return;
    t->held = K_CELL_HELD;
    k_cellreg_push(d, t);
}

/* No beat lists the cell any more, so any loop may be younger than it. */
static void k_cell_unlisted(KThunk* t) { t->held &= (1 << K_CELL_DEPTH) - 1; }

static void k_cell_let_go(KThunk* t) {
    t->held = 0;
    k_thunk_release_cell(t);
}

/* A lap is over and its survivors were walked: a held cell the walk did not
   reach has no holder left. One it reached stays for the next lap, as does
   one under tenure. A cell copied out for good leaves the registry. */
static __attribute__((noinline)) void k_cellreg_lap(int d) {
    long long w = 0;
    for (long long i = 0; i < k_cellreg_n[d]; i++) {
        KThunk* t = k_cellreg[d][i];
        if (t->held & K_CELL_KEPT) { k_cell_unlisted(t); continue; }
        if (t->held & (K_CELL_SEEN | K_CELL_TENURED)) {
            t->held &= ~K_CELL_SEEN;
            k_cellreg[d][w++] = t;
            continue;
        }
        k_cell_let_go(t);
    }
    k_cellreg_n[d] = w;
    if (w) k_reg_any_at(d) |= K_REG_CELL;
    else k_reg_any_at(d) &= ~K_REG_CELL;
}

/* The beat is over and was rewound whole, its tenure with it: nothing it held
   has a holder. */
static __attribute__((noinline)) void k_cellreg_end_held(int d) {
    for (long long i = 0; i < k_cellreg_n[d]; i++) {
        KThunk* t = k_cellreg[d][i];
        if (!(t->held & K_CELL_KEPT)) k_cell_let_go(t);
    }
    k_cellreg_n[d] = 0;
    k_memo_lap(d);
    k_reg_any_at(d) &= ~(K_REG_CELL | K_REG_MEMO);
}

static inline __attribute__((always_inline)) void k_cellreg_end(int d) {
    if (d < 0 || d >= K_BEAT_MAX || !(k_reg_any_at(d) & (K_REG_CELL | K_REG_MEMO))) return;
    k_cellreg_end_held(d);
}

/* A pop that keeps its region hands its cells to the enclosing beat with
   everything else it built, and the storage its at-risk answers sit in. With
   no enclosing beat they live to exit. */
static __attribute__((noinline)) void k_cellreg_migrate_held(int d) {
    for (long long i = 0; i < k_cellreg_n[d]; i++) {
        KThunk* t = k_cellreg[d][i];
        if (d > 0 && !(t->held & K_CELL_KEPT)) k_cellreg_push(d - 1, t);
        else k_cell_unlisted(t);
    }
    k_cellreg_n[d] = 0;
    if (d > 0) k_reg_any_at(d - 1) |= k_reg_any_at(d) & K_REG_MEMO;
    k_reg_any_at(d) &= ~(K_REG_CELL | K_REG_MEMO);
}

static inline __attribute__((always_inline)) void k_cellreg_migrate(int d) {
    if (d < 0 || d >= K_BEAT_MAX || !(k_reg_any_at(d) & (K_REG_CELL | K_REG_MEMO))) return;
    k_cellreg_migrate_held(d);
}

static int k_born_this_beat(const void* p);
static int k_loop_holds(int d, const void* p);

static int k_frozen_holds(const void* p);
static int k_survives(const void* p, KMark* m);
static int k_frozen_n;

/* The view goes to the beat whose rewind reclaims its map's header, asked from
   the innermost depth out. Asking only the innermost mark, as
   `k_born_this_beat` does, missed a map read inside a region call one depth
   below the loop that built it: the header lay under the region's mark, so
   the view was never registered, and mal's evaluator built 209,210 views at
   two hundred thousand iterations and freed 10,519. A header in no arena
   block -- a carry buffer, a tenure block -- registers at the innermost depth,
   which rewinds no later than its storage goes; a frozen constant keeps its
   view for the life of the program, as before. */
static __attribute__((noinline)) void k_viewreg_own(KMap* m) {
    if (k_frozen_n && k_frozen_holds(m)) return;
    for (int d = k_beat_depth - 1; d >= 0; d--) {
        if (d >= K_BEAT_MAX) continue;
        if (!k_survives(m, &k_beat_stack[d])) {
            k_viewreg_push(d, m);
            return;
        }
    }
    if (k_loop_holds(0, m)) k_viewreg_push(K_BEAT_MAX, m);
}

/* An accumulator whose storage was pushed outside the arena had, until now,
   nobody to release it. The growth path frees each buffer it outgrows, so a
   single list costs nothing; what leaked was the LAST buffer of every escaped
   list, once per list. A loop building one list per iteration therefore leaked
   linearly — 200 lists, 200 final buffers, and vse grew at 355 MB/s.

   The owner's FIELD is registered rather than the buffer, the same choice the
   view registry made and for the same two reasons: a buffer that is outgrown
   is followed with no fixup, so the growth path keeps its free untouched, and
   freeing through the field nulls it, so a field registered once per growth is
   freed once.

   The depth is the innermost mark the owning header does not survive — the
   beat whose rewind reclaims the header itself, which is exactly when nothing
   can reach the storage any more. A header that predates every live mark
   belongs to no beat and finds no depth; it is left alone, and leaks as it
   always did. */
static KValue*** k_permreg[K_BEAT_MAX + 1];
static long long k_permreg_n[K_BEAT_MAX + 1];
static long long k_permreg_cap[K_BEAT_MAX + 1];
/* Every rewind and every pop asks whether there is anything here, and for most
   programs the answer is no forever — a decode registers nothing at all and
   still pops 632,550 times. Two tests rather than one: `any` is a single hot
   int that stays set once a program has registered anything, so a program that
   never does pays a register-resident branch and never reads the per-depth
   array at all; `n[d]` is the second, for programs that do. Splitting the call
   away from its empty test is what the view registry's migrate does, and this
   is that measured one step further — the first shape cost 0.68% on a
   benchmark whose perm_peak_bytes is zero. */
static int k_permreg_any = 0;
static void k_permreg_flush_held(int d);

static inline __attribute__((always_inline)) void k_permreg_flush(int d) {
    if (!k_permreg_any || k_permreg_n[d] == 0) return;
    k_reg_any_at(d) &= ~K_REG_PERM;
    k_permreg_flush_held(d);
}

static void k_permreg_migrate_held(int d);

static inline __attribute__((always_inline)) void k_permreg_migrate(int d) {
    if (!k_permreg_any || d < 0 || d >= K_BEAT_MAX || k_permreg_n[d] == 0) return;
    k_reg_any_at(d) &= ~K_REG_PERM;
    k_permreg_migrate_held(d);
}

static void k_permreg_push(int d, KValue** slot) {
    if (k_permreg_n[d] == k_permreg_cap[d]) {
        long long grown = k_permreg_cap[d] ? k_permreg_cap[d] * 2 : 64;
        KValue*** wider = realloc(k_permreg[d], sizeof(KValue**) * (size_t)grown);
        if (!wider) { fputs("out of memory\n", stderr); exit(1); }
        k_permreg[d] = wider;
        k_permreg_cap[d] = grown;
    }
    k_permreg_any = 1;
    k_permreg[d][k_permreg_n[d]++] = slot;
    if (d < K_BEAT_MAX) k_reg_any_at(d) |= K_REG_PERM;
}

/* A string builder's storage is malloc'd for the reason a list's escaped
   buffer is, and has the same owner: the beat whose rewind reclaims the
   header (#2526). Before it had none, so every builder leaked its storage,
   and a server whose handler joined strings grew with every request. It
   shares the list registry, and the entry's low bit says which kind it is: a
   header is word-aligned, so no pointer to one has that bit set. The entry
   names the header rather than its storage, so a builder that grew is
   followed, and the first release zeroes the cap, so a header registered
   twice frees once. */
#define K_PERM_STR ((uintptr_t)1)

static inline int k_permreg_is_str(KValue** slot) { return ((uintptr_t)slot & K_PERM_STR) != 0; }

static inline const void* k_permreg_header(KValue** slot) {
    return (const void*)((uintptr_t)slot & ~K_PERM_STR);
}

static void k_permreg_free_str(KValue** slot) {
    KStr* s = (KStr*)k_permreg_header(slot);
    if (s->cap <= 0) return;
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) {
        k_stat_bytes_freed++;
        k_stat_held_live -= K_STR_HEAD + (long long)s->cap + 1;
    }
    free(s->data - K_STR_HEAD);
    s->cap = 0;
}

static void k_permreg_migrate_held(int d) {
    if (d > 0) {
        for (long long i = 0; i < k_permreg_n[d]; i++) k_permreg_push(d - 1, k_permreg[d][i]);
    }
    k_permreg_n[d] = 0;
}

static KBuf** k_chunkreg[K_BEAT_MAX];
static long long k_chunkreg_n[K_BEAT_MAX];
static long long k_chunkreg_cap[K_BEAT_MAX];

static __attribute__((noinline)) void k_chunkreg_push(int d, KBuf* b) {
    if (k_chunkreg_n[d] == k_chunkreg_cap[d]) {
        long long grown = k_chunkreg_cap[d] ? k_chunkreg_cap[d] * 2 : 256;
        KBuf** wider = realloc(k_chunkreg[d], sizeof(KBuf*) * (size_t)grown);
        if (!wider) { fputs("out of memory\n", stderr); exit(1); }
        k_chunkreg[d] = wider;
        k_chunkreg_cap[d] = grown;
    }
    k_chunkreg[d][k_chunkreg_n[d]++] = b;
    k_reg_any_at(d) |= K_REG_CHUNK;
}

static void k_chunkreg_flush(int d) {
    for (long long i = 0; i < k_chunkreg_n[d]; i++) {
        if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) {
            if (K_COUNTING) k_stat_bytes_freed++;
            k_stat_held_live -= (long long)sizeof(KBuf) + k_buf_cap(k_chunkreg[d][i]);
        }
        free(k_chunkreg[d][i]);
    }
    k_chunkreg_n[d] = 0;
    k_reg_any_at(d) &= ~K_REG_CHUNK;
}

/* A pop that keeps its region alive keeps the region's strings alive, so
   the frame's chunks now die with the enclosing frame instead: hand them
   up. With no enclosing frame they live until exit, as they always did. */
static void k_chunkreg_migrate(int d) {
    if (d < 0 || d >= K_BEAT_MAX || k_chunkreg_n[d] == 0) return;
    if (d > 0) {
        int up = d - 1;
        for (long long i = 0; i < k_chunkreg_n[d]; i++) {
            k_chunkreg_push(up, k_chunkreg[d][i]);
        }
    }
    k_chunkreg_n[d] = 0;
    k_reg_any_at(d) &= ~K_REG_CHUNK;
}

static long long k_pend_n;
static void k_pend_drop_above(KMark* m);
static int k_pend_unsettled(long long d);
static int k_pend_staging = 0;
void k_carry_reset(void);
void k_beat_iter_carry(void);
void k_beat_rewind_slow(KMark* m) {
    if (m == &k_beat_none) return;
    /* A loop that carries nothing rewinds its lap here, and a node on the
       list of repaired nodes may lie below its mark and point into the lap.
       That rewind becomes a stage with nothing staged, which revisits the
       node, copies what it points at into the carry, rewinds and settles it
       back under the mark. The stage's own rewind comes back through here,
       and the flag sends it on to the plain one. */
    if (k_pend_n && !k_pend_staging && k_beat_depth > 0 && k_beat_depth <= K_BEAT_MAX
        && m == &k_beat_stack[k_beat_depth - 1] && k_pend_unsettled(k_beat_depth - 1)) {
        k_carry_reset();
        k_beat_iter_carry();
        if (K_COUNTING) k_stat_beat_iters--; /* the lap's own iteration counted it */
        return;
    }
    if (k_pend_n) k_pend_drop_above(m);
    k_buf_flush();
    long long d = m - k_beat_stack;
    if (d >= 0 && d < K_BEAT_MAX) {
        k_chunkreg_flush((int)d);
        k_viewreg_flush((int)d);
        k_permreg_flush((int)d);
        k_memo_lap((int)d);
        k_reg_any_at(d) = k_permreg_n[d] ? K_REG_PERM : 0;
        if (k_cellreg_n[d]) k_cellreg_lap((int)d);
    }
    while (k_blocks != m->block) {
        KBlock* b = k_blocks;
        k_blocks = b->next;
        k_bidx_unlink(b);
        if (b->host) {
            /* a tail goes back to the block it was cut from */
            b->host->cap += sizeof(KBlock) + b->cap;
            continue;
        }
        K_SCRUB(b + 1, b->cap);
        k_live_block_bytes -= (long long)b->cap;
        b->next = k_spare;
        k_spare = b;
        if (K_COUNTING) k_spare_bytes += (long long)b->cap;
        if (K_COUNTING && k_spare_bytes > k_stat_spare_peak) k_stat_spare_peak = k_spare_bytes;
    }
    K_SCRUB(m->ptr, m->left);
    k_arena = m->ptr;
    k_arena_left = m->left;
    k_lap_at(m->ptr, m->left);
    k_lap_young = NULL;
    /* Every address above the mark is free to be handed out again, so the
       string the seek cursor names may not be there any more. One store. */
    k_seek_str = NULL;
}

/* What a rewind does in the common case is write two words, and a third when
   the seek cursor's string could be handed back. Everything else
   above — the buffer shelf, the three registries, retiring blocks — is
   conditional on state most programs never reach, and the call that finds all
   of it empty still pays the six callee-saved pushes those loops need. So the
   empty test moves out to the call site and the frame stays behind, which is
   the same split the view registry's migrate and the permanent registry's
   flush already make one level down. It is worth more here: a beat loop
   rewinds once per iteration, where those are once per pop.

   Measured before the split, on three programs whose beat loops dominate:
   escapebench spent 80,970,118 of 185,475,445 instructions in this function,
   43.66%, across 1,206,001 rewinds — 67 instructions each, every one of them
   over an empty shelf and three empty registries. basket spent 16.21%. A
   200,000-element fused map/select/sum spent 32.92%.

   No counter moves: the three flush loops and the block retire are the only
   code here that touches a statistic, and the fast path is taken exactly when
   all four would do nothing, so every cost golden stays byte-identical.

   How much of that the corpus can actually see was measured rather than
   assumed, by dropping each test in turn. Three are pinned: without the buffer
   shelf's test five counter gates segfault, because a shelf entry that
   outlives its arena region hands a freed pointer to the next grower; without
   the chunk registry's, encode's counters move; without the block test,
   encode's and scan's do. The other three are not, and the reason is one fact:
   on every program in the corpus, a rewind that finds a registry non-empty is
   also a rewind that took a new block, so the block test reaches the slow path
   first and the registry tests never decide anything. Counted over the eleven
   benchmarks, chunkreg_spill is non-zero at no rewind at all; escapebench has
   3,000 rewinds with a non-empty permanent registry and the same 3,000 have
   moved on from their mark's block; a fixture written to isolate the view
   registry got 500 and 500. That the two travel together is a property of the
   programs, not of the code, so the tests stay. */
static inline void k_beat_rewind(KMark* m) {
    /* ONE test for the shelf and the registries together. Both are zero on
       essentially every rewind -- the comment above counts how rarely either
       decides anything -- so the two branches were two predicted-taken jumps
       where an `or` of two zero words is one. The bounds check the fast path
       used to carry went with the array: every caller derives `m` from a
       depth it has already ranged, and `k_beat_rewind_slow` keeps its own. */
    if (__builtin_expect(!(k_buf_dirty | m->reg_any), 1)) {
        /* Nothing was allocated since the mark: the same pointer means the
           same room left, so the two stores below would write back what is
           already there, and no string can lie above a mark nothing was
           allocated past, so the cursor has nothing to forget. A loop that
           only pushes into a list it owns takes this exit every iteration;
           escapebench's 1.55 million did. The pointer is asked before the
           block because it answers for both: blocks never overlap, so a
           pointer equal to the mark's lies in the mark's block, and a loop
           that allocated nothing no longer loads the chain's head to be
           told so. */
        if (__builtin_expect(k_arena == m->ptr, 1)) return;
    }
    if (__builtin_expect(!(k_buf_dirty | m->reg_any) && k_blocks == m->block, 1)) {
        /* The cursor names a string by its header's address, and the rewind
           hands back every address from the mark up. A string under this
           mark is not handed back, so a scan over a string that arrived from
           outside the loop keeps its place; forgetting it there made every
           position walk from the front, which is quadratic in the subject.
           `k_seek_note` recorded which marks the string lies under. */
        if (m < k_seek_under)
            k_seek_str = NULL;
        K_SCRUB(m->ptr, k_arena - m->ptr);
        k_arena = m->ptr;
        k_arena_left = m->left;
        return;
    }
    k_beat_rewind_slow(m);
}

void k_carry_clear(int depth);
void k_beat_push_deep(void);


/* Inlined into every loop that rewinds, through LTO. It was a call before,
   because the loops that make it most -- the run program's tally is one --
   are large enough to spend the inliner's budget first. When the rewind grew
   a test for the seek cursor, the run program paid 13,453,975 instructions
   for it, five an iteration; taking the call away gives back 7,298,706 of
   them. */
/* A release build compiles this file as machine code, and the LTO link can
   inline only bitcode, so it takes a copy of this function, the scans and
   the parsers beside it from a small unit of their own. `hot_source` in
   src/main.rs builds that unit from this file's own text, so everything they
   touch stays here, with the globals they read given external linkage for its
   sake. */
__attribute__((always_inline)) void k_beat_iter(void) {
    if (K_COUNTING) k_stat_beat_iters++;
    KMark* m = k_beat_top;
    if (K_COUNTING && m != ((k_beat_depth > 0 && k_beat_depth <= K_BEAT_MAX)
                            ? &k_beat_stack[k_beat_depth - 1] : &k_beat_none)) {
        k_broken("the cached beat top and the beat depth disagree");
    }
    k_beat_rewind(m);
}

static long long k_ptr(void* p);

/* A rewind with bignums among the loop's arguments, plain or carried. A
   bignum the iteration made sits above the mark the rewind returns to, so
   before it each one moves to malloc'd storage, and after it each moves back
   into the arena, above the mark again, and the copy is freed. Only an
   argument that is a bignum when the loop reaches its edge is moved, and the
   emitter calls these only then. */
void k_big_lift_out(KValue* vs, long long n) {
    for (long long i = 0; i < n; i++) {
        if (vs[i].tag != K_BIG) continue;
        KBytes* b = (KBytes*)(intptr_t)vs[i].payload;
        KBytes* r = malloc(sizeof(KBytes) + (size_t)b->len);
        if (!r) { fputs("out of memory\n", stderr); exit(1); }
        r->data = (const unsigned char*)(r + 1);
        r->cap = 0;
        r->len = b->len;
        memcpy((unsigned char*)(r + 1), b->data, (size_t)b->len);
        vs[i].payload = k_ptr(r);
    }
}

/* The common edge lifts one argument, and takes it and hands it back by
   value rather than through a slot the caller writes and reads. */
KValue k_big_lift_out1(KValue v) {
    k_big_lift_out(&v, 1);
    return v;
}

KValue k_big_lift_in1(KValue v);

void k_big_lift_in(KValue* vs, long long n) {
    for (long long i = 0; i < n; i++) {
        if (vs[i].tag != K_BIG) continue;
        KBytes* h = (KBytes*)(intptr_t)vs[i].payload;
        KBytes* r = k_alloc(sizeof(KBytes) + (size_t)h->len);
        r->data = (const unsigned char*)(r + 1);
        r->cap = 0;
        r->len = h->len;
        memcpy((unsigned char*)(r + 1), h->data, (size_t)h->len);
        free(h);
        vs[i].payload = k_ptr(r);
    }
}

KValue k_big_lift_in1(KValue v) {
    k_big_lift_in(&v, 1);
    return v;
}

KValue k_beat_pop(KValue r);

/* The fold carry. A carry beat's loop-varying arguments (typically one
   accumulator) are freshly built each iteration, so the plain rewind would
   free them. Before rewinding, each staged value is deep-copied into a
   malloc'd carry buffer — copying runs strictly before the rewind, so source
   (arena) and destination (buffer) never overlap and no pointer needs
   rebasing. Two buffers per beat depth alternate: the deep copy severs all
   sharing with the previous carry, so the buffer it lived in retires the
   moment the new copy completes. Values already below the mark (the arena
   that survives the rewind) are shared, not copied — a threaded list inside
   a carried record costs nothing per iteration. At the pop, a heap result is
   copied out into the caller's arena and both buffers are freed. */
static long long k_ptr(void* p);

#define K_CARRY_MAX 8

typedef struct { char* data; size_t cap; size_t used; } KCarryBuf;
/* at_arena and at_blocks record where the arena stood at this depth's last
   stage, or at the loop's entry if it has not staged, so a chain step can
   tell how far its region has drifted since;
   they were one pair of globals shared by every depth until 2026-09-07, and
   an inner chain read the outer chain's last stage as its own.

   last_copy is what the last stage at this depth copied and last_read the slots
   of the lists and maps it read through where they stand, both kept across
   loops: k_beat_lap_carry sizes its wait by them. */
typedef struct {
    KCarryBuf from; KCarryBuf to; int used_flag;
    const char* at_arena; const void* at_blocks;
    size_t last_copy, last_read;
} KCarry;
KCarry k_carries[K_BEAT_MAX];

/* A beat entered past the stack's last mark keeps count and nothing else. */
void k_beat_push_deep(void) {
    k_beat_set_depth(k_beat_depth + 1);
}

/* A mark whose pointer and remaining count no longer meet the end of its block
   hands out memory past that end, and the damage surfaces later in an
   unrelated allocation — as a glibc abort on linux, and as nothing at all on
   macOS. The check used to sit in the rewind, where its comment called it one
   comparison; on x86-64 it is eight instructions, and a beat loop pays them
   once an iteration. It reads only the mark's own two words against its own
   block, and a mark is written here and never again, so asking at the rewind
   asks a question already answered: the same bad marks are caught, once per
   loop entry instead of once per iteration, and a mark broken before the push
   is now reported at the push.

   The release build's hot unit holds a copy, beside k_beat_iter, so the
   encoder's loops take their mark without a call. The over-deep case stays
   here as a call of its own. */
__attribute__((always_inline)) void k_beat_push(void) {
    if (k_beat_depth < K_BEAT_MAX) {
        KMark* m = &k_beat_stack[k_beat_depth];
        m->block = k_blocks;
        m->ptr = k_arena;
        m->left = k_arena_left;
        m->bytes = k_live_block_bytes;
        if (k_blocks && m->ptr + m->left != (char*)(k_blocks + 1) + k_blocks->cap) {
            k_broken("a beat mark and the arena disagree about the room that is left");
        }
        k_carries[k_beat_depth].used_flag = 0;
        k_carries[k_beat_depth].from.used = 0;
        k_carries[k_beat_depth].to.used = 0;
        /* A loop's drift is measured from its own entry. The position an
           earlier loop at this depth left is below a rewind by now, and
           measured from there every entry staged on its first lap. */
        k_carries[k_beat_depth].at_arena = k_arena;
        k_carries[k_beat_depth].at_blocks = (const void*)k_blocks;
        /* In range by the test above, so the new top is the mark just written
           and the general setter's range test would be dead code. */
        k_beat_depth++;
        k_beat_top = m;
        k_lap_at(m->ptr, m->left);
        return;
    }
    k_beat_push_deep();
}

static KValue k_carry_slots[K_CARRY_MAX];
/* Slots the compiler proved hold a string builder this cycle owns. The copy
   below strips a positive cap on purpose — the copy owns no room — so an
   accumulator that crossed a beat used to arrive roomless and be re-seeded,
   which copies the whole string once a lap. A kept slot crosses by identity
   instead. Only a slot `builder_params` names is kept, so nothing that merely
   happens to have capacity is aliased. */
static unsigned char k_carry_kept[K_CARRY_MAX];
static long long k_carry_n = 0;

/* Tenured carry storage. A carried value is deep-copied into the pair above on
   every iteration, and the copy lands in malloc'd memory that k_survives — which
   knows only about arena blocks — answers no for, so the next iteration copies
   it again. A document threaded through a loop is therefore copied once per
   iteration, which is quadratic in its length.

   The discrimination that fixes it is survival, not size. A value found inside
   the previous iteration's buffer has already lived a whole lap, so it is
   promoted here, where nothing overwrites it, and every later iteration shares
   it. A value the loop built fresh this lap is not there and goes to the pair
   as before — which is what keeps a loop that builds a megabyte per iteration
   from accumulating megabytes, the shape that produced the 83 GB runaway.

   Blocks are appended and never realloc'd, so growth cannot move what they
   hold. Membership is a hash set rather than a walk of the block list: the
   walk would be linear in the blocks and asked once per node, which is the
   quadratic again by another road. Both are released at the pop, after the
   result has been copied out into the caller's arena. */


/* Does p survive the innermost rewind — is it inside the live chain at or
   below the mark? mark == NULL means "the whole live chain", the test the
   pop's copy-out wants. */
/* Tenured storage lies below every mark by construction — it is malloc'd, and
   a rewind cannot reach it. Saying so here rather than at the two walks is
   what keeps the repair path working: a tenured node whose field was later
   made to point at fresh arena still fails k_interior_survives and is
   repaired, where an early return would have shared a node holding a pointer
   the next rewind frees.

   A null mark means the whole live chain, which is the copy-out at the pop.
   Tenured storage is released immediately after that walk, so there it must
   be copied, and the test is skipped. */
static int k_ten_any = 0;

static int k_survives(const void* p, KMark* m) {
    const char* q = (const char*)p;
    KBlock* b = m ? m->block : k_blocks;
    const char* frontier = m ? m->ptr : k_arena;
    if (__builtin_expect(k_chain_long(), 0) && b) {
        const char* start = (const char*)(b + 1);
        if (q >= start && q < frontier) return 1;
        KBlock* at = k_bidx_find(q);
        return at && at != b && at->below < b->below;
    }
    for (; b; b = b->next) {
        const char* start = (const char*)(b + 1);
        const char* end = (b == (m ? m->block : k_blocks)) ? frontier : start + b->cap;
        if (q >= start && q < end) return 1;
        frontier = NULL;
    }
    return 0;
}

/* Is this address in the live chain at all? A NULL mark is the whole chain up
   to the bump pointer. */
static int k_still_live(const void* p) {
    return k_survives(p, NULL);
}

/* Does this outlive the rewind, counting storage the carry tenured? Asked by
   the copy machinery and by k_born_this_beat, and by nothing else.
   k_survives itself stays the pure arena walk, because the mutation fast paths
   ask it per append and putting a second test inside it cost between 1.2 and
   5.5 per cent on four benchmarks that tenure nothing at all.
   The other callers are safe without it, and each for its own reason:
   k_memo_outlives and k_carry_stage_kept answer no and copy, which is extra
   work rather than wrong; k_outlives_beat answers no and takes the general
   path; k_b_append_mut's `dies` answers no and mallocs, which is what a header
   below the mark wants anyway. k_born_this_beat is the one that would be
   wrong — answering yes there licenses growing a tenured list in place, and it
   is shared. */

/* Is p in the arena above the mark -- storage the rewind reclaims? Such a
   pointer cannot be tenured, since tenure blocks are malloc'd, so the walk of
   the tenure blocks is skipped for the one kind of pointer the sizing walk
   asks about most: a node the loop built this lap. The blocks newer than the
   mark's are visited from the head of the chain, and the mark's own block
   from the mark's pointer to its end. */
static int k_above_mark(const void* p, KMark* m) {
    const char* q = (const char*)p;
    for (KBlock* b = k_blocks; b; b = b->next) {
        const char* start = (const char*)(b + 1);
        const char* end = start + b->cap;
        if (b == m->block) return q >= m->ptr && q < end;
        if (q >= start && q < end) return 1;
    }
    return 0;
}

/* Where a pointer stands against a mark, in one walk of the chain: below it
   (the arena keeps it), above it (the rewind takes it), or in no block at all
   (malloc'd, or a tenure block's). k_survives and k_above_mark each answered
   one of those questions with a walk of their own, and the sizing walk asked
   both of every node it sized, 330,000 times a run on runbench. */
enum { K_WHERE_OUTSIDE = 0, K_WHERE_BELOW = 1, K_WHERE_ABOVE = 2 };

static int k_ten_holds_outside(const void* p);

static int k_where(const void* p, KMark* m) {
    const char* q = (const char*)p;
    KBlock* mb = m->block;
    /* The mark's own block first: a node the loop built this lap sits above
       the mark in it, and a node the lap before left sits below, and those
       two are most of what the sizing walk asks about. Walking from the head
       reached that block only after every block newer than it, which a beat
       whose block is not the head paid on every ask: pendbench 182,000 asks
       a run, 3,037,237 instructions when the walk was reordered. A mark with
       no block -- the freeze's -- finds everything above, as before. */
    if (mb) {
        const char* start = (const char*)(mb + 1);
        if (q >= start && q < start + mb->cap)
            return q < m->ptr ? K_WHERE_BELOW : K_WHERE_ABOVE;
    }
    if (__builtin_expect(k_chain_long(), 0)) {
        KBlock* at = k_bidx_find(q);
        if (!at) return K_WHERE_OUTSIDE;
        return mb && at->below < mb->below ? K_WHERE_BELOW : K_WHERE_ABOVE;
    }
    for (KBlock* b = k_blocks; b != mb; b = b->next) {
        const char* start = (const char*)(b + 1);
        if (q >= start && q < start + b->cap) return K_WHERE_ABOVE;
    }
    if (mb)
        for (KBlock* b = mb->next; b; b = b->next) {
            const char* start = (const char*)(b + 1);
            if (q >= start && q < start + b->cap) return K_WHERE_BELOW;
        }
    return K_WHERE_OUTSIDE;
}

/* The buffers frozen constants live in. A frozen value is immortal, so a
   walk that meets one has nothing to copy and nothing to size: without this
   every beat that carried a reference to a constant copied the constant into
   its carry buffer, and a constant frozen out of another constant's value was
   copied a second time, which broke the identity a knot's cycle returns to
   -- `x = [x]` reached through a record rendered as `[[<cycle>]]` on native
   where the interpreter, holding one list, says `[<cycle>]`. Registered by
   k_caf_freeze; a handful of ranges, walked only for a pointer in no arena
   block and no tenure block. */
static const char** k_frozen_lo = NULL;
static const char** k_frozen_hi = NULL;
static int k_frozen_n = 0;
static int k_frozen_cap = 0;

static void k_frozen_note(const char* lo, size_t n) {
    if (k_frozen_n == k_frozen_cap) {
        k_frozen_cap = k_frozen_cap ? 2 * k_frozen_cap : 16;
        k_frozen_lo = realloc(k_frozen_lo, sizeof(const char*) * (size_t)k_frozen_cap);
        k_frozen_hi = realloc(k_frozen_hi, sizeof(const char*) * (size_t)k_frozen_cap);
        if (!k_frozen_lo || !k_frozen_hi) { fputs("out of memory\n", stderr); exit(1); }
    }
    k_frozen_lo[k_frozen_n] = lo;
    k_frozen_hi[k_frozen_n] = lo + n;
    k_frozen_n++;
}

/* The short tokens `k_b_utf8_slice_raw` shares, stored where no rewind
   reaches and asked about by address: a walk that meets one has nothing to
   copy. See `k_token_miss`. */
#define K_TOKEN_BITS 12
typedef struct { KStr s; char data[8]; } KToken;
KToken k_token_store[1 << K_TOKEN_BITS];
/* Whether a filled slot's bytes hold no quote, no backslash and nothing below
   a space, which is everything the JSON writer escapes. Decided once, when the
   slot fills, so `k_b_find2_below_raw` can answer "not found" for a shared
   token without scanning it. Both arrays have external linkage because the
   hot unit reads them; see `hot_source` in main.rs. */
unsigned char k_token_clean[1 << K_TOKEN_BITS];
static inline int k_token_holds(const void* p) {
    return (uintptr_t)((const char*)p - (const char*)k_token_store) < sizeof(k_token_store);
}

static __attribute__((noinline)) int k_frozen_holds(const void* p) {
    const char* q = (const char*)p;
    for (int i = 0; i < k_frozen_n; i++)
        if (q >= k_frozen_lo[i] && q < k_frozen_hi[i]) return 1;
    return 0;
}

/* The chunks k_alloc_const hands out from: a subset of the frozen ranges,
   kept apart because what lies in them is never written again. */
static const char** k_const_lo = NULL;
static const char** k_const_hi = NULL;
static int k_const_n = 0;
static int k_const_cap = 0;

static __attribute__((noinline)) int k_const_holds(const void* p) {
    const char* q = (const char*)p;
    for (int i = 0; i < k_const_n; i++)
        if (q >= k_const_lo[i] && q < k_const_hi[i]) return 1;
    return 0;
}

static int k_survives_x(const void* p, KMark* m) {
    if (!m) return k_survives(p, NULL) || k_token_holds(p) || (k_frozen_n && k_frozen_holds(p));
    int w = k_where(p, m);
    if (w == K_WHERE_BELOW) return 1;
    if (w != K_WHERE_OUTSIDE) return 0;
    return k_token_holds(p) || (k_ten_any && k_ten_holds_outside(p)) ||
           (k_frozen_n && k_frozen_holds(p));
}

/* Sorted-view caches filled during a beat point above the mark; a rewind
   frees the view while the map header — below the mark, inside data the
   loop legitimately threads — survives holding the stale pointer. Fills
   register here, and every rewind resets the caches it just freed. */
typedef struct { const void* key; void* val; unsigned long long gen; } KPtrSlot;
typedef struct { KPtrSlot* slots; size_t cap; unsigned long long gen; } KPtrMap;

/* A rewind frees only above its mark, so a list whose slots all lie below the
   OUTERMOST mark outlives every rewind and its verdict never changes. That is
   the only verdict worth keeping: keying a cache by a mark's address or by its
   arena position both hand back an answer computed for a different boundary,
   because stack slots are reused and a rewound arena returns to the position
   it started from. Lists only — in-place list growth demands
   k_born_this_beat, which puts the list above the mark where the scan never
   runs, while k_b_put_mut grows a map in place with no such guard. */
/* Below this the walk is cheaper than the hash that would spare it. The memo
   pays when one list is asked about again and again, which is the streaming
   shape: the carry holds the whole remaining document and every element asks
   the same question of it. A loop over many small lists asks a different
   question each time, so every lookup is a miss and the map is pure cost —
   measured at 39% of a simulator that builds one short list per iteration. */
#define K_ISV_MIN 64
static KPtrMap k_isv_list;
static size_t k_isv_live;
static int k_isv_max_d = -1;

/* A verdict counts a tenured or settled slot as safe, so freeing tenure or
   closing the beat that recorded it invalidates every verdict. */
static __attribute__((noinline, cold)) void k_isv_forget_all_slow(void) {
    k_isv_max_d = -1;
    if (k_isv_list.slots) { k_isv_list.gen++; k_isv_live = 0; }
}

static inline void k_isv_forget_all(void) {
    if (__builtin_expect(k_isv_max_d >= 0, 0)) k_isv_forget_all_slow();
}

static KPtrMap k_copy_seen;   /* size pass: key visited, val unused */
static KPtrMap k_copy_map;    /* copy pass: old node -> its one copy */

static void k_ptrmap_begin(KPtrMap* t) {
    if (!t->slots) {
        t->cap = 1024;
        t->slots = calloc(t->cap, sizeof(KPtrSlot));
        if (!t->slots) { fputs("out of memory\n", stderr); exit(1); }
    }
    t->gen++;
}

/* Inlined at its six sites: the sizing walk asks the seen-map once a node,
   340,000 times on the run program, and the call around a hash, a mask and
   a compare was a third of the ask. */
static inline __attribute__((always_inline))
size_t k_ptrmap_probe(KPtrMap* t, const void* key) {
    size_t i = ((uintptr_t)key >> 4) * 0x9E3779B97F4A7C15ULL & (t->cap - 1);
    while (t->slots[i].gen == t->gen && t->slots[i].key != key)
        i = (i + 1) & (t->cap - 1);
    return i;
}

static void k_ptrmap_grow(KPtrMap* t) {
    KPtrSlot* old = t->slots;
    size_t old_cap = t->cap;
    t->cap *= 2;
    t->slots = calloc(t->cap, sizeof(KPtrSlot));
    if (!t->slots) { fputs("out of memory\n", stderr); exit(1); }
    for (size_t i = 0; i < old_cap; i++) {
        if (old[i].gen != t->gen) continue;
        size_t j = k_ptrmap_probe(t, old[i].key);
        t->slots[j] = old[i];
    }
    free(old);
}

static inline __attribute__((always_inline))
KPtrSlot* k_ptrmap_at(KPtrMap* t, const void* key, size_t* live) {
    if (*live * 10 >= t->cap * 7) { k_ptrmap_grow(t); }
    size_t i = k_ptrmap_probe(t, key);
    return &t->slots[i];
}

typedef struct KTenBlock { struct KTenBlock* next; size_t cap; size_t used; char* data; } KTenBlock;
static KTenBlock* k_ten_blocks[K_BEAT_MAX];
/* One bit per depth that holds a block. */
static unsigned long long k_ten_mask = 0;
static size_t k_ten_bytes[K_BEAT_MAX];
/* Past this a program stops tenuring and behaves as it did before, so no loop
   can grow without bound on storage that is only freed at the pop. */
#define K_TEN_CAP (64u << 20)
/* The first block, and the base the doubling below starts from. 64 KiB left
   the wide-array benchmark needing a second block for 128 KiB of tenured
   storage, so every membership miss walked two; 256 KiB holds it in one and
   took a tenure lookup from 37.7 instructions an ask to 30.4, with the call count
   unchanged. What it costs is address space rather than pages — malloc mmaps
   a block this size and untouched pages never become resident — and the
   measured peak is 80 KiB on widebench. */
#define K_TEN_BLOCK (256u << 10)
static int k_ten_on = 0;

/* Is this pointer, which is in no arena block, tenured at this beat depth or
   any outer one? A value promoted by an outer loop is outside the arena for an
   inner one too.

   A walk of the blocks, which is only affordable because each block doubles
   the one before it: 64 MiB of tenured storage is eleven blocks, not the
   thousand that a fixed 64 KiB would make, and K_TEN_CAP means there is never
   a twelfth. That bound is what pays for deleting the hash set this used to
   be — a set that cost a probe here AND an insert on every single tenured
   allocation, where the walk costs neither.

   No cache in front of it. A one-entry memo of the block that answered last
   was built and measured: it takes 16,080 of widebench's 96,496 asks, and it
   costs the other 80,416 a load and two compares before they walk two blocks
   anyway. That is 634,925 instructions spent to save 16,080 short walks, so
   the memo went. */
static __attribute__((noinline)) int k_ten_holds_outside(const void* p) {
    const char* q = (const char*)p;
    unsigned long long held = k_ten_mask;
    if (k_beat_depth < K_BEAT_MAX) held &= (1ull << k_beat_depth) - 1;
    for (; held; held &= held - 1)
        for (KTenBlock* b = k_ten_blocks[__builtin_ctzll(held)]; b; b = b->next)
            if (q >= b->data && q < b->data + b->used) return 1;
    return 0;
}

/* Is this pointer inside the buffer the previous iteration copied into? That
   is the whole test for "has lived a lap". */
/* The range the previous iteration copied into, hoisted. Everything this test
   needs but the pointer is the same for every node of one evacuation — the
   depth, the cap, the buffer — and the walk asks it per node, so the loop reads
   two globals and compares rather than indexing two arrays and dereferencing.
   Both are zero whenever tenuring is off, which is every program but the
   wide-array one. */
static const char* k_from_lo = NULL;
static const char* k_from_hi = NULL;

static int k_carry_holds(const void* p) {
    const char* q = (const char*)p;
    return q >= k_from_lo && q < k_from_hi;
}

/* The tenure of one depth. */
static int k_ten_at_holds(long long d, const void* p) {
    const char* q = (const char*)p;
    for (KTenBlock* b = k_ten_blocks[d]; b; b = b->next)
        if (q >= b->data && q < b->data + b->used) return 1;
    return 0;
}

static void k_from_window(int on) {
    k_from_lo = NULL;
    k_from_hi = NULL;
    if (!on || k_beat_depth <= 0 || k_beat_depth > K_BEAT_MAX) return;
    if (k_ten_bytes[k_beat_depth - 1] > K_TEN_CAP) return;
    KCarryBuf* b = &k_carries[k_beat_depth - 1].from;
    if (!b->data) return;
    k_from_lo = b->data;
    k_from_hi = b->data + b->cap;
}

/* Each block is twice the one before it. That is what keeps the list short
   enough for k_ten_holds to walk: K_TEN_CAP is 64 MiB, so doubling from 64
   KiB runs out of licence after eleven blocks. The tail of the last block is
   address space rather than pages -- malloc mmaps anything this size and
   untouched pages are never resident -- so the peak this costs is not memory.
   Opened out of line and preserve_most: a block opens fourteen times on the
   run program against 74,551 carves, and the carve's callers kept a frame
   for the two mallocs. */
static __attribute__((noinline, cold, preserve_most)) KTenBlock* k_ten_block_open(long long d, KTenBlock* b, size_t n) {
    size_t grow = b ? b->cap * 2 : (size_t)K_TEN_BLOCK;
    size_t cap = n > grow ? n : grow;
    KTenBlock* nb = malloc(sizeof(KTenBlock));
    if (!nb) { fputs("out of memory\n", stderr); exit(1); }
    nb->data = malloc(cap);
    if (!nb->data) { fputs("out of memory\n", stderr); exit(1); }
    nb->cap = cap;
    nb->used = 0;
    nb->next = k_ten_blocks[d];
    k_ten_blocks[d] = nb;
    k_ten_mask |= 1ull << d;
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) k_stat_ten_blocks++;
    return nb;
}

static int k_loop_lodges(long long d, size_t n);

static void* k_ten_alloc(size_t n) {
    long long d = k_beat_depth - 1;
    KTenBlock* b = k_ten_blocks[d];
    if (!b && d > 0) {
        /* A beat that has no block yet opens its tenure in the block the
           depth outside already holds, when that block has room. An inner
           loop whose result is heap hands its block up at every pop, and
           runbench's did forty-nine times a phase: forty-nine 256 KiB blocks
           in the outer depth for 78 KB of tenured bytes, every one walked by
           every ask. Bytes carved here are accounted to the outer depth and
           freed with it, which is where a handed-up block's bytes went
           anyway; the licence check is the outer depth's too. */
        KTenBlock* pb = k_ten_blocks[d - 1];
        if (pb && pb->cap - pb->used >= n && k_ten_bytes[d - 1] <= K_TEN_CAP
            && k_loop_lodges(d, n)) {
            void* out = pb->data + pb->used;
            pb->used += n;
            k_ten_bytes[d - 1] += n;
            k_ten_any = 1;
            return out;
        }
    }
    if (!b || b->cap - b->used < n) b = k_ten_block_open(d, b, n);
    void* out = b->data + b->used;
    b->used += n;
    k_ten_bytes[d] += n;
    k_ten_any = 1;
    return out;
}

/* A tenure block holds copies the evacuation made because the value had lived
   a lap, and `k_survives_x` answers yes for a pointer into one. That answer is
   what lets the walk prune: a survivor whose immediate interior survives is
   shared rather than copied, and the walk stops there. For the arena the prune
   is sound, because arena allocation is monotonic and a survivor can only point
   at storage older than itself. Tenure storage is younger than the survivors
   that come to hold it, so the prune hides it — an arena record can carry a
   tenured string with no arena pointer anywhere on the path to say so.
   `k_beat_pop` then freed the block while that record was still reachable, and
   the read segfaulted. The trend gate hit it whenever a counter in the first
   golden it reads had moved: two frames of `k_copy_size` and a KStr in a
   munmap'd page.

   A heap result keeps the region alive — `k_beat_pop` does not rewind for one —
   so the blocks a survivor may still point into are handed to the depth outside
   rather than freed. They go at the first pop that does rewind, which is where
   everything the beat allocated goes back. `k_ten_bytes` travels with them, so
   `K_TEN_CAP` still bounds what one depth may hold.

   One case is narrower rather than closed: a node BELOW that mark, repaired to
   hold a tenured pointer, outlives the rewind that frees the block. The place
   to close it is `k_repaired_settle`, which exists to move repaired slots into
   the arena and does not move the ones that landed in tenure, because
   `k_survives_x` answers yes for those too.

   That is REACHED, and by exactly one program in the tree:
   `tests/golden/mem/a_repaired_node_below_the_mark_holds_tenure.kso`. Four
   earlier attempts missed it because the two halves are disjoint across the
   benchmark corpus — widebench, indexbench and scanbench tenure and never
   repair; encodebench and pendbench repair and never tenure — so no shape
   already in the tree does both. Building the carried list inside the bind
   and the accumulator outside it does.

   Reaching it is harmless, and until 2026-09-22 this comment said the hand up
   was why: the beat's result is a heap value, so the block goes to the depth
   outside instead of being freed and outlives every read of the repaired node.
   The carry's deep copy is what makes it harmless. `k_beat_pop_slow` runs the
   copy first and hands up after, and poisoning the depth's live tenure bytes
   at three points one step apart says which step matters — before the copy the
   fixture dies reading a length out of 0xAB, after the copy and before the
   three migrates it is correct, and at the hand up it is correct. The copy
   reads the tenured bytes out; after it nothing below the mark points into
   tenure, which is why replacing the hand up with a release leaves this
   program clean under AddressSanitizer.

   The hand up is load-bearing elsewhere — an inner beat that shares the outer
   depth's block, which is a different fixture — and `ten_handups` is what
   makes the difference visible. `ten_blocks` and `ten_frees` cannot see it:
   the hand up moves only WHERE the free happens, so the block is claimed once
   and given back once either way. This comment's last two lines used to claim
   the fixture below turned red on a change that stopped handing them up. It
   did not, for a fortnight, and all sixty-seven .mem goldens agreed with it.
   `scripts/ratchet/mutations/a_tenure_block_freed_where_it_was_handed_up.sh`
   makes the claim a thing CI checks rather than a thing written here. */
static void k_ten_hand_up(long long d) {
    if (!k_ten_blocks[d] || d == 0) return;
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) k_stat_ten_handups++;
    KTenBlock* tail = k_ten_blocks[d];
    while (tail->next) tail = tail->next;
    tail->next = k_ten_blocks[d - 1];
    k_ten_blocks[d - 1] = k_ten_blocks[d];
    k_ten_bytes[d - 1] += k_ten_bytes[d];
    k_ten_blocks[d] = NULL;
    k_ten_bytes[d] = 0;
    k_ten_mask = (k_ten_mask & ~(1ull << d)) | (1ull << (d - 1));
}

static void k_ten_free(KTenBlock* b) {
    while (b) {
        KTenBlock* next = b->next;
        free(b->data);
        free(b);
        b = next;
        if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) k_stat_ten_frees++;
    }
}

static void k_ten_release(long long d) {
    KTenBlock* head = k_ten_blocks[d];
    /* `k_ten_any` summarises whether ANY of the sixty-four depths holds a
       block, and recomputing it walks all sixty-four. Only this depth can
       have changed here, so a depth that held nothing leaves the summary
       exactly as it was. Every beat pop used to pay the walk. */
    if (!head) return;
    k_isv_forget_all();
    k_ten_free(head);
    k_ten_blocks[d] = NULL;
    k_ten_bytes[d] = 0;
    k_ten_mask &= ~(1ull << d);
    k_ten_any = k_ten_mask != 0;
}

