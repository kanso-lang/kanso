static size_t k_copy_seen_live;
static size_t k_copy_map_live;

/* mark visited; returns 1 when already seen this generation */
static int k_copy_seen_check(const void* p) {
    KPtrSlot* s = k_ptrmap_at(&k_copy_seen, p, &k_copy_seen_live);
    if (s->gen == k_copy_seen.gen) return 1;
    s->gen = k_copy_seen.gen;
    s->key = p;
    s->val = NULL;
    k_copy_seen_live++;
    return 0;
}

/* fresh: the mark of the beat a carried pop is closing. The walk may prune at a
   survivor whose immediate interior survives, which is as far as
   k_interior_survives can see, and the pop retires the depth's carry pair. A
   node made since the last stage can hold a carried value two levels down, so
   the walk never prunes at a node above this mark, and asks an older node
   about its slots against the mark. A write in place gives an older node such
   a value only one level down: one that two holders could see is a copy. */
typedef struct {
    KCarryBuf* buf; KMark* mark; int to_arena; int in_ten;
    /* Set by a copy into storage no beat owns, a constant's or a pool's: a
       held cell it reaches is kept for good (K_CELL_KEPT). */
    int keeps;
    KMark* fresh;
    /* Set where the rewind is this copy's own, so a builder may move. */
    int moves;
} KCopy;

/* A string builder leaving a lap takes its storage with it. The storage is
   malloc'd, so no rewind reaches it, and only the header has to be written
   somewhere that lasts. Copying the bytes into the arena instead left a plain
   string, and the next lap's join made a new builder and copied all of it
   again: a string kept in a map in a loop's state cost the square of its
   length. A short string is copied as any other is, since a builder's room
   can be many times what it holds. */
#define K_MOVE_MIN 256

static inline int k_str_moves(const KStr* s) { return s->cap > 0 && s->len >= K_MOVE_MIN; }

static int k_size_moves = 0;

/* A header that lands in the arena stays there, whether or not anything joins
   onto it again, so it keeps no more room than it uses. The next join makes
   more. Trimming may move the text, so it waits until every copy is made: a
   bytes value the same lap carries may still be reading it. */
static __attribute__((noinline, cold)) void k_str_trim(KStr* s) {
    char* base = realloc(s->data - K_STR_HEAD, (size_t)(K_STR_HEAD + s->len + 1));
    if (!base) return;
    if (K_COUNTING && k_stats_on > 0) k_stat_held_live -= (long long)s->cap - s->len;
    s->data = base + K_STR_HEAD;
    s->cap = (int)s->len;
}

/* The headers moved since the last rewind. Each is given its owner once the
   rewind is over and the header is where it will stay. */
static KStr** k_moved = NULL;
static long long k_moved_n = 0, k_moved_cap = 0;

static __attribute__((noinline, cold)) void k_moved_note(KStr* s) {
    if (k_moved_n == k_moved_cap) {
        k_moved_cap = k_moved_cap ? k_moved_cap * 2 : 64;
        k_moved = realloc(k_moved, sizeof(KStr*) * (size_t)k_moved_cap);
        if (!k_moved) { fputs("out of memory\n", stderr); exit(1); }
    }
    k_moved[k_moved_n++] = s;
}

static __attribute__((noinline, cold, preserve_most)) void k_permreg_add(const void* header, KValue** slot);

static __attribute__((noinline, cold)) void k_moved_own(void) {
    for (long long i = 0; i < k_moved_n; i++) {
        KStr* s = k_moved[i];
        if (s->cap <= 0) continue;
        k_str_trim(s);
        k_permreg_add(s, (KValue**)((uintptr_t)s | K_PERM_STR));
    }
    k_moved_n = 0;
}

static void* k_copy_alloc(KCopy* cp, size_t n) {
    n = (n + 15) & ~(size_t)15;
    /* What the copying strategy costs, at the one point every evacuated byte
       passes through. A refcounting runtime pays none of it and pays per
       reference instead, so this is the side of that trade beats can measure.
       The arena path is counted here and in allocs both: the two ask different
       questions, one what was allocated and one why. */
    if (K_COUNTING) k_stat_evac_bytes += (long long)n;
    if (K_COUNTING) k_stat_evac_allocs++;
    if (cp->to_arena) return k_alloc(n);
    if (cp->in_ten) return k_ten_alloc(n);
    /* The sizing walk counted what this copy may write, and the buffer was
       grown to that count. A copy that writes more has outrun the walk and
       would run off the end of the malloc'd buffer, a corruption nothing reads
       until much later, if at all. Refused here so it is seen where it happens. */
    if (__builtin_expect(cp->buf->used + n > cp->buf->cap, 0))
        k_die("a carry copied more than its sizing walk counted");
    void* p = cp->buf->data + cp->buf->used;
    cp->buf->used += n;
    return p;
}

static size_t k_copy_size(KValue v, KMark* m);

/* A node below the mark survives the rewind; the storage it points at does
   not necessarily, and sharing the node shares whatever is left of it. That
   happens whenever a value taken out of a carry buffer is built into a fresh
   node — the node lands in the arena, its field still points at the buffer,
   and the buffer is retired two carries later. So a node is only shareable
   when its own interior is a survivor too; otherwise it is copied, and the
   copy walks the field that left. Only the immediate interior is asked
   about, which keeps the walk pruning at everything that has not left. */
/* For a long list that outlives beat `d` (which has staged, so it always exits
   through `k_beat_pop_slow` or `k_beat_abandon`), remember how many leading
   slots already survive `k_beat_stack[d]` and hold no thunk. Appending via
   `push` leaves that prefix valid; `put` clamps it at the written index; and
   popping, abandoning, restarting or freeing tenure clears the table. */
static int k_mark_depth(const KMark* m) {
    if (!m) return -1;
    long long d = m - k_beat_stack;
    return (d >= 0 && d < K_BEAT_MAX) ? (int)d : -1;
}

static __attribute__((noinline)) long long k_isv_clean_get_slow(const void* p, int d) {
    KPtrSlot* memo = k_ptrmap_at(&k_isv_list, p, &k_isv_live);
    if (memo->gen == k_isv_list.gen && memo->key == p && memo->val) {
        uintptr_t v = (uintptr_t)memo->val;
        int ed = (int)(v & 63);
        if (ed <= d) return (long long)(v >> 6);
    }
    return 0;
}

static inline long long k_isv_clean_get(const void* p, const KMark* m) {
    if (__builtin_expect(k_isv_max_d < 0, 1)) return 0;
    int d = k_mark_depth(m);
    if (d < 0) return 0;
    return k_isv_clean_get_slow(p, d);
}

static __attribute__((noinline, cold)) void k_isv_clean_set(const void* p, const KMark* m, long long clean) {
    if (clean <= 0) return;
    int d = k_mark_depth(m);
    if (d < 0 || (d > 0 && !k_carries[d].used_flag)) return;
    if (!k_isv_list.slots) {
        k_ptrmap_begin(&k_isv_list);
        k_isv_live = 0;
        k_isv_max_d = -1;
    }
    KPtrSlot* memo = k_ptrmap_at(&k_isv_list, p, &k_isv_live);
    if (memo->gen == k_isv_list.gen && memo->key == p && memo->val) {
        uintptr_t ov = (uintptr_t)memo->val;
        int od = (int)(ov & 63);
        long long oc = (long long)(ov >> 6);
        if (od <= d && oc >= clean) return;
    } else {
        k_isv_live++;
    }
    memo->gen = k_isv_list.gen;
    memo->key = p;
    memo->val = (void*)(((uintptr_t)clean << 6) | (uintptr_t)d);
    if (d > k_isv_max_d) k_isv_max_d = d;
}

static __attribute__((noinline, cold)) void k_isv_clamp_slow(const void* p, long long idx) {
    KPtrSlot* memo = k_ptrmap_at(&k_isv_list, p, &k_isv_live);
    if (memo->gen == k_isv_list.gen && memo->key == p && memo->val) {
        uintptr_t ov = (uintptr_t)memo->val;
        long long oc = (long long)(ov >> 6);
        if (idx < oc) memo->val = idx > 0 ? (void*)(((uintptr_t)idx << 6) | (ov & 63)) : NULL;
    }
}

static inline void k_isv_clamp(const void* p, long long idx) {
    if (__builtin_expect(k_isv_max_d >= 0, 0)) k_isv_clamp_slow(p, idx);
}

static long long k_slots_survive_from(const KValue* slots, long long start, long long n, KMark* m) {
    for (long long i = start; i < n; i++) {
        if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) k_stat_survive_slots++;
        /* the cell survives, but what it captured may not — only the copy
           walk can answer that, so a thunk slot is never shareable as-is */
        if (slots[i].tag == K_THUNK) return i;
        if (!k_is_heap(slots[i].tag)) continue;
        if (!k_survives_x((const void*)(intptr_t)slots[i].payload, m)) return i;
    }
    return n;
}

static int k_slots_survive(const KValue* slots, long long n, KMark* m) {
    for (long long i = 0; i < n; i++) {
        if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) k_stat_survive_slots++;
        /* the cell survives, but what it captured may not — only the copy
           walk can answer that, so a thunk slot is never shareable as-is */
        if (slots[i].tag == K_THUNK) return 0;
        if (!k_is_heap(slots[i].tag)) continue;
        if (!k_survives_x((const void*)(intptr_t)slots[i].payload, m)) return 0;
    }
    return 1;
}

static int k_interior_survives(KValue v, const void* p, KMark* m) {
    switch (v.tag) {
        /* A builder's storage is malloc'd precisely so a rewind cannot reach
           it, and a positive cap is what says so. Copying one would strip the
           cap and the next append would find a plain string where it left a
           builder. */
        case K_REFUSED:
        case K_STR: {
            KStr* st = (KStr*)p;
            return st->cap > 0 || k_survives_x(st->data, m);
        }
        case K_BIG:
        case K_BYTES: {
            KBytes* b = (KBytes*)p;
            return k_bytes_malloced(b) || k_survives_x(b->data, m);
        }
        case K_LIST: {
            KList* l = (KList*)p;
            if (!k_survives_x(l->items, m)) return 0;
            if (__builtin_expect(l->len >= K_ISV_MIN, 0) && k_mark_depth(m) >= 0) {
                long long clean = k_isv_clean_get(p, m);
                if (clean > l->len) clean = 0;
                if (clean == 0 && m != &k_beat_stack[0] && k_beat_depth > 0
                    && k_survives_x(p, &k_beat_stack[0])
                    && k_survives_x(l->items, &k_beat_stack[0])) {
                    long long hit0 = k_slots_survive_from(l->items, 0, l->len, &k_beat_stack[0]);
                    if (hit0 > 0) {
                        k_isv_clean_set(p, &k_beat_stack[0], hit0);
                        if (hit0 == l->len) return 1;
                        clean = hit0;
                    }
                }
                long long hit = k_slots_survive_from(l->items, clean, l->len, m);
                if (hit > clean) k_isv_clean_set(p, m, hit);
                return hit == l->len;
            }
            return k_slots_survive(l->items, l->len, m);
        }
        case K_MAP: {
            KMap* mp = (KMap*)p;
            return k_survives_x(mp->pairs, m) && k_slots_survive(mp->pairs, 2 * mp->len, m);
        }
        case K_REC: {
            KRec* r = (KRec*)p;
            return k_survives_x(r->fields, m) && k_slots_survive(r->fields, r->nfields, m);
        }
        case K_CLOSURE: {
            KClosure* cl = (KClosure*)p;
            return k_survives_x(cl->env, m) && k_slots_survive((KValue*)cl->env, cl->ncaps, m);
        }
        case K_DESC: {
            KDesc* d = (KDesc*)p;
            KValue pair[2] = { d->x, d->y };
            return k_slots_survive(pair, 2, m);
        }
        default: return 1;
    }
}

/* The cohort guard sizes a survivor only until the verdict is settled: a
   walk past the budget already means "keep", and the seen-map the walk
   feeds would otherwise grow with the whole survivor. Zero disables the
   budget (the carry's own full-size pass). */
static size_t k_copy_size_budget = 0;
static size_t k_copy_size_spent = 0;

static int k_size_in_ten = 0;

static size_t k_copy_size_ptr(const void* p, size_t n, KMark* m) {
    (void)p;
    size_t rounded = (n + 15) & ~(size_t)15;
    k_copy_size_spent += rounded;
    if (k_size_in_ten) return 0;
    return rounded;
}

static size_t k_repair_size(KValue v, const void* p, KMark* m);

/* The slots of the lists and maps a stage repaired where they stand, and the
   bytes copied into the carry buffer to settle them. */
static size_t k_repair_walked = 0;
static size_t k_repair_copied = 0;

/* `k_copy_size` returns zero for an immediate and for nothing else without
   looking at it, so a caller walking a container can skip the call entirely.
   deepbench folds over lists of ints, and the call it used to make per element
   existed only to return zero. A string in the token store has nothing to size
   either, since no rewind reaches it: a document's keys and short words were
   58% of the calls that sized the one oneshot decodes (kanso#2618). */
static inline int k_worth_sizing(KValue v) {
    if (v.tag == K_STR) return !k_token_holds((const void*)(intptr_t)v.payload);
    return k_is_heap(v.tag) || v.tag == K_THUNK;
}

static int k_memo_walked(KThunk* t, KMark* m);

static size_t k_copy_size(KValue v, KMark* m) {
    /* A thunk cell is malloc'd and survives every rewind, but what it holds
       — captured args, or a forced result — may live in the arena about to
       go. The cell itself is never copied; its slots are sized like any
       other survivor's interior. */
    if (v.tag == K_THUNK) {
        KThunk* t = (KThunk*)(intptr_t)v.payload;
        if (k_copy_seen_check(t)) return 0;
        size_t n = 0;
        if (k_memo_walked(t, m)) n += k_copy_size(t->result, m);
        for (int i = 0; i < t->argc; i++) n += k_copy_size(t->args[i], m);
        return n;
    }
    if (!k_is_heap(v.tag)) return 0;
    if (k_carry_holds((const void*)(intptr_t)v.payload)) k_size_in_ten = 1;
    if (k_copy_size_budget && k_copy_size_spent > k_copy_size_budget) return 0;
    const void* p = (const void*)(intptr_t)v.payload;
    if (k_survives_x(p, m)) {
        if (k_interior_survives(v, p, m)) return 0;
        if (k_const_n && k_const_holds(p)) return 0;
        if (k_copy_seen_check(p)) return 0;
        return k_repair_size(v, p, m);
    }
    if (k_copy_seen_check(p)) return 0;
    size_t n = 0;
    switch (v.tag) {
        case K_REFUSED:
        case K_STR: {
            KStr* s = (KStr*)p;
            n += k_copy_size_ptr(s, sizeof(KStr), m);
            /* Storage that follows its header lies where the header does,
               and the header was just found not to survive; only a string
               whose bytes live elsewhere -- a slice's, a builder's -- needs
               the walk asked again of its data. */
            if (s->data == (char*)(s + 1)
                || (!(!k_size_in_ten && k_size_moves && k_str_moves(s))
                    && !k_survives_x(s->data, m)))
                n += k_copy_size_ptr(s->data, (size_t)s->len + 1, m);
            break;
        }
        case K_BIG:
        case K_BYTES: {
            KBytes* b = (KBytes*)p;
            n += k_copy_size_ptr(b, sizeof(KBytes), m);
            if (b->data == (const unsigned char*)(b + 1) || !k_survives_x(b->data, m))
                n += k_copy_size_ptr(b->data, (size_t)b->len, m);
            break;
        }
        case K_LIST: {
            KList* l = (KList*)p;
            n += k_copy_size_ptr(l, sizeof(KList), m);
            n += k_copy_size_ptr(l->items, sizeof(KBuf) + sizeof(KValue) * (size_t)(l->len ? l->len : 1), m);
            for (long long i = 0; i < l->len; i++)
                if (k_worth_sizing(l->items[i])) n += k_copy_size(l->items[i], m);
            break;
        }
        case K_MAP: {
            KMap* mp = (KMap*)p;
            n += k_copy_size_ptr(mp, sizeof(KMap), m);
            n += k_copy_size_ptr(mp->pairs, sizeof(KBuf) + sizeof(KValue) * (size_t)(2 * (mp->len ? mp->len : 1)), m);
            for (long long i = 0; i < 2 * mp->len; i++)
                if (k_worth_sizing(mp->pairs[i])) n += k_copy_size(mp->pairs[i], m);
            break;
        }
        case K_SUB: {
            KSub* sb = (KSub*)p;
            n += k_copy_size_ptr(sb, sizeof(KSub), m);
            if (k_worth_sizing(sb->inner)) n += k_copy_size(sb->inner, m);
            break;
        }
        case K_REC: {
            KRec* r = (KRec*)p;
            n += k_copy_size_ptr(r, sizeof(KRec), m);
            n += k_copy_size_ptr(r->fields, sizeof(KValue) * (size_t)(r->nfields ? r->nfields : 1), m);
            for (long long i = 0; i < r->nfields; i++)
                if (k_worth_sizing(r->fields[i])) n += k_copy_size(r->fields[i], m);
            break;
        }
        case K_CLOSURE: {
            KClosure* cl = (KClosure*)p;
            n += k_copy_size_ptr(cl, sizeof(KClosure), m);
            n += k_copy_size_ptr(cl->env, sizeof(KValue) * (size_t)(cl->ncaps ? cl->ncaps : 1), m);
            /* A capture or a description's slot is an int or a string as
               often as a pointer, and the chain step sizes its continuation
               every lap: 176,113 of the 510,001 slots the walk visited on
               the run program were immediates, each paying a call whose
               first test sent it back. The list arm has asked first since
               deepbench; the closure, description and subtype arms ask
               now. */
            for (long long i = 0; i < cl->ncaps; i++)
                if (k_worth_sizing(((KValue*)cl->env)[i]))
                    n += k_copy_size(((KValue*)cl->env)[i], m);
            break;
        }
        case K_DESC: {
            KDesc* d = (KDesc*)p;
            n += k_copy_size_ptr(d, sizeof(KDesc), m);
            if (k_worth_sizing(d->x)) n += k_copy_size(d->x, m);
            if (k_worth_sizing(d->y)) n += k_copy_size(d->y, m);
            break;
        }
        default: break;
    }
    return n;
}

/* A survivor whose interior has left: the node itself outlives the rewind and
   only some of its slots point at storage that does not. Copying the node
   would answer that, and it is what a rewind used to do — but a copy lands in
   the carry buffer, which is not the arena, so the node never survives again
   and every later carry re-copies the whole of it. That is the quadratic:
   linear carries, each walking a structure that grows with the input.

   Repairing instead evacuates only the slots that left and writes them back,
   leaving the node where it is. It is what a copying collector does with a
   forwarding pointer, and it is sound for the same reason: anybody else
   holding this node held the same doomed pointer, and now holds a live one. */
static size_t k_repair_size(KValue v, const void* p, KMark* m) {
    size_t n = 0;
    switch (v.tag) {
        case K_REFUSED:
        case K_STR: {
            KStr* st = (KStr*)p;
            if (!k_survives_x(st->data, m)) n += k_copy_size_ptr(st->data, (size_t)st->len + 1, m);
            break;
        }
        case K_BIG:
        case K_BYTES: {
            KBytes* b = (KBytes*)p;
            if (!k_survives_x(b->data, m)) n += k_copy_size_ptr(b->data, (size_t)b->len, m);
            break;
        }
        case K_LIST: {
            KList* l = (KList*)p;
            /* The repair leaves storage of a list's own where it is, so it is
               no part of what the copy will take. */
            if (!k_survives_x(l->items, m) && !k_buf_malloced(k_buf_of(l->items)))
                n += k_copy_size_ptr(l->items, sizeof(KBuf) + sizeof(KValue) * (size_t)(l->len ? l->len : 1), m);
            long long start = l->len >= K_ISV_MIN ? k_isv_clean_get(p, m) : 0;
            if (start > l->len) start = 0;
            if (K_COUNTING) k_stat_survive_slots += l->len - start;
            for (long long i = start; i < l->len; i++)
                if (k_worth_sizing(l->items[i])) n += k_copy_size(l->items[i], m);
            break;
        }
        case K_MAP: {
            KMap* mp = (KMap*)p;
            if (!k_survives_x(mp->pairs, m) && !k_buf_malloced(k_buf_of(mp->pairs)))
                n += k_copy_size_ptr(mp->pairs, sizeof(KBuf) + sizeof(KValue) * (size_t)(2 * (mp->len ? mp->len : 1)), m);
            if (K_COUNTING) k_stat_survive_slots += 2 * mp->len;
            for (long long i = 0; i < 2 * mp->len; i++)
                if (k_worth_sizing(mp->pairs[i])) n += k_copy_size(mp->pairs[i], m);
            break;
        }
        case K_REC: {
            KRec* r = (KRec*)p;
            if (!k_survives_x(r->fields, m))
                n += k_copy_size_ptr(r->fields, sizeof(KValue) * (size_t)(r->nfields ? r->nfields : 1), m);
            for (long long i = 0; i < r->nfields; i++)
                if (k_worth_sizing(r->fields[i])) n += k_copy_size(r->fields[i], m);
            break;
        }
        case K_CLOSURE: {
            KClosure* cl = (KClosure*)p;
            if (!k_survives_x(cl->env, m))
                n += k_copy_size_ptr(cl->env, sizeof(KValue) * (size_t)(cl->ncaps ? cl->ncaps : 1), m);
            for (long long i = 0; i < cl->ncaps; i++) n += k_copy_size(((KValue*)cl->env)[i], m);
            break;
        }
        case K_DESC: {
            KDesc* d = (KDesc*)p;
            n += k_copy_size(d->x, m);
            n += k_copy_size(d->y, m);
            break;
        }
        case K_SUB: {
            KSub* sb = (KSub*)p;
            n += k_copy_size(sb->inner, m);
            break;
        }
        default: break;
    }
    return n;
}

static void k_copy_map_put(const void* p, void* copy) {
    KPtrSlot* slot = k_ptrmap_at(&k_copy_map, p, &k_copy_map_live);
    if (slot->gen != k_copy_map.gen) k_copy_map_live++;
    slot->gen = k_copy_map.gen;
    slot->key = p;
    slot->val = copy;
}

static void k_repair_interior(KValue v, void* p, KCopy* cp);
static void k_repaired_settle(KMark* m);

/* Containers repaired during one carry, so the pass after the rewind can find
   them again. A repair leaves the node in the arena and its evacuated slots in
   the carry buffer, which is malloc'd — so the node would fail the same check
   at the next carry, and repairing it again is the quadratic in another shape.
   The second pass moves those slots into the arena and moves the mark up over
   them, which is what makes the repair stick: the survivor region absorbs what
   a survivor still points at. */
static void k_loop_repaired(KValue v);

static KValue* k_repaired = NULL;
static long long k_repaired_n = 0, k_repaired_cap = 0;

static void k_repaired_note(KValue v) {
    k_loop_repaired(v);
    if (k_repaired_n == k_repaired_cap) {
        k_repaired_cap = k_repaired_cap ? k_repaired_cap * 2 : 64;
        k_repaired = realloc(k_repaired, sizeof(KValue) * (size_t)k_repaired_cap);
        if (!k_repaired) { fputs("out of memory\n", stderr); exit(1); }
    }
    k_repaired[k_repaired_n++] = v;
}

/* Nodes a repair wrote into that lie below an enclosing loop's mark. A pop
   copies its result out of the carry pair into the arena at the frontier, and
   a node the walk meets that survives but points at storage the pop retires is
   repaired in place. The frontier is in the enclosing loop's lap. When the
   repaired node is older than that loop's mark, it now points above the mark,
   and the enclosing loop's next stage rewinds the copy away. That stage's walk
   prunes at a survivor whose immediate interior survives, so it does not reach
   the node from the carried slots, and the node is left pointing at freed
   memory. The lox port's function calls did this: a record built before the
   evaluator's loop held a string in the outer loop's carry storage, an inner
   loop's pop copied the string to the frontier, and the evaluator's next stage
   gave it back.

   So the pop keeps the nodes it repaired below the enclosing mark here, and
   every stage revisits the ones below its own mark as extra roots before it
   rewinds. A stage copies what such a node points at into the carry and
   settles it back under its raised mark, which makes the node safe for that
   depth and not for the one outside it, so a node below the outer mark stays
   on the list for the outer stage. A rewind frees what lies above its mark,
   and the entries there go with it: while the list holds anything,
   `K_BUF_PEND` in `k_buf_dirty` sends every rewind to the slow path, which
   drops them.

   `settled` is the outermost depth whose mark lies above everything the node
   points at: the depth of the stage or the pop that last walked it. A rewind
   at that depth or inside it cannot reach what the node points at, so a loop
   that carries nothing walks the node on its first lap and not again.

   A list or map written in place is on the list too (`written`), put there by
   `k_wrote_old` when the write stored something younger than the container. Its
   `settled` is exact, since the write knows both ends, so a rewind inside that
   depth passes it over.

   A stage may tenure what a written container holds. That settles it for the
   loop's rewinds and not for its end, since a loop that answers with a scalar
   frees its tenure when it pops. `k_pend_settle_lap` asks before it does. */
#define K_BUF_PEND 2
typedef struct { KValue v; int settled; int written; } KPend;
static KPend* k_pend = NULL;
static long long k_pend_n = 0, k_pend_cap = 0;
/* No entry is settled past this depth, and this many were not written. They
   let a loop inside every entry's depth skip the list. */
static int k_pend_deepest = 0;
static long long k_pend_repairs = 0;

static __attribute__((noinline)) void k_pend_push(KValue v, int settled, int written) {
    if (k_pend_n == k_pend_cap) {
        k_pend_cap = k_pend_cap ? k_pend_cap * 2 : 64;
        k_pend = realloc(k_pend, sizeof(KPend) * (size_t)k_pend_cap);
        if (!k_pend) { fputs("out of memory\n", stderr); exit(1); }
    }
    k_pend[k_pend_n++] = (KPend){ v, settled, written };
    if (settled > k_pend_deepest) k_pend_deepest = settled;
    if (!written) k_pend_repairs++;
    k_buf_dirty |= K_BUF_PEND;
}

/* Start the list over, to be filled again from its own entries. */
static void k_pend_restart(void) {
    k_pend_n = 0;
    k_pend_deepest = 0;
    k_pend_repairs = 0;
}

static int k_pend_below(KValue v, KMark* m) {
    return k_where((const void*)(intptr_t)v.payload, m) == K_WHERE_BELOW;
}

static int k_carry_at_holds(long long d, const void* p);

/* The outermost depth whose tenure or carry pair holds `p`, or -1. */
static __attribute__((noinline, cold)) int k_malloced_home(const void* p) {
    int top = k_beat_depth < K_BEAT_MAX ? k_beat_depth : K_BEAT_MAX;
    for (int d = 0; d < top; d++)
        if (k_ten_at_holds(d, p) || k_carry_at_holds(d, p)) return d;
    return -1;
}

/* Does a container that stood at `p` keep its place through a rewind at depth
   `d`? The arena under the mark does, tenure does until its own depth pops,
   and so do the carry pairs of the loops outside. A frozen constant always
   does. An address none of them owns is one whose container is gone. A pop
   asks of the loop it is closing, so the depths come from `d` and not from the
   count, which is already one lower. */
static int k_keeps_place(const void* p, int d) {
    int w = k_where(p, &k_beat_stack[d]);
    if (w != K_WHERE_OUTSIDE) return w == K_WHERE_BELOW;
    if (k_ten_at_holds(d, p)) return 1;
    for (int i = 0; i < d; i++)
        if (k_ten_at_holds(i, p) || k_carry_at_holds(i, p)) return 1;
    return k_frozen_n && k_frozen_holds(p);
}

/* The same of a container the program has in hand, so that only what this
   loop's pair and the loops inside it own needs ruling out: a loop's tenure
   is a walk. */
static int k_live_keeps_place(const void* p, int d) {
    int w = k_where(p, &k_beat_stack[d]);
    if (w != K_WHERE_OUTSIDE) return w == K_WHERE_BELOW;
    if (k_carry_at_holds(d, p)) return 0;
    int top = k_beat_depth < K_BEAT_MAX ? k_beat_depth : K_BEAT_MAX;
    for (int i = d + 1; i < top; i++)
        if (k_carry_at_holds(i, p) || k_ten_at_holds(i, p)) return 0;
    return 1;
}

/* A bind chain's own beat, inside which its steps run. It rewinds only when it
   starts over and when it ends, and both go by the list of what the chain was
   given (`k_loop_given_pends`), so nothing waits on `k_pend` for it: an entry
   would be walked by every rewind of every loop the chain runs. */
#define K_CHAIN 2
static int k_pend_outside(long long d) {
    do d--; while (d >= 0 && k_carries[d].used_flag == K_CHAIN);
    return (int)d;
}

/* Is what stands at `p` gone, or liable to go, after a rewind at depth `d`? */
static int k_leaves_with(const void* p, int d) {
    int w = k_where(p, &k_beat_stack[d]);
    if (w != K_WHERE_OUTSIDE) return w == K_WHERE_ABOVE;
    return k_ten_at_holds(d, p) || k_carry_at_holds(d, p);
}

/* A LOOP THAT RUNS FOR LONG STARTS OVER. What a stage tenures, and what it
   settles under a raised mark, stays until the loop ends, and so does the
   malloc'd storage of a container tenured or settled there. A loop that fills a
   list, drops it and fills another kept every one, and a server is such a loop
   (kanso#2698). So once a loop holds a good deal more than it last found live,
   its next stage takes the mark back to where the loop began. Tenure stops
   counting as safe, everything the loop carries is copied out, and the rest
   goes: that stage is the loop's first again.

   What is older than the loop may point into what it holds, and the stage has
   to find those pointers too. `given` lists every older container the loop
   wrote into or repaired, and starting over walks each one again. The first
   list a loop is handed is usually among them. An older cell has no place on
   that list, since it may be freed while the loop runs, so evacuating one pins
   the loop, and a pinned loop keeps all it holds until it ends. */
/* Stress uses 128 KiB rather than 0 so small stress fixtures still exercise
   carry pairs and raised marks, while loops that grow past a block still
   restart. */
#ifdef KANSO_STRESS
#define K_LOOP_MIN (128ll << 10)
#else
#define K_LOOP_MIN (1ll << 20)
#endif
/* `how` is K_GIVEN_WRITE, K_GIVEN_REPAIR or both. */
typedef struct { KValue v; int how; } KGiven;
#define K_GIVEN_WRITE 1
#define K_GIVEN_REPAIR 2
typedef struct {
    KMark began;
    long long perm;
    long long due;
    int pinned;
    /* What it tenured in the block of the depth outside, which goes with that
       one. A loop that has started over keeps to blocks of its own. */
    int own;
    long long lodged;
    KGiven* given;
    long long given_n, given_cap;
} KLoop;
static KLoop k_loops[K_BEAT_MAX];

/* Is `p` storage the loop at depth `d` has built? Only a loop that has staged
   can tell. */
static __attribute__((noinline, cold)) int k_loop_holds(int d, const void* p) {
    if (!k_carries[d].used_flag) return 0;
    int w = k_where(p, &k_loops[d].began);
    if (w != K_WHERE_OUTSIDE) return w == K_WHERE_ABOVE;
    return k_malloced_home(p) >= d;
}

static void k_loop_pin(long long d) { k_loops[d].pinned = 1; }

/* May the loop at depth `d` tenure `n` more bytes in the block outside? */
static int k_loop_lodges(long long d, size_t n) {
    if (k_loops[d].own) return 0;
    k_loops[d].lodged += (long long)n;
    return 1;
}

static int k_by_address(const void* a, const void* b) {
    long long x = ((const KGiven*)a)->v.payload, y = ((const KGiven*)b)->v.payload;
    return (x > y) - (x < y);
}

/* The list has each container once after this, so it grows only while a loop
   finds older containers it had not written into before. */
static void k_loop_given_once(KLoop* lp) {
    if (!lp->given_n) return;
    qsort(lp->given, (size_t)lp->given_n, sizeof(KGiven), k_by_address);
    long long w = 1;
    for (long long i = 1; i < lp->given_n; i++) {
        KGiven* last = &lp->given[w - 1];
        if (lp->given[i].v.payload == last->v.payload) last->how |= lp->given[i].how;
        else lp->given[w++] = lp->given[i];
    }
    lp->given_n = w;
}

static void k_loop_note(KLoop* lp, KValue v, int how) {
    if (lp->given_n) {
        KGiven* last = &lp->given[lp->given_n - 1];
        if (last->v.payload == v.payload) { last->how |= how; return; }
    }
    if (lp->given_n == lp->given_cap) {
        k_loop_given_once(lp);
        if (lp->given_n * 2 >= lp->given_cap) {
            lp->given_cap = lp->given_cap ? lp->given_cap * 2 : 16;
            lp->given = realloc(lp->given, sizeof(KGiven) * (size_t)lp->given_cap);
            if (!lp->given) { fputs("out of memory\n", stderr); exit(1); }
        }
    }
    lp->given[lp->given_n++] = (KGiven){ v, how };
}

/* The older containers a loop at depth `d` was given something by, on the list
   again with everything to settle. */
static void k_loop_given_pends(int d) {
    k_loop_given_once(&k_loops[d]);
    for (long long i = 0; i < k_loops[d].given_n; i++) k_pend_push(k_loops[d].given[i].v, d + 1, 1);
}

/* The ones of them a rewind of the loop outside leaves standing. The steps of a
   chain that answers with a scalar have freed what they built by the time it
   ends, except what these hold: they were on the list through every step, and
   the last one's pop kept its lap for them. The rest are dead. */
static void k_loop_given_outlast(int d) {
    int out = k_pend_outside(d);
    if (out < 0) return;
    k_loop_given_once(&k_loops[d]);
    for (long long i = 0; i < k_loops[d].given_n; i++) {
        KGiven g = k_loops[d].given[i];
        if (((g.how & K_GIVEN_WRITE) && k_keeps_place((const void*)(intptr_t)g.v.payload, out))
            || ((g.how & K_GIVEN_REPAIR) && k_pend_below(g.v, &k_beat_stack[out])))
            k_pend_push(g.v, d + 1, 1);
    }
}

/* `v` was repaired. Any loop it is older than may have built what it was
   given. */
static __attribute__((noinline, cold)) void k_loop_repaired(KValue v) {
    int top = k_beat_depth < K_BEAT_MAX ? k_beat_depth : K_BEAT_MAX;
    for (int d = 0; d < top; d++)
        if (k_carries[d].used_flag && !k_loop_holds(d, (const void*)(intptr_t)v.payload))
            k_loop_note(&k_loops[d], v, K_GIVEN_REPAIR);
}

/* `v` went into the older container `holder`. */
static void k_loop_wrote(KValue holder, KValue v) {
    int top = k_beat_depth < K_BEAT_MAX ? k_beat_depth : K_BEAT_MAX;
    for (int d = 0; d < top; d++)
        if (k_carries[d].used_flag && !k_loop_holds(d, (const void*)(intptr_t)holder.payload)
            && (v.tag == K_THUNK || k_loop_holds(d, (const void*)(intptr_t)v.payload)))
            k_loop_note(&k_loops[d], holder, K_GIVEN_WRITE);
}

/* A cell's slots were moved. One this beat does not list may be older than the
   loop, and so may one no beat lists. */
static __attribute__((noinline, cold)) void k_loop_cell(const KThunk* t) {
    int home = (t->held >> K_CELL_DEPTH) - 1;
    int top = k_beat_depth < K_BEAT_MAX ? k_beat_depth : K_BEAT_MAX;
    for (int d = home + 1; d < top; d++) k_loop_pin(d);
}

static size_t k_drift_to(const void* at, const void* block, const char* end, const KBlock* top);

/* What the loop at depth `d` holds that a plain stage will not rewind: for a
   bind chain, everything written since it began; for a tail loop, what settled
   under its raised mark; plus what it tenured and what it took from malloc. A
   block counts for what is in it. One from the spare list may be far larger
   than what it was opened for, and a loop that counted it whole started over
   at every step that opened it. */
static long long k_loop_bytes(int d) {
    const KMark* m = &k_loops[d].began;
    const char* end = k_carries[d].used_flag == K_CHAIN ? k_arena : k_beat_stack[d].ptr;
    const KBlock* top = k_carries[d].used_flag == K_CHAIN ? k_blocks : k_beat_stack[d].block;
    size_t written = top == m->block ? (size_t)(end - m->ptr) : k_drift_to(m->ptr, m->block, end, top);
    return (long long)written + (long long)k_ten_bytes[d] + k_loops[d].lodged + k_perm_live - k_loops[d].perm;
}

static void k_loop_open(int d) {
    KLoop* lp = &k_loops[d];
    lp->began = k_beat_stack[d];
    lp->perm = k_perm_live;
    lp->due = K_LOOP_MIN;
    lp->pinned = 0;
    lp->given_n = 0;
    lp->own = 0;
    lp->lodged = 0;
    k_carries[d].used_flag = 1;
}

/* Whether this stage starts the loop over. */
static __attribute__((noinline)) int k_loop_due(int d) {
    KLoop* lp = &k_loops[d];
    return !lp->pinned && k_loop_bytes(d) >= lp->due;
}

/* Take the mark back to where the loop began. What the loop holds is
   registered at its own depth again, so the rewind frees it, and the tenure is
   handed to the caller, to free once everything live is out of it. A lazy
   answer that lay under the raised mark is counted as gone. */
static __attribute__((noinline, cold)) KTenBlock* k_loop_start_over(int d) {
    int from = d > 0 ? d - 1 : K_BEAT_MAX;
    long long w = 0, n = k_permreg_n[from];
    for (long long i = 0; i < n; i++) {
        KValue** slot = k_permreg[from][i];
        if (k_loop_holds(d, k_permreg_header(slot))) k_permreg_push(d, slot);
        else k_permreg[from][w++] = slot;
    }
    k_permreg_n[from] = w;
    w = 0;
    n = k_viewreg_n[from];
    for (long long i = 0; i < n; i++) {
        KMap* m = k_viewreg[from][i];
        if (k_loop_holds(d, m)) k_viewreg_push(d, m);
        else k_viewreg[from][w++] = m;
    }
    k_viewreg_n[from] = w;
    for (long long i = 0; i < k_cellreg_n[d]; i++) k_cellreg[d][i]->held &= ~K_CELL_TENURED;
    for (int i = 0; i <= d; i++) k_memo_lapped[i] = ++k_memo_laps;
    /* The loop's own containers are reached from what it carries or not at all.
       The older ones are written containers again, with everything to settle. */
    long long n_pend = k_pend_n;
    k_pend_restart();
    for (long long i = 0; i < n_pend; i++) {
        KPend e = k_pend[i];
        if (!k_loop_holds(d, (const void*)(intptr_t)e.v.payload)) k_pend_push(e.v, e.settled, e.written);
    }
    k_loop_given_pends(d);
    int reg = k_beat_stack[d].reg_any;
    k_beat_stack[d] = k_loops[d].began;
    k_beat_stack[d].reg_any = reg;
    k_loops[d].own = 1;
    k_loops[d].lodged = 0;
    KTenBlock* held = k_ten_blocks[d];
    k_ten_blocks[d] = NULL;
    k_ten_bytes[d] = 0;
    k_ten_mask &= ~(1ull << d);
    k_ten_any = k_ten_mask != 0;
    k_isv_forget_all();
    k_seek_str = NULL;
    k_lap_young = NULL;
    return held;
}

/* `v` went into the list or map `holder` where it stood, and `k_wrote` could
   not say the lap built the holder. The innermost depth at which `v` is the
   younger of the two is the one whose rewind would strand it first, and every
   depth outside that one follows. A cell is taken as young at every depth: it
   is malloc'd, and what it holds may be the lap's. */
__attribute__((noinline, cold)) void k_wrote_old(KValue holder, KValue v) {
    int top = k_beat_depth < K_BEAT_MAX ? k_beat_depth : K_BEAT_MAX;
    if (top <= 0) return;
    if (k_pend_n) {
        /* The innermost loop built what went in then, so every loop outside it
           was told of this container too. */
        KPend* last = &k_pend[k_pend_n - 1];
        if (last->written && last->settled == top && last->v.payload == holder.payload) return;
    }
    const void* hp = (const void*)(intptr_t)holder.payload;
    if (hp == k_lap_young && k_beat_top->ptr == k_lap_young_ptr) return;
    /* A container born in an earlier arena block of the innermost lap is
       younger than every active mark and every enclosing loop, so nothing
       written into it can dangle across any rewind. Remember it alongside
       the mark's arena pointer so a multi-block decode does not re-walk the
       block chain on every element pushed into its outer container. */
    if (k_beat_depth <= K_BEAT_MAX && k_above_mark(hp, &k_beat_stack[top - 1])) {
        k_lap_young = hp;
        k_lap_young_ptr = k_beat_stack[top - 1].ptr;
        return;
    }
    k_loop_wrote(holder, v);
    const void* p = (const void*)(intptr_t)v.payload;
    for (int d = top - 1; d >= 0; d--) {
        if (k_carries[d].used_flag == K_CHAIN || (v.tag != K_THUNK && !k_leaves_with(p, d))) continue;
        if (k_live_keeps_place(hp, d)) k_pend_push(holder, d + 1, 1);
        return;
    }
}

/* Must a rewind at depth `d` walk this entry first? A written one says exactly
   how deep it is settled. A repaired one is walked whenever a registry holds
   entries at that depth too, since the rewind frees their storage and only a
   walk says which of it the node still holds. */
static int k_pend_due(const KPend* e, int d) {
    if (e->written) return e->settled > d && k_keeps_place((const void*)(intptr_t)e->v.payload, d);
    return (e->settled > d || (k_reg_any_at(d) & ~K_REG_MEMO)) && k_pend_below(e->v, &k_beat_stack[d]);
}

/* Whether the list holds a repaired node below `m`. A loop whose result is a
   scalar rewinds its whole lap when it pops, on the reading that nothing older
   than its mark can point into the lap. A node on this list is the exception:
   a pop inside the loop repaired it to point at a copy at the frontier, which
   is in the lap. Rewinding there hands that copy back while the node still
   points at it, so such a pop keeps the lap instead and hands it up, as a pop
   with a heap result does, and the enclosing stage revisits the node. */
static __attribute__((noinline, cold)) int k_pend_holds_below(KMark* m) {
    if (!k_pend_repairs) return 0;
    for (long long i = 0; i < k_pend_n; i++)
        if (!k_pend[i].written && k_pend_below(k_pend[i].v, m)) return 1;
    return 0;
}

/* Whether a plain rewind at depth `d` could strand what a node on the list
   points at. */
static __attribute__((noinline, cold)) int k_pend_unsettled(long long d) {
    if (!k_pend_repairs && k_pend_deepest <= d) return 0;
    for (long long i = 0; i < k_pend_n; i++)
        if (k_pend_due(&k_pend[i], (int)d)) return 1;
    return 0;
}

/* A rewind to the outermost mark clears the list. What lies above that mark
   is freed by the rewind, and no stage outside it will ever revisit what lies
   below. An entry settled at this depth or outside it lies under this mark. */
static void k_pend_drop_above(KMark* m) {
    if (m == &k_beat_stack[0]) { k_pend_restart(); return; }
    long long d = m - k_beat_stack;
    if (d < 0 || d >= K_BEAT_MAX) return;
    if (!k_pend_repairs && k_pend_deepest <= d) return;
    long long n = k_pend_n;
    k_pend_restart();
    for (long long i = 0; i < n; i++) {
        KPend e = k_pend[i];
        if (e.written ? k_keeps_place((const void*)(intptr_t)e.v.payload, (int)d) : k_pend_below(e.v, m))
            k_pend_push(e.v, e.settled, e.written);
    }
}

/* A written entry a walk repaired stays on the list itself, and its place in
   the copy map says so. */
static char k_pend_kept;

/* What that walk may copy. The container's own storage is counted whether or
   not a carried slot was sized with it. */
static size_t k_pend_size(KValue v, KMark* m) {
    const void* p = (const void*)(intptr_t)v.payload;
    if (k_interior_survives(v, p, m)) return 0;
    if (k_survives_x(p, m) && k_copy_seen_check(p)) return 0;
    return k_repair_size(v, p, m);
}

/* Keep the nodes this walk repaired that the next rewind outside depth `d` could
   still strand: the ones below its mark. */
static __attribute__((noinline)) void k_pend_keep_repaired(long long d) {
    if (d <= 0 || d > K_BEAT_MAX) return;
    int out = k_pend_outside(d);
    if (out < 0) return;
    KMark* outer = &k_beat_stack[out];
    for (long long i = 0; i < k_repaired_n; i++) {
        if (!k_pend_below(k_repaired[i], outer)) continue;
        if (k_pend_n > k_pend_repairs) {
            const void* p = (const void*)(intptr_t)k_repaired[i].payload;
            KPtrSlot* slot = k_ptrmap_at(&k_copy_map, p, &k_copy_map_live);
            if (slot->gen == k_copy_map.gen && slot->key == p && slot->val == &k_pend_kept) continue;
        }
        k_pend_push(k_repaired[i], (int)d, 0);
    }
}

/* Walk a written container where it stands, whatever would become of it as a
   carried value: it keeps its address, so its slots are repaired in place. One
   in an outer loop's pair may be carried as well, and then the map already
   leads to its copy. The container itself still holds what the lap built, so it
   is repaired too, and an odd key, which no node has, says that was done. */
static void k_pend_walk(KValue v, KMark* m, KCopy* cp) {
    void* p = (void*)(intptr_t)v.payload;
    if (k_interior_survives(v, p, m)) return;
    KPtrSlot* slot = k_ptrmap_at(&k_copy_map, p, &k_copy_map_live);
    if (slot->gen == k_copy_map.gen && slot->key == p) {
        if (slot->val == p) return;
        const void* done = (const char*)p + 1;
        slot = k_ptrmap_at(&k_copy_map, done, &k_copy_map_live);
        if (slot->gen == k_copy_map.gen && slot->key == done) return;
        k_copy_map_put(done, p);
    } else {
        k_copy_map_put(p, p);
    }
    k_repaired_note(v);
    size_t b0 = cp->buf ? cp->buf->used : 0;
    k_repair_interior(v, p, cp);
    if (cp->buf && v.tag == K_LIST) k_repair_copied += cp->buf->used - b0;
}

/* The slots of each cell this walk met from the pair, as it found them: the
   result, then the arguments. A cell keeps its identity, so its slots are
   copied and written back in place, and a cell met first from the pair has
   them in the pair. If the same walk meets it again under tenure, the
   tenured holder is pruned at by every later walk and nothing copies those
   slots forward: the pair is written over two stages later and the cell is
   left pointing into it. So the second meeting copies the slots again, into
   tenure, from what is kept here. An ordinary node needs no such record,
   because the walk never writes into the node it copies from (#2415).
   The record belongs to one walk and is emptied when the copy map moves on. */
static KValue* k_cellsave;
static long long k_cellsave_n, k_cellsave_cap;
static unsigned long long k_cellsave_gen;

static long long k_cellsave_put(const KThunk* t) {
    if (k_cellsave_gen != k_copy_map.gen) {
        k_cellsave_gen = k_copy_map.gen;
        k_cellsave_n = 0;
    }
    long long at = k_cellsave_n;
    if (at + 1 + t->argc > k_cellsave_cap) {
        long long grown = k_cellsave_cap ? k_cellsave_cap * 2 : 64;
        KValue* wider = realloc(k_cellsave, sizeof(KValue) * (size_t)grown);
        if (!wider) { fputs("out of memory\n", stderr); exit(1); }
        k_cellsave = wider;
        k_cellsave_cap = grown;
    }
    k_cellsave[at] = t->result;
    for (int i = 0; i < t->argc; i++) k_cellsave[at + 1 + i] = t->args[i];
    k_cellsave_n = at + 1 + t->argc;
    return at;
}

static void k_memo_copy(KThunk* t, KValue was, KCopy* cp);

/* Tenuring is sticky, and it is never unset within one evacuation. A promoted
   node's fresh descendants must land beside it — leave one in the pair and the
   pair overwrites it two laps later while the tenured parent still points at
   it — and the cheap way to guarantee that is to stop asking. Everything the
   walk reaches after the first lived-a-lap node is tenured too, which costs a
   little storage and saves a save and a restore at every node of the hottest
   recursion in the runtime. Cleared where the evacuation starts. */
static KValue k_deep_copy(KValue v, KCopy* cp) {
    /* The malloc'd cell keeps its identity — every holder resolves through
       the same thunk — and only its slots evacuate, written back in place. */
    if (v.tag == K_THUNK) {
        KThunk* t = (KThunk*)(intptr_t)v.payload;
        if (K_CELL_CHECKING && t->site == K_SITE_LET_GO) {
            k_site = 0; k_site_id = 0;
            k_die("a lazy binding was carried after its cell was freed");
        }
        /* Before the map is asked: a cell met first from the carry pair and
           again from under tenure is tenured by the second meeting. */
        if (t->held) {
            t->held |= cp->keeps ? K_CELL_KEPT
                     : cp->in_ten ? K_CELL_TENURED : K_CELL_SEEN;
        }
        KPtrSlot* slot = k_ptrmap_at(&k_copy_map, t, &k_copy_map_live);
        if (slot->gen == k_copy_map.gen && slot->key == t) {
            /* An odd value is a place in `k_cellsave`: the cell's slots went
               to the pair. Under tenure they are copied again from what the
               walk found, and the map then says they are settled. */
            uintptr_t was = (uintptr_t)slot->val;
            if (!cp->in_ten || !(was & 1)) return v;
            long long at = (long long)(was >> 1);
            slot->val = t;
            k_memo_copy(t, k_cellsave[at], cp);
            for (int i = 0; i < t->argc; i++)
                t->args[i] = k_deep_copy(k_cellsave[at + 1 + i], cp);
            return v;
        }
        k_copy_map_put(t, cp->in_ten ? (void*)t
                                     : (void*)(uintptr_t)(2 * k_cellsave_put(t) + 1));
        k_memo_copy(t, t->result, cp);
        for (int i = 0; i < t->argc; i++) {
            KValue was = t->args[i];
            t->args[i] = k_deep_copy(was, cp);
            if (t->args[i].payload != was.payload) k_loop_cell(t);
        }
        return v;
    }
    if (!k_is_heap(v.tag)) return v;
    if (k_carry_holds((const void*)(intptr_t)v.payload)) cp->in_ten = 1;
    void* p = (void*)(intptr_t)v.payload;
    if (k_survives_x(p, cp->mark)) {
        if (!(__builtin_expect(cp->fresh != NULL, 0) && k_where(p, cp->fresh) == K_WHERE_ABOVE)
            && k_interior_survives(v, p, cp->mark)) return v;
        /* A constant from k_alloc_const is never written after it is built,
           so what it points at is as permanent as it is, and repairing it
           would write into a constant -- a marker record's NULL field array
           among them. A frozen CAF is not asked here: a proven in-place push
           can move a frozen list's items out of frozen storage, and that list
           needs the repair. */
        if (k_const_n && k_const_holds(p)) return v;
        KPtrSlot* slot = k_ptrmap_at(&k_copy_map, p, &k_copy_map_live);
        if (slot->gen == k_copy_map.gen && slot->key == p) {
            if (K_COUNTING) k_stat_carry_dedup++;
            return v;
        }
        k_copy_map_put(p, p);
        k_repaired_note(v);
        size_t b0 = cp->buf ? cp->buf->used : 0;
        k_repair_interior(v, p, cp);
        if (cp->buf && v.tag == K_LIST) k_repair_copied += cp->buf->used - b0;
        return v;
    }
    {
        /* A node copied into the pair before the walk began tenuring is not a
           copy a tenured parent may share. The tenured parent survives the
           next stage, whose walk prunes at it, and the pair is overwritten the
           stage after; so the parent copies the node again, into tenure, and
           the map hands that copy to whatever asks next. The first copy stays
           where its first holder put it, and the next stage walks that holder. */
        KPtrSlot* slot = k_ptrmap_at(&k_copy_map, p, &k_copy_map_live);
        if (slot->gen == k_copy_map.gen && slot->key == p
            && !(cp->in_ten && cp->buf && (char*)slot->val >= cp->buf->data
                 && (char*)slot->val < cp->buf->data + cp->buf->cap)) {
            if (K_COUNTING) k_stat_carry_dedup++;
            KValue out = v;
            out.payload = k_ptr(slot->val);
            return out;
        }
        /* Two maps, or two lists, may share one buffer. When this walk has
           repaired one of them where it stands, the slots the other reads
           already name copies in the pair. */
        if (cp->buf && !cp->in_ten
            && (size_t)((char*)p - cp->buf->data) < cp->buf->used) return v;
    }
    KValue out = v;
    switch (v.tag) {
        case K_REFUSED:
        case K_STR: {
            KStr* s = (KStr*)p;
            KStr* ns = k_copy_alloc(cp, sizeof(KStr));
            k_copy_map_put(p, ns);
            ns->len = s->len;
            /* The copy is the same characters, so a count already paid for
               carries over. Dropping it made every evacuation re-walk the
               string, which is the quadratic the count exists to remove. A
               builder's positive cap does not travel: the copy owns no room. */
            ns->cap = s->cap < 0 ? s->cap : 0;
            if (cp->moves && !cp->in_ten && k_str_moves(s)) {
                ns->data = s->data;
                ns->cap = s->cap;
                s->cap = 0;
                k_moved_note(ns);
            } else if (k_survives_x(s->data, cp->mark)) {
                ns->data = s->data;
            } else {
                ns->data = k_copy_alloc(cp, (size_t)s->len + 1);
                memcpy(ns->data, s->data, (size_t)s->len);
                ns->data[s->len] = 0;
            }
            out.payload = k_ptr(ns);
            break;
        }
        case K_BIG:
        case K_BYTES: {
            KBytes* b = (KBytes*)p;
            KBytes* nb = k_copy_alloc(cp, sizeof(KBytes));
            k_copy_map_put(p, nb);
            nb->len = b->len;
            nb->cap = 0;
            if (k_survives_x(b->data, cp->mark)) {
                nb->data = b->data;
            } else {
                unsigned char* d = k_copy_alloc(cp, (size_t)b->len);
                memcpy(d, b->data, (size_t)b->len);
                nb->data = d;
            }
            out.payload = k_ptr(nb);
            break;
        }
        case K_LIST: {
            KList* l = (KList*)p;
            KList* nl = k_copy_alloc(cp, sizeof(KList));
            k_copy_map_put(p, nl);
            KBuf* buf = k_copy_alloc(cp, sizeof(KBuf) + sizeof(KValue) * (size_t)(l->len ? l->len : 1));
            k_buf_set_cap(buf, l->len ? l->len : 1, 0);
            buf->used = l->len;
            KValue* items = (KValue*)(buf + 1);
            for (long long i = 0; i < l->len; i++) items[i] = k_deep_copy(l->items[i], cp);
            nl->len = l->len;
            nl->items = items;
            out.payload = k_ptr(nl);
            break;
        }
        case K_MAP: {
            KMap* mp = (KMap*)p;
            /* the copy's header starts with no view, so it takes no dead
               pairs with it */
            if (k_map_has_gone(mp)) k_map_close_gone(mp);
            KMap* nm = k_copy_alloc(cp, sizeof(KMap));
            k_copy_map_put(p, nm);
            KBuf* buf = k_copy_alloc(cp, sizeof(KBuf) + sizeof(KValue) * (size_t)(2 * (mp->len ? mp->len : 1)));
            k_buf_set_cap(buf, 2 * (mp->len ? mp->len : 1), 0);
            buf->used = 2 * mp->len;
            KValue* pairs = (KValue*)(buf + 1);
            for (long long i = 0; i < 2 * mp->len; i++) pairs[i] = k_deep_copy(mp->pairs[i], cp);
            nm->len = mp->len;
            nm->pairs = pairs;
            nm->sorted = NULL;
            nm->sorted_len = 0;
            out.payload = k_ptr(nm);
            break;
        }
        case K_SUB: {
            KSub* sb = (KSub*)p;
            KSub* nb = k_copy_alloc(cp, sizeof(KSub));
            k_copy_map_put(p, nb);
            nb->type_id = sb->type_id;
            nb->inner = k_deep_copy(sb->inner, cp);
            out.payload = k_ptr(nb);
            break;
        }
        case K_REC: {
            KRec* r = (KRec*)p;
            KRec* nr = k_copy_alloc(cp, sizeof(KRec));
            k_copy_map_put(p, nr);
            KValue* fields = k_copy_alloc(cp, sizeof(KValue) * (size_t)(r->nfields ? r->nfields : 1));
            for (long long i = 0; i < r->nfields; i++) fields[i] = k_deep_copy(r->fields[i], cp);
            nr->type_id = r->type_id;
            nr->nfields = r->nfields;
            nr->fields = fields;
            out.payload = k_ptr(nr);
            break;
        }
        case K_CLOSURE: {
            KClosure* cl = (KClosure*)p;
            KClosure* nc = k_copy_alloc(cp, sizeof(KClosure));
            k_copy_map_put(p, nc);
            KValue* env = k_copy_alloc(cp, sizeof(KValue) * (size_t)(cl->ncaps ? cl->ncaps : 1));
            for (long long i = 0; i < cl->ncaps; i++) env[i] = k_deep_copy(((KValue*)cl->env)[i], cp);
            nc->fn = cl->fn;
            nc->env = env;
            nc->ncaps = cl->ncaps;
            nc->arity = cl->arity;
            nc->body = cl->body;
            out.payload = k_ptr(nc);
            break;
        }
        case K_DESC: {
            KDesc* d = (KDesc*)p;
            KDesc* nd = k_copy_alloc(cp, sizeof(KDesc));
            k_copy_map_put(p, nd);
            nd->dtag = d->dtag;
            nd->x = k_deep_copy(d->x, cp);
            nd->y = k_deep_copy(d->y, cp);
            out.payload = k_ptr(nd);
            break;
        }
        default: break;
    }
    return out;
}

/* The repair itself. Every slot goes back through k_deep_copy, which answers
   immediately for one that is already safe — the point is not to skip the
   scan but to leave the node in the arena, so it is still a survivor at the
   next carry instead of a malloc'd copy that has to be walked again. */
static void k_repair_interior(KValue v, void* p, KCopy* cp) {
    switch (v.tag) {
        /* A builder's storage and a malloc'd byte buffer are out of a
           rewind's reach, which is why k_interior_survives passes them. A
           deep walk comes here without asking it, and copying the storage
           into the arena would turn a builder into a plain string that the
           next append copies again. */
        case K_REFUSED:
        case K_STR: {
            KStr* st = (KStr*)p;
            if (st->cap > 0 || k_survives_x(st->data, cp->mark)) break;
            char* d = k_copy_alloc(cp, (size_t)st->len + 1);
            memcpy(d, st->data, (size_t)st->len);
            d[st->len] = 0;
            st->data = d;
            st->cap = st->cap < 0 ? st->cap : 0;
            break;
        }
        case K_BIG:
        case K_BYTES: {
            KBytes* b = (KBytes*)p;
            if (k_bytes_malloced(b) || k_survives_x(b->data, cp->mark)) break;
            unsigned char* d = k_copy_alloc(cp, (size_t)b->len);
            memcpy(d, b->data, (size_t)b->len);
            b->data = d;
            b->cap = 0;
            break;
        }
        /* Copying a list's malloc'd buffer into the arena would drop the
           only pointer to it, and the registration that frees it would find
           an arena buffer in the field. Only its slots need the walk. */
        case K_LIST: {
            KList* l = (KList*)p;
            if (!k_survives_x(l->items, cp->mark) && !k_buf_malloced(k_buf_of(l->items))) {
                long long cap = l->len ? l->len : 1;
                KBuf* nb = k_copy_alloc(cp, sizeof(KBuf) + sizeof(KValue) * (size_t)cap);
                k_buf_set_cap(nb, cap, 0);
                nb->used = l->len;
                memcpy(nb + 1, l->items, sizeof(KValue) * (size_t)l->len);
                l->items = (KValue*)(nb + 1);
            }
            long long start = (l->len >= K_ISV_MIN && !cp->fresh) ? k_isv_clean_get(p, cp->mark) : 0;
            if (start > l->len) start = 0;
            k_repair_walked += (size_t)(l->len - start);
            for (long long i = start; i < l->len; i++) l->items[i] = k_deep_copy(l->items[i], cp);
            break;
        }
        case K_MAP: {
            KMap* mp = (KMap*)p;
            if (k_map_has_gone(mp)) k_map_close_gone(mp);
            if (!k_survives_x(mp->pairs, cp->mark) && !k_buf_malloced(k_buf_of(mp->pairs))) {
                long long cap = 2 * (mp->len ? mp->len : 1);
                KBuf* nb = k_copy_alloc(cp, sizeof(KBuf) + sizeof(KValue) * (size_t)cap);
                k_buf_set_cap(nb, cap, 0);
                nb->used = 2 * mp->len;
                memcpy(nb + 1, mp->pairs, sizeof(KValue) * (size_t)(2 * mp->len));
                int aliased = mp->sorted == mp->pairs;
                mp->pairs = (KValue*)(nb + 1);
                if (mp->sorted && !aliased) k_map_view_free(mp->sorted);
                mp->sorted = NULL;
                mp->sorted_len = 0;
            }
            /* A sorted view is a second copy of the pairs, held outside the
               walk's reach. When the walk moves a key or a value, the view
               still names the old one, and a lookup that searches the view
               reads storage the next stage at this depth writes over. */
            int moved = 0;
            k_repair_walked += 2 * (size_t)mp->len;
            for (long long i = 0; i < 2 * mp->len; i++) {
                KValue nv = k_deep_copy(mp->pairs[i], cp);
                moved |= nv.payload != mp->pairs[i].payload;
                mp->pairs[i] = nv;
            }
            if (moved && mp->sorted && mp->sorted != mp->pairs) {
                k_map_view_free(mp->sorted);
                mp->sorted = NULL;
                mp->sorted_len = 0;
            }
            break;
        }
        case K_REC: {
            KRec* r = (KRec*)p;
            if (!k_survives_x(r->fields, cp->mark)) {
                size_t n = sizeof(KValue) * (size_t)(r->nfields ? r->nfields : 1);
                KValue* nf = k_copy_alloc(cp, n);
                memcpy(nf, r->fields, n);
                r->fields = nf;
            }
            for (long long i = 0; i < r->nfields; i++) r->fields[i] = k_deep_copy(r->fields[i], cp);
            break;
        }
        case K_CLOSURE: {
            KClosure* cl = (KClosure*)p;
            /* A closure over nothing holds no arena pointer, so there is
               nothing here to evacuate and the header must not be written:
               the emitter builds these as link-time constants. */
            if (cl->ncaps == 0) break;
            if (!k_survives_x(cl->env, cp->mark)) {
                size_t n = sizeof(KValue) * (size_t)(cl->ncaps ? cl->ncaps : 1);
                KValue* ne = k_copy_alloc(cp, n);
                memcpy(ne, cl->env, n);
                cl->env = ne;
            }
            for (long long i = 0; i < cl->ncaps; i++)
                ((KValue*)cl->env)[i] = k_deep_copy(((KValue*)cl->env)[i], cp);
            break;
        }
        case K_DESC: {
            KDesc* d = (KDesc*)p;
            d->x = k_deep_copy(d->x, cp);
            d->y = k_deep_copy(d->y, cp);
            break;
        }
        case K_SUB: {
            KSub* sb = (KSub*)p;
            sb->inner = k_deep_copy(sb->inner, cp);
            break;
        }
        default: break;
    }
}

/* The second half of a repair. The rewind has happened, so the arena frontier
   is back at the mark and what a repaired node points at is in the carry
   buffer. Copy it into the arena and raise the mark over it: those bytes are
   reachable from a node that already survives, so they are live by definition,
   and being below the mark is what lets the node be shared at the next carry
   instead of repaired again. */
/* Whether any loop has moved its mark up. */
static int k_loops_raised = 0;

static void k_repaired_settle(KMark* m) {
    if (!k_repaired_n) return;
    KCopy back = { NULL, m, 1, .moves = 1 };
    k_ptrmap_begin(&k_copy_map);
    k_copy_map_live = 0;
    for (long long i = 0; i < k_repaired_n; i++) {
        KValue v = k_repaired[i];
        k_repair_interior(v, (void*)(intptr_t)v.payload, &back);
    }
    k_loops_raised = 1;
    m->ptr = k_arena;
    m->left = k_arena_left;
    m->block = k_blocks;
    for (long long i = 0; i < k_repaired_n; i++) {
        if (k_repaired[i].tag == K_LIST) {
            KList* l = (KList*)(intptr_t)k_repaired[i].payload;
            if (l->len >= K_ISV_MIN) {
                long long start = k_isv_clean_get(l, m);
                if (start > l->len) start = 0;
                long long hit = start;
                while (hit < l->len && l->items[hit].tag != K_THUNK) hit++;
                if (hit > start) k_isv_clean_set(l, m, hit);
            }
        }
    }
    k_repaired_n = 0;
    k_lap_at(k_arena, k_arena_left);
    k_lap_young = NULL;
    m->bytes = k_live_block_bytes;
}

void k_carry_clear(int depth) {
    /* buffers persist across entries at a depth for reuse; only the flag
       and fill levels reset */
    k_carries[depth].used_flag = 0;
    k_carries[depth].from.used = 0;
    k_carries[depth].to.used = 0;
}

/* Closing a beat entry. A non-heap result rewinds as always. A heap result
   keeps the region alive — and if the loop carried, the result may live in
   a carry buffer, so it is copied out into the caller's arena before the
   buffers go idle. */
static int k_memo_top(void) {
    return k_beat_depth < K_BEAT_MAX ? k_beat_depth : K_BEAT_MAX;
}

/* The mark a loop may yet rewind to. */
static KMark* k_loop_mark(int d) {
    return k_carries[d].used_flag ? &k_loops[d].began : &k_beat_stack[d];
}

static int k_memo_outlives(KValue result) {
    if (!k_is_heap(result.tag)) return 1;
    int d = k_memo_top();
    if (d == 0) return 1;
    const void* p = (const void*)(intptr_t)result.payload;
    if (!k_survives(p, k_loop_mark(d - 1))) return 0;
    return (!k_memo_met && !k_loops_raised) || k_survives(p, k_loop_mark(0));
}

/* The answer is at risk, from the innermost beat it lies above. One outside
   the arena is marked as gone at once: its address may later be a block's. A
   pop out of the outermost beat leaves nothing that could take it. */
static void k_memo_note(KThunk* t) {
    const void* p = (const void*)(intptr_t)t->result.payload;
    int d = k_memo_top() - 1;
    if (d < 0) { t->forced = K_MEMO_KEPT; return; }
    t->forced = K_MEMO_AT_RISK;
    k_memo_met = 1;
    if (!k_still_live(p)) { t->at_depth = 0; t->lap = -1; return; }
    while (d > 0 && k_survives(p, &k_beat_stack[d])) d--;
    t->at_depth = (short)d;
    t->lap = k_memo_laps;
    k_reg_any_at(d) |= K_REG_MEMO;
}

static int k_memo_still_there(KThunk* t) {
    for (int d = t->at_depth; d >= 0; d--)
        if (k_memo_lapped[d] > t->lap) return 0;
    return 1;
}

/* Whether a walk of this cell for a rewind to `m` has an answer to follow. An
   at-risk one that a rewind took has none, and neither has one this rewind
   would take: once moved out of the arena no force would read it again. */
static int k_memo_walked(KThunk* t, KMark* m) {
    if (t->forced != K_MEMO_AT_RISK) return t->forced;
    return k_memo_still_there(t)
        && (!m || k_survives((const void*)(intptr_t)t->result.payload, m));
}

/* The answer's half of evacuating a cell, from `was`, what it held. */
static void k_memo_copy(KThunk* t, KValue was, KCopy* cp) {
    if (!k_memo_walked(t, cp->mark)) { t->forced = K_MEMO_NONE; return; }
    t->result = k_deep_copy(was, cp);
    if (t->result.payload != was.payload) k_loop_cell(t);
    if (t->forced == K_MEMO_AT_RISK) k_memo_note(t);
}

/* Whether `p` lies in depth d's carry pair. */
static int k_carry_at_holds(long long d, const void* p) {
    const char* q = (const char*)p;
    KCarryBuf* f = &k_carries[d].from;
    KCarryBuf* t = &k_carries[d].to;
    return (f->data && q >= f->data && q < f->data + f->cap)
        || (t->data && q >= t->data && q < t->data + t->cap);
}

/* A map or list header in a carry buffer is born this beat by the arena's
   reckoning, since the buffer is not arena, so its view or its permanent
   storage registers at this depth. A pop that copies its result out of the
   carry pair leaves every such header dead: the pair is overwritten by the
   next loop at this depth or freed with it. Handing those entries up, as a
   kept region's are, left the parent flushing headers that no longer held
   anything, and the diff port died freeing a pointer into the middle of an
   arena block. They are released here instead, while the headers are still
   intact, and everything else hands up as the migrates below would hand it:
   one pass over each registry, where a release pass followed by the migrate
   cost deepbench 1,040,014 instructions. */
static void k_viewreg_migrate_carried(int d) {
    if (k_viewreg_n[d] == 0) return;
    k_reg_any_at(d) &= ~K_REG_VIEW;
    for (long long i = 0; i < k_viewreg_n[d]; i++) {
        KMap* m = k_viewreg[d][i];
        if (!k_carry_at_holds(d, m)) {
            if (d > 0) k_viewreg_push(d - 1, m);
            continue;
        }
        if (m->sorted) {
            if (m->sorted != m->pairs) k_map_view_free(m->sorted);
            m->sorted = NULL;
            m->sorted_len = 0;
        }
    }
    k_viewreg_n[d] = 0;
}

static void k_permreg_migrate_carried(int d) {
    if (!k_permreg_any || k_permreg_n[d] == 0) return;
    k_reg_any_at(d) &= ~K_REG_PERM;
    for (long long i = 0; i < k_permreg_n[d]; i++) {
        KValue** slot = k_permreg[d][i];
        if (!k_carry_at_holds(d, k_permreg_header(slot))) {
            if (d > 0) k_permreg_push(d - 1, slot);
            continue;
        }
        if (k_permreg_is_str(slot)) { k_permreg_free_str(slot); continue; }
        if (!*slot) continue;
        KBuf* b = k_buf_of(*slot);
        if (!k_buf_malloced(b)) continue;
        k_buf_drop(b);
        *slot = NULL;
    }
    k_permreg_n[d] = 0;
}

/* The lap of a loop that answers with a scalar is about to be rewound whole
   and its tenure and cells freed. A repaired node keeps all of it, and so does
   a container written in the loop when any of it may be what it was given: the
   lap is handed up, as a heap result's is, and the enclosing stage frees it. */
static __attribute__((noinline, cold)) int k_pend_settle_lap(int d) {
    if (k_pend_holds_below(&k_beat_stack[d])) return 0;
    int leaves = k_ten_blocks[d] || (k_reg_any_at(d) & K_REG_CELL);
    if (k_pend_n == k_pend_repairs || k_pend_deepest + leaves <= d) return 1;
    for (long long i = 0; i < k_pend_n; i++) {
        KPend* e = &k_pend[i];
        const void* p = (const void*)(intptr_t)e->v.payload;
        /* one in this loop's tenure goes with it */
        if (e->written && e->settled + leaves > d && k_keeps_place(p, d)
            && !k_ten_at_holds(d, p)) return 0;
    }
    return 1;
}

/* A pop that copies its result out of the carry pair retires the pair. What a
   container written since the last stage took from it is copied out as well.
   When the loop has tenure, so is what any container written in the loop holds
   there: the tenure is handed up, and a node written in it may point into the
   enclosing lap, which a walk that stops at a tenured node would not see. */
static __attribute__((noinline, cold)) void k_pend_leave_pair(int d, KCopy* cp) {
    int leaves = k_ten_blocks[d] != NULL;
    for (long long i = 0; i < k_pend_n; i++) {
        KPend* e = &k_pend[i];
        if (!e->written || e->settled + leaves <= d
            || !k_keeps_place((const void*)(intptr_t)e->v.payload, d)) continue;
        k_pend_walk(e->v, &k_beat_stack[d], cp);
        e->settled = d;
    }
    for (long long i = 0; i < k_pend_n; i++) {
        KPend* e = &k_pend[i];
        if (!e->written) continue;
        const void* p = (const void*)(intptr_t)e->v.payload;
        KPtrSlot* slot = k_ptrmap_at(&k_copy_map, p, &k_copy_map_live);
        if (slot->gen == k_copy_map.gen && slot->key == p) slot->val = &k_pend_kept;
    }
    /* The result has left the pair, so a container still in it is gone. A loop
       opened one deeper would take the pair for one a loop outside is using. */
    long long n = k_pend_n;
    k_pend_restart();
    for (long long i = 0; i < n; i++) {
        KPend e = k_pend[i];
        if (e.written && k_carry_at_holds(d, (const void*)(intptr_t)e.v.payload)) continue;
        k_pend_push(e.v, e.settled, e.written);
    }
}

/* The pop's work, for a pop that has some. Kept out of line so the pop that
   has none -- a heap result with nothing carried, nothing registered and no
   tenure block at its depth, which is 507,678 of runbench's 507,685 -- pays
   its four tests and returns without the six callee-saved pushes the copy
   and the migrates below need. The same split the rewind made. */
static __attribute__((noinline)) KValue k_beat_pop_slow(KValue r, long long d,
                                                        int rewound) {
    KCarry* c = &k_carries[d];
    /* A scalar result rewinds the lap, unless the list of repaired nodes holds
       one below the mark: then the lap is handed up like a heap result's. The
       test lives here rather than in `k_beat_pop`, which every loop exit
       inlines, because a scalar pop always comes here. */
    if (rewound && k_pend_n) rewound = k_pend_settle_lap((int)d);
    if (rewound) {
        k_beat_rewind(&k_beat_stack[d]);
    } else {
        if (c->used_flag) {
            /* The walk has no mark, so it counts every arena node as a
               survivor and stops at one whose interior survives too. That
               is sound while everything the result holds in the carry pair
               sits under a node the walk reaches first. Whatever the loop
               built since its last stage breaks it: a fresh node in the
               arena over a value still in the pair, two levels down, is one
               the walk would stop above, and the next loop entered at this
               depth stages into the same pair and writes over what the
               result still holds. So the walk goes through every node above
               the mark. */
            KMark* m = &k_beat_stack[d];
            KMark* fresh = k_arena == m->ptr && k_blocks == m->block ? NULL : m;
            int written = k_pend_n > k_pend_repairs;
            KCopy cp = { NULL, NULL, 1, 0, 0, fresh, 1 };
            k_ptrmap_begin(&k_copy_map);
            k_copy_map_live = 0;
            k_repaired_n = 0;
            r = k_deep_copy(r, &cp);
            if (written) k_pend_leave_pair((int)d, &cp);
            k_pend_keep_repaired(d);
            k_repaired_n = 0;
            k_chunkreg_migrate((int)d);
            k_viewreg_migrate_carried((int)d);
            k_permreg_migrate_carried((int)d);
            if (k_moved_n) k_moved_own();
        } else {
            k_chunkreg_migrate((int)d);
            k_viewreg_migrate((int)d);
            k_permreg_migrate((int)d);
        }
        k_cellreg_migrate((int)d);
    }
    if (rewound) { k_ten_release(d); k_cellreg_end((int)d); }
    else k_ten_hand_up(d);
    if (__builtin_expect(k_isv_max_d >= (int)d, 0)) k_isv_forget_all_slow();
    c->used_flag = 0;
    return r;
}

KValue k_beat_pop(KValue r) {
    if (k_beat_depth > 0) {
        k_beat_set_depth(k_beat_depth - 1);
        long long d = k_beat_depth;
        if (d < K_BEAT_MAX) {
            int rewound = !k_is_heap(r.tag) && r.tag != K_THUNK;
            /* k_reg_any_at(d) summarises the three registries: every add sets
               its bit and every migrate or flush clears it, and the chunk
               spill count travels with the chunk bit. An empty migrate wrote
               three zeros over zeros. */
            if (!rewound && !k_carries[d].used_flag && !k_reg_any_at(d)
                && !k_ten_blocks[d]) {
                return r;
            }
            return k_beat_pop_slow(r, d, rewound);
        }
    }
    return r;
}

/* What a crashed computation wrote in place it alone held, so nothing reads it
   again, and its slots may name a pair the next loop writes over. */
static void k_pend_forget_written(int d) {
    long long n = k_pend_n;
    if (n == k_pend_repairs) return;
    k_pend_restart();
    for (long long i = 0; i < n; i++) {
        KPend e = k_pend[i];
        if (!e.written || e.settled <= d) k_pend_push(e.v, e.settled, e.written);
    }
}

/* The beats a crash left open, down to `depth`, closed by handing up what
   they hold: the beat a fiber runs under takes it, and its next stage frees
   what nothing reached. A header that sat in a beat's carry pair is freed
   here, because the next loop at that depth writes over it. */
static __attribute__((noinline, cold)) void k_beat_abandon(int depth) {
    k_isv_forget_all();
    while (k_beat_depth > depth) {
        int d = k_beat_depth - 1;
        k_beat_set_depth(d);
        if (d >= K_BEAT_MAX) continue;
        KCarry* c = &k_carries[d];
        k_chunkreg_migrate(d);
        if (c->used_flag == K_CHAIN)
            for (long long i = 0; i < k_loops[d].given_n; i++)
                if (k_loops[d].given[i].how & K_GIVEN_REPAIR) k_pend_push(k_loops[d].given[i].v, d, 0);
        if (c->used_flag) {
            k_viewreg_migrate_carried(d);
            k_permreg_migrate_carried(d);
        } else {
            k_viewreg_migrate(d);
            k_permreg_migrate(d);
        }
        k_cellreg_migrate(d);
        k_ten_hand_up(d);
        c->used_flag = 0;
        k_pend_forget_written(d);
    }
}

/* The cells born since `from` that a dead frame still held. The beat takes
   each with one reference, and one more for every cell that holds it. */
static __attribute__((noinline, cold)) void k_born_abandon(long long from) {
    int d = k_beat_depth - 1;
    if (d < 0 || d >= K_BEAT_MAX) return;
    for (long long i = from; i < k_born_n; i++) {
        KThunk* t = k_born[i];
        if (t->rc <= 0 || t->held) continue;
        t->rc = 1;
        t->held = K_CELL_HELD | K_CELL_LISTED;
        k_cellreg_push(d, t);
    }
    long long w = from;
    for (long long i = from; i < k_born_n; i++) {
        KThunk* t = k_born[i];
        if (t->rc <= 0 || (t->held & K_CELL_COUNTED)) continue;
        t->held |= K_CELL_COUNTED;
        k_born[w++] = t;
        for (int a = 0; a < t->argc; a++) {
            if (t->args[a].tag != K_THUNK) continue;
            KThunk* held = (KThunk*)t->args[a].payload;
            if (held->held & K_CELL_LISTED) held->rc++;
        }
    }
    for (long long i = from; i < w; i++) k_born[i]->held &= ~(K_CELL_LISTED | K_CELL_COUNTED);
}
