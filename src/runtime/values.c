/* What a succeeded effect yields: `none` is absence and nothing else. */
KValue k_done(void) { KValue v; v.tag = K_DONE; v.payload = 0; return v; }

KValue k_ascii_cache[128];
char k_ascii_ready[128];

/* A string's header and its bytes have one lifetime and are made together,
   so they are one allocation: the payload sits immediately after the header
   and `data` points at it. Callers that adopt storage they did not make —
   the zero-copy finish, a deep copy that shares — assign `data` themselves
   and are unaffected. */
static inline __attribute__((always_inline)) KStr* k_str_alloc(long long len) {
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0))
        k_stat_sh_str += (long long)((sizeof(KStr) + (size_t)len + 1 + 15) & ~(size_t)15);
    if (len > 2147483647LL) k_die("string too long");
    KStr* s = k_alloc(sizeof(KStr) + (size_t)len + 1);
    s->len = (int)len;
    s->data = (char*)(s + 1);
    s->cap = 0;
    return s;
}

/* An int interpolated on its own, `"{i}"`, is the common case: the run
   program makes 200,000 of them. Through k_render it went into a stack buffer
   by way of the switch every value takes, and k_str_n then copied the digits
   into a fresh string, about 109 instructions an int. The length is known
   before the first digit, so the string is allocated at that length and the
   digits are written into it where they will stay. */
KValue k_str_n(const char* data, long long len);
static KValue k_big_render(KValue x);
/* Everything but an int, kept out of line: with it inline the int path paid
   six register saves on every call for paths it never takes. */
static __attribute__((noinline)) KValue k_render_value_rest(KValue v) {
    if (v.tag == K_BIG) return k_big_render(v);
    return k_render(v, 0);
}

KValue k_b_render_value(KValue v) {
    if (v.tag == K_INT) {
        long long x = v.payload;
        /* One digit is a one-byte string, which k_str_n answers from the
           ascii cache without allocating; so does this. */
        if ((unsigned long long)x < 10) {
            char c = (char)('0' + x);
            return k_str_n(&c, 1);
        }
        uint64_t u = x < 0 ? (uint64_t)(-(x + 1)) + 1 : (uint64_t)x;
        long long n = (long long)ryu_declen(u) + (x < 0);
        KStr* s = k_str_alloc(n);
        if (x < 0) s->data[0] = '-';
        k_digits_into(s->data + n, u);
        s->data[n] = 0;
        KValue out; out.tag = K_STR; out.payload = k_ptr(s); return out;
    }
    return k_render_value_rest(v);
}

/* A slice of a long string shares the string's bytes: a header whose `data`
   points into the parent. Copying costs the bytes twice while both are live,
   and the parent is usually dying as its slice is made -- the index phase of
   the run program slices 1,380,000 bytes out of a 1,572,864-byte string that
   nothing reads again, and the copy was the top of the program's peak. A
   parent with room (`cap > 0`) is a builder, whose storage moves and is
   freed as it grows, so it is copied as before; any other string's bytes
   live exactly as long as the string does, and a holder of the view holds
   them for that long too. Evacuation copies a view's own bytes and nothing
   around them.

   The view does not end in a terminator, since the byte after it is its
   parent's. Nothing in the runtime reads one except what hands a string to
   the C library, which goes through `k_cstr`, and the copies, which write
   their own. Short slices keep the copy: below this length the header and
   the bytes fit the same sixteen-byte rounding the view's header alone
   takes, and a copy has no parent to hold. */
#define K_STR_VIEW_MIN 64
static KValue k_str_view(KStr* parent, long long at, long long len, long long chars) {
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0))
        k_stat_sh_str += (long long)sizeof(KStr);
    KStr* s = k_alloc(sizeof(KStr));
    s->len = (int)len;
    s->data = parent->data + at;
    s->cap = chars < 2147483647LL ? (int)(-chars - 1) : 0;
    KValue v; v.tag = K_STR; v.payload = k_ptr(s); return v;
}

/* A string as the C library wants it, ending in a zero byte. Every string
   the runtime makes carries one except a view, whose next byte belongs to
   its parent; that one is copied. */
static char* k_cstr(KStr* s) {
    if (s->data[s->len] == 0) return s->data;
    char* c = k_alloc((size_t)s->len + 1);
    memcpy(c, s->data, (size_t)s->len);
    c[s->len] = 0;
    return c;
}

/* A string literal evaluates to the same value every time, so it is built
   once, in permanent storage, and the slot hands it back thereafter. The
   emitter passes one slot per interned literal; the ascii cache below is
   this same idea for the single-character strings every program shares. */
KValue k_str_lit(const char* data, long long len, KValue* slot) {
    if (slot->tag != K_STR) {
        KStr* s = k_alloc_const(sizeof(KStr) + (size_t)len + 1);
        s->len = (int)len;
        s->data = (char*)(s + 1);
        s->cap = 0;
        memcpy(s->data, data, (size_t)len);
        s->data[len] = 0;
        slot->tag = K_STR;
        slot->payload = k_ptr(s);
    }
    return *slot;
}

/* Inlined at every call site, which is a trade the objective priced rather
   than a free win. It is 1,305,302 calls on jsonbench alone, 46 instructions
   apiece, and most of a short string's cost is the call rather than the arena
   bump and the memcpy inside it. Inlining it makes ten work rows fall and one
   rise — readbench by 1.886% — and grows every program's `.text` by 400 to
   4,368 bytes. Opening the door at only the hot caller instead keeps readbench
   still and every `.text` row still, and scores 73.79 against this shape's
   73.82. The sum is the objective and the terms are diagnostics, so this is
   the shape that ships; the narrow one is recorded in the log beside it. */
__attribute__((always_inline))
/* The ascii cache's first fill of a slot, out of line and preserve_most so
   the hit path in k_str_n carries no frame into its callers. k_str_n is
   inlined everywhere the runtime uses it, and with the fill in its body two
   of those callers stopped inlining it. */
static __attribute__((noinline, cold, preserve_most)) KValue k_ascii_fill(unsigned char b) {
    KStr* s = k_alloc_const(sizeof(KStr) + 2);
    s->len = 1;
    s->cap = 0;
    s->data = (char*)(s + 1);
    s->data[0] = (char)b;
    s->data[1] = 0;
    KValue v; v.tag = K_STR; v.payload = k_ptr(s);
    k_ascii_cache[b] = v;
    k_ascii_ready[b] = 1;
    return v;
}

/* always_inline: with the fill outlined the inliner declined this at two
   sites (k_b_slice and k_b_utf8_slice_raw) and 205,098 calls a run paid
   twenty-three instructions each. Nothing emitted calls it; the symbol is
   declared to the IR and never used. */
__attribute__((always_inline)) KValue k_str_n(const char* data, long long len) {
    if (len == 1) {
        unsigned char b = (unsigned char)data[0];
        if (b < 128 && b != 0) {
            if (!k_ascii_ready[b]) return k_ascii_fill(b);
            return k_ascii_cache[b];
        }
    }
    KStr* s = k_str_alloc(len);
    k_copy_short(s->data, data, len);
    s->data[len] = 0;
    KValue v; v.tag = K_STR; v.payload = k_ptr(s); return v;
}

static KValue k_str(const char* data) { return k_str_n(data, (long long)strlen(data)); }

/* Zero-field marker types (null, enum tags) have exactly one inhabitant, so
   every instance is interchangeable — intern one per type id instead of
   allocating. json's 2000+ nulls in a document collapse to a single record. */
#define K_MARKER_CACHE 256
static KValue k_marker_cache[K_MARKER_CACHE];
static char k_marker_ready[K_MARKER_CACHE];

/* Building a record from one that is finished writes into its storage rather
   than asking for more. `point (p.x + 1) p.y` reads every field it needs
   before the constructor runs, so by then `p` is done with, and the analysis
   is what says nobody else holds it. The width test is this side's guard: a
   record of a different shape, or the shared zero-field marker, falls through
   to a fresh allocation. */
KValue k_rec(long long type_id, long long n, KValue* args);

/* Inside a beat loop a record is reused only where the arena has put it since
   the loop's mark. A record below the mark survives every rewind, so writing
   a fresh field into it makes the next stage repair it: the field's storage
   is copied under the mark and the mark is raised over it. The next pass
   writes a newer field, and the copy is dead under the mark until the loop
   ends -- a loop interpolating a 1 MiB string into its reused state held
   420 MB at 400 passes. Outside the mark the record is built fresh, which is
   one allocation a stage rather than a megabyte a pass. */
static inline int k_reuse_above_mark(const KRec* r) {
    if (k_beat_depth <= 0 || k_beat_depth > K_BEAT_MAX) return 1;
    const KMark* m = &k_beat_stack[k_beat_depth - 1];
    if (m->block != k_blocks) return 0;
    const char* p = (const char*)r;
    return p >= m->ptr && p < k_arena;
}

KValue k_rec_reuse(long long type_id, long long n, KValue* args, KValue victim) {
    if (n > 0 && victim.tag == K_REC) {
        KRec* r = k_as_rec(victim);
        if (r->nfields == n && k_reuse_above_mark(r)) {
            for (long long i = 0; i < n; i++) r->fields[i] = args[i];
            r->type_id = type_id;
            return victim;
        }
    }
    return k_rec(type_id, n, args);
}

KValue k_rec(long long type_id, long long n, KValue* args) {
    if (n == 0 && type_id >= 0 && type_id < K_MARKER_CACHE) {
        if (!k_marker_ready[type_id]) {
            KRec* r = k_alloc_const(sizeof(KRec));
            r->type_id = type_id;
            r->nfields = 0;
            r->fields = NULL;
            KValue v; v.tag = K_REC; v.payload = k_ptr(r);
            k_marker_cache[type_id] = v;
            k_marker_ready[type_id] = 1;
        }
        return k_marker_cache[type_id];
    }
    /* A record's field count is fixed at construction and `set` writes
       through the existing slots, so the fields live immediately after the
       header rather than in a second allocation. The deep copier builds its
       own storage and assigns `fields` itself, which stays correct. */
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0))
        k_stat_sh_rec += (long long)((sizeof(KRec) + sizeof(KValue) * (size_t)n + 15) & ~(size_t)15);
    KRec* r = k_alloc(sizeof(KRec) + sizeof(KValue) * (size_t)n);
    r->type_id = type_id;
    r->nfields = n;
    r->fields = (KValue*)(r + 1);
    /* A record has two or three fields far more often than it has many, and
       a call into glibc's memcpy costs twelve instructions before it moves a
       byte. Copying the common counts as whole KValues is four instructions a
       field and no call; anything longer keeps the call, where the vector path
       earns its entry. Measured: 3,344,400 of these a run in encodebench. */
    if (n <= 4) {
        KValue* dst = r->fields;
        for (long long i = 0; i < n; i++) dst[i] = args[i];
    } else {
        memcpy(r->fields, args, sizeof(KValue) * n);
    }
    KValue v; v.tag = K_REC; v.payload = k_ptr(r); return v;
}

static KValue k_sub_base(KValue v);

/* A pattern naming a type takes a subtype of it, so the check and the field
   read that follows both see through the wrapper — the same rule the oracle
   follows, and the reason a getter reads a subtype at all. */
KValue k_field(KValue v, long long i) {
    if (v.tag == K_SUB) v = k_sub_base(v);
    return k_as_rec(v)->fields[i];
}

/* The by-value record convention packs a two-field record into three
   words: field 1's tag in the low byte of the first with field 0's tag
   above it, field 1's payload in the second, field 0's payload in the
   third. Field 0 is an int, a word or a bignum's pointer, and either fits.
   These are the only conversions between the two shapes.

   A group may answer something beside the record, as a decoder's steps answer
   a `parsed` or the `parse_failure` that stopped them. K_ASIDE in the first
   word says the words are not the record, and what is under it is the other
   value's own tag. No packed word reaches the bit, a tag being less than 256.
   The emitter's ASIDE is the same bit. */
#define K_ASIDE (1LL << 16)

KValue k_parsed_box(long long type_id, long long w0, long long w1, long long w2) {
    KValue words; words.tag = w0 & ~K_ASIDE; words.payload = w1;
    if (w0 & K_ASIDE) return words;
    KValue fields[2];
    fields[0].tag = (unsigned long long)w0 >> 8; fields[0].payload = w2;
    fields[1].tag = w0 & 255; fields[1].payload = w1;
    return k_rec(type_id, 2, fields);
}
/* The first two words of a boxed record's packing; k_parsed_int is the
   third. */
KValue k_parsed_words(KValue v) {
    KValue f0 = k_field(v, 0), f1 = k_field(v, 1);
    KValue out;
    out.tag = (long long)((unsigned long long)f0.tag << 8) | f1.tag;
    out.payload = f1.payload;
    return out;
}
long long k_parsed_int(KValue v) {
    return k_field(v, 0).payload;
}
/* The same three for a record whose int is its second field and whose value
   is its first. The words are laid out as above, so only the field each is
   read from and built into differs. */
KValue k_parsed_box_back(long long type_id, long long w0, long long w1, long long w2) {
    KValue words; words.tag = w0 & ~K_ASIDE; words.payload = w1;
    if (w0 & K_ASIDE) return words;
    KValue fields[2];
    fields[0].tag = w0 & 255; fields[0].payload = w1;
    fields[1].tag = (unsigned long long)w0 >> 8; fields[1].payload = w2;
    return k_rec(type_id, 2, fields);
}
KValue k_parsed_words_back(KValue v) {
    KValue f0 = k_field(v, 0), f1 = k_field(v, 1);
    KValue out;
    out.tag = (long long)((unsigned long long)f1.tag << 8) | f0.tag;
    out.payload = f0.payload;
    return out;
}
long long k_parsed_int_back(KValue v) {
    return k_field(v, 1).payload;
}
/* The words of a value that may be a built record of `type_id` and may be
   anything else. A cell is forced, since what it holds decides which. */
static int k_is_the_record(long long type_id, KValue v) {
    return v.tag == K_REC && k_as_rec(v)->type_id == type_id;
}
KValue k_aside_words(long long type_id, long long back, KValue v) {
    if (v.tag == K_THUNK) v = k_force(v);
    if (k_is_the_record(type_id, v)) return back ? k_parsed_words_back(v) : k_parsed_words(v);
    v.tag |= K_ASIDE;
    return v;
}
long long k_aside_int(long long type_id, long long back, KValue v) {
    if (v.tag == K_THUNK) v = k_force(v);
    return k_is_the_record(type_id, v) ? k_field(v, back ? 1 : 0).payload : 0;
}

/* pattern checks: nonzero on match */
long long k_check_tag(KValue v, long long tag) { return v.tag == tag; }
/* `int` is two tags, a word and a bignum, and an annotation accepts either. */
long long k_check_int_type(KValue v) { return K_IS_INT(v); }
/* A pattern's literal past a word: only a bignum can equal it, and the digits
   are read and compared whole. */
long long k_check_big_lit(KValue v, const char* s, long long len) {
    return v.tag == K_BIG && k_int_cmp(v, k_int_of_digits(s, len)) == 0;
}
/* `some` is a value that is not none. */
long long k_check_some(KValue v) { return v.tag != K_NONE; }
long long k_check_int(KValue v, long long n) { return v.tag == K_INT && v.payload == n; }
long long k_check_rec(KValue v, long long type_id, long long nfields) {
    /* A pattern naming a type takes a subtype of it, so the walk looks for
       the named type at each level before reaching the base: one naming the
       wrapper matches the wrapper, one naming what it wraps matches through
       it. The fields bound are the base record's either way, so the arity
       is checked there. */
    while (v.tag == K_SUB) {
        KSub* w = (KSub*)(intptr_t)v.payload;
        if (w->type_id == type_id) {
            KValue base = k_sub_base(v);
            return base.tag == K_REC && k_as_rec(base)->nfields == nfields;
        }
        v = w->inner;
    }
    return v.tag == K_REC && k_as_rec(v)->type_id == type_id
        && k_as_rec(v)->nfields == nfields;
}
long long k_check_bool(KValue v) { return v.tag == K_TRUE || v.tag == K_FALSE; }

/* One allocation for a whole template: sums the piece lengths, copies
   once. The profile showed chained k_concat
   quadratic-copying hot on the encode path. An array, not varargs —
   16-byte structs through va_arg differ between the arm64 and x86_64
   ABIs when the caller is emitted IR. */
KValue k_concat_arr(long long n, const KValue* parts);

KValue k_sub_base(KValue v);

static __attribute__((noinline, cold, preserve_most)) void k_permreg_add(const void* header, KValue** slot);

/* Makes `out` a builder holding the text of `src`, which may be `out` itself. */
static void k_str_give_room(KStr* out, const KStr* src) {
    long long chars = k_str_chars((KStr*)src);
    long long cap = (long long)src->len * 2 + 32;
    char* base = malloc((size_t)(K_STR_HEAD + cap + 1));
    if (!base) { fputs("out of memory\n", stderr); exit(1); }
    char* room = base + K_STR_HEAD;
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) {
        if (K_COUNTING) k_stat_allocs++;
        k_stat_alloc_bytes += cap + 1;
        if (K_COUNTING) k_stat_bytes_malloc++;
        /* held storage, as a byte builder's buffer is (#2532) */
        k_stat_held_live += K_STR_HEAD + cap + 1;
        if (k_stat_held_live > k_stat_held_peak) k_stat_held_peak = k_stat_held_live;
    }
    memcpy(room, src->data, (size_t)src->len);
    room[src->len] = 0;
    out->len = src->len;
    out->data = room;
    out->cap = (int)cap;
    k_str_count(out) = chars;
    k_permreg_add(out, (KValue**)((uintptr_t)out | K_PERM_STR));
}

/* The seed of a string builder, made where `text/bytes ""` is made: its own
   header, outside the loop that will grow it, with malloc'd storage the
   arena's rewinds cannot reach. Every later join writes into this same header,
   which is what lets the fold-state shelf carry it across a beat by identity
   instead of copying it. */

/* A seed that is not a string stays what it is. `"{p}!"` renders whatever `p`
   holds, so the group is a builder whatever its callers hand in, and a seed of
   `id 13` is legal; answered unjoined by a base arm, it has to come back as
   `id 13`. The first join finds no room in what it renders and makes the
   builder there, in `k_concat_arr_mut`. A subtype of string builds from the
   string it wraps. */
KValue k_b_str_builder(KValue sv) {
    KValue wrapped = sv.tag == K_SUB ? k_sub_base(sv) : sv;
    if (wrapped.tag != K_STR) return sv;
    KStr* out = k_alloc(sizeof(KStr));
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) k_stat_sh_str += (long long)sizeof(KStr);
    k_str_give_room(out, k_as_str(wrapped));
    KValue v; v.tag = K_STR; v.payload = k_ptr(out);
    return v;
}

/* A record on its way into a loop that joins onto the string in its field `at`.
   The string gets its room here, below the loop's mark, for the reason a
   parameter's does: a builder the lap makes is copied out of the lap whole, and
   loses its room (#2676). The record is written fresh, because the caller's may
   be a constant. A string that has room already came from an enclosing loop's
   entry, and nothing else holds it. */
KValue k_room_in_field(KValue v, long long type_id, long long at) {
    if (v.tag != K_REC || k_as_rec(v)->type_id != type_id) return v;
    KRec* r = k_as_rec(v);
    if (at >= r->nfields || r->fields[at].tag != K_STR || k_as_str(r->fields[at])->cap > 0) return v;
    KValue fresh = k_rec(type_id, r->nfields, r->fields);
    k_as_rec(fresh)->fields[at] = k_b_str_builder(r->fields[at]);
    return fresh;
}

/* Joining into a builder. Once the builder exists every join writes into the
   header it was given, because the shelf carries that header across a rewind.
   The first join may find a seed with no room: a fold's literal, a value that
   was not a string, or a string bound lazily. It makes the builder there. */
KValue k_concat_arr_mut(long long n, const KValue* parts) {
    if (n == 0) return k_concat_arr(n, parts);
    KStr* acc = k_as_str(parts[0]);
    /* A fold's folder joins onto the accumulator the fold hands it, and the
       seed arrives as whatever the caller wrote, usually a literal. The first
       join makes the builder; every later one finds it. */
    if (acc->cap <= 0) {
        KValue built = k_b_str_builder(parts[0]);
        KValue* writable = (KValue*)parts;
        writable[0] = built;
        acc = k_as_str(built);
    }
    long long extra = 0;
    for (long long i = 1; i < n; i++) extra += k_as_str(parts[i])->len;
    long long want = (long long)acc->len + extra;
    if (want > 2147483647LL) k_die("string too long");
    if (want > acc->cap) {
        long long cap = want * 2 + 32;
        if (cap > 2147483647LL) cap = 2147483647LL;
        char* base = malloc((size_t)(K_STR_HEAD + cap + 1));
        if (!base) { fputs("out of memory\n", stderr); exit(1); }
        char* room = base + K_STR_HEAD;
        if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) {
            if (K_COUNTING) k_stat_allocs++;
            k_stat_alloc_bytes += cap + 1;
            if (K_COUNTING) k_stat_bytes_malloc++;
            k_stat_held_live += cap - (long long)acc->cap;
            if (k_stat_held_live > k_stat_held_peak) k_stat_held_peak = k_stat_held_live;
        }
        memcpy(room, acc->data, (size_t)acc->len);
        long long carried = k_str_count(acc);
        if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) k_stat_bytes_freed++;
        free(acc->data - K_STR_HEAD);
        acc->data = room;
        acc->cap = (int)cap;
        k_str_count(acc) = carried;
    }
    long long at = acc->len;
    long long chars = k_str_count(acc);
    for (long long i = 1; i < n; i++) {
        KStr* ps = k_as_str(parts[i]);
        memcpy(acc->data + at, ps->data, (size_t)ps->len);
        /* Each part counts its own characters once and remembers; the sum is
           the whole, because a part is a string and a string is whole
           characters. Nothing walks what is already in the builder. A part may
           be the builder itself, so its header keeps the length and the count
           it came with until every part is read. */
        chars += k_str_chars(ps);
        at += ps->len;
    }
    k_str_count(acc) = chars;
    acc->data[want] = 0;
    acc->len = (int)want;
    return parts[0];
}

/* Joining onto a string that a map holds alone and is about to get back. The
   map keeps the header between laps, so the string is given room in it. The
   room goes when the arena under the header does, so the header has to be in
   the arena: a literal's is every reader's, and a carry buffer's is written
   over with the buffer. */
KValue k_concat_arr_kept(long long n, const KValue* parts) {
    KStr* acc = k_as_str(parts[0]);
    if (acc->cap > 0) return k_concat_arr_mut(n, parts);
    if (!k_survives(acc, NULL)) return k_concat_arr(n, parts);
    k_str_give_room(acc, acc);
    return k_concat_arr_mut(n, parts);
}

KValue k_concat_arr(long long n, const KValue* parts) {
    long long total = 0;
    for (long long i = 0; i < n; i++) {
        KValue p = parts[i];
        total += k_as_str(p)->len;
    }
    KStr* s = k_str_alloc(total);
    long long at = 0;
    for (long long i = 0; i < n; i++) {
        KStr* ps = k_as_str(parts[i]);
        memcpy(s->data + at, ps->data, ps->len);
        at += ps->len;
    }
    s->data[total] = 0;
    KValue v; v.tag = K_STR; v.payload = k_ptr(s);
    return v;
}

/* `"{x}"`, a template of one piece. Rendering a string answers the string, and
   whoever receives a template takes it for one of its own: the analysis may
   hand it to a loop that joins onto it. A builder has room for that join, so
   the piece is copied when it is one (#2673). A string with no room is copied
   by the first join itself. */
static __attribute__((noinline, cold, preserve_most)) KValue k_piece_copy(KValue piece) {
    return k_concat_arr(1, &piece);
}
KValue k_own_piece(KValue piece) {
    if (__builtin_expect(k_as_str(piece)->cap > 0, 0)) return k_piece_copy(piece);
    return piece;
}

/* The same, in a program where a map's string is given room where it stands.
   The piece's header may be one a map will hold, so the template's answer gets
   a header of its own. The text is shared: giving room leaves it as it was. */
KValue k_piece_apart(KValue piece) {
    KStr* s = k_as_str(piece);
    if (s->cap > 0) return k_piece_copy(piece);
    KStr* own = k_alloc(sizeof(KStr));
    if (__builtin_expect(K_COUNTING && k_stats_on > 0, 0)) k_stat_sh_str += (long long)sizeof(KStr);
    *own = *s;
    KValue v; v.tag = K_STR; v.payload = k_ptr(own); return v;
}

KValue k_concat(KValue a, KValue b) {
    KStr* sa = k_as_str(a);
    KStr* sb = k_as_str(b);
    KStr* s = k_str_alloc(sa->len + sb->len);
    memmove(s->data, sa->data, sa->len);
    memmove(s->data + sa->len, sb->data, sb->len);
    s->data[s->len] = 0;
    KValue v; v.tag = K_STR; v.payload = k_ptr(s); return v;
}

extern const char* k_type_name(long long type_id);
/* the spelling a rendered record prints; k_type_name is the identity */
extern const char* k_type_shown(long long type_id);
static const char* k_lazy_hint(KValue v);
extern long long k_type_field_count(long long type_id);
extern const char* k_type_field_name(long long type_id, long long i);
KValue k_render(KValue v, long long quote);

static KValue k_render_whole(KValue v);

/* What a runtime diagnostic shows of the value it names. */
static __attribute__((cold, noinline)) KValue k_shown(KValue v, long long quote) {
    if (v.tag == K_THUNK) v = k_force(v);
    if (v.tag == K_SUB) v = k_sub_base(v);
    return k_render(v, quote);
}

/* keyed reads: `{ author: writer title } = post` — fields resolve by name
   against the record's declared type */
KValue k_keyed_check(KValue v, long long entries) {
    if (v.tag != K_REC) {
        KValue r = k_shown(v, 1);
        k_crash("cannot read fields of %s; keyed reads take a record", k_cstr(k_as_str(r)));
    }
    if (entries >= k_as_rec(v)->nfields)
        k_die("a keyed read omits at least one field; reading every field is the positional form");
    return v;
}

/* The POSITIONAL destructuring bind — `point a b = v` — where `v` is not a
   `point`. Its keyed sibling above has always rendered the value; this form
   said `cannot destructure value as ...` and named neither the value nor what
   to do instead, so the two engines printed different sentences for the same
   program until 2026-08-27.

   The interpreter's wording is the one kept, because both halves native was
   missing are worth having: `7` is a value the reader's own program produced,
   unlike the socket handles in kanso#1094 that kanso hands out, and the clause
   after the semicolon is the only place the language says why a bind cannot
   simply fail over to another arm. */
__attribute__((noreturn, noinline)) void k_die_destructure(KValue v, const char* ty) {
    /* QUOTED, matching `render(self, &value, true)` at eval.rs:1283. Unquoted
       agrees for an int, a float and a list and diverges on a string — which a
       fixture holding one int would never have shown. */
    KValue shown = k_shown(v, 1);
    k_crash("cannot destructure %s as `%s`; bindings are irrefutable, "
            "so handle other types by dispatch first", k_cstr(k_as_str(shown)), ty);
}

/* `.` field access: a non-record dies loudly. */
// A getter group that matched nothing. The reader wrote `x.name`, so the
// failure is a field error in their words, not a dispatch error in ours.
void k_no_field(KValue v, const char* name) {
    if (v.tag != K_REC) {
        KValue shown = k_shown(v, 1);
        k_crash("`.` reads a field of a record, not %s", k_cstr(k_as_str(shown)));
    }
    KRec* r = k_as_rec(v);
    k_crash("`%s` has no field `%s`", k_type_name(r->type_id), name);
}

__attribute__((noreturn, noinline)) static void k_die_got(const char* msg, KValue v) {
    KValue shown = k_shown(v, 0);
    k_crash("%s, got %s", msg, k_cstr(k_as_str(shown)));
}

__attribute__((noreturn, noinline)) static void k_die_value(const char* msg, KValue v) {
    KValue shown = k_shown(v, 1);
    k_crash("%s, not %s", msg, k_cstr(k_as_str(shown)));
}

KValue k_b_field(KValue v, const char* name) {
    /* a getter is a constructor pattern, so it reads through a subtype for
       the same reason one matches */
    if (v.tag == K_SUB) v = k_sub_base(v);
    if (v.tag != K_REC) {
        KValue shown = k_shown(v, 1);
        k_crash("`.` reads a field of a record, not %s", k_cstr(k_as_str(shown)));
    }
    KRec* r = k_as_rec(v);
    for (long long i = 0; i < r->nfields; i++) {
        if (!strcmp(k_type_field_name(r->type_id, i), name)) return r->fields[i];
    }
    k_crash("`%s` has no field `%s`", k_type_name(r->type_id), name);
    KValue none; none.tag = K_NONE; none.payload = 0; return none;
}


/* A getter group matched nothing and the value is a cell. Reading a field
   DEMANDS the record, so this forces and reads rather than refusing — and
   unlike rendering it cannot recur, because the force answers a record and the
   read hands back whatever the field holds, forced or not. Native defers where
   the oracle does not, and without this the two disagree on the ordinary
   conditional accumulator.

   It can only turn an error into a value or into a different error: the path
   is reached when nothing matched, so today it exits. A forced value that a
   user-defined arm would have matched is read structurally instead, which is
   still better than stopping. */
KValue k_field_forced(KValue v, const char* name) {
    return k_b_field(k_force(v), name);
}

KValue k_keyed_field(KValue v, const char* name) {
    KRec* r = k_as_rec(v);
    long long n = k_type_field_count(r->type_id);
    for (long long i = 0; i < n; i++)
        if (!strcmp(k_type_field_name(r->type_id, i), name)) return r->fields[i];
    k_crash("`%s` has no field `%s`", k_type_name(r->type_id), name);
}

