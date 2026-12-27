//! The set of kinds a value may be, one bit apiece, and the width bits of an
//! int.

/// Propagable type sets as tag bitsets — the single monotone inference
/// fixpoint (the story is told in about.html part 03), coarse to start:
/// one bit per runtime tag, and one for each outcome (`outcomes`).
pub type Set = u128;

/// A machine-word int, with nothing said about its size. `INT` is this with
/// every width bit, which is what an int with no bound is.
pub const WORD: Set = 1 << 0;
/// The width bits (kanso#2304). Each says that a word int in the set may lie
/// outside `[0, 2^k)`; a set without one proves every word int in it is
/// below `2^k` and not negative. The bits say what MAY be, like every other
/// bit here, so the join stays a union: an int bounded on one path and not
/// on another is not bounded. A mask makes a bound, `x & 4294967295` is
/// below 2^32, and a sum of two bounded ints is bounded by the next bucket
/// up, so it cannot overflow and never becomes a bignum.
pub const PAST32: Set = 1 << 18;
pub const PAST40: Set = 1 << 19;
pub const PAST48: Set = 1 << 20;
pub const PAST56: Set = 1 << 21;
pub const PAST62: Set = 1 << 22;
pub const WIDTHS: Set = PAST32 | PAST40 | PAST48 | PAST56 | PAST62;
pub const INT: Set = WORD | WIDTHS;
pub const FLOAT: Set = 1 << 1;
pub const TRUE: Set = 1 << 2;
pub const FALSE: Set = 1 << 3;
pub const NONE: Set = 1 << 4;
/// What an effect of the system's hands over when the system would not do it:
/// the bare reason, which a shipped arm names (#2570). Only `std/` sees one.
pub const REFUSED: Set = 1 << 5;
pub const STR: Set = 1 << 6;
pub const REC: Set = 1 << 7;
pub const DESC: Set = 1 << 8;
pub const LIST: Set = 1 << 9;
pub const MAP: Set = 1 << 10;
pub const FN: Set = 1 << 11;
pub const BYTES: Set = 1 << 12;
/// Lazy v1: the value may be an unforced thunk; force sites are emitted
/// only where this bit is present, so strict code pays nothing.
pub const THUNK: Set = 1 << 13;
/// A succeeded effect's yield: the one value that means "finished" and
/// nothing else, so an absence never stands in for a success.
pub const DONE: Set = 1 << 14;
/// An int past a machine word: a bignum, which lives in the arena. `INT` is
/// the word, so a set that is exactly `INT` still proves an inline payload,
/// and the type `int` is the two together. Ruled 2026-10-07.
pub const BIG: Set = 1 << 16;
/// Every int, of either kind: what an `int` annotation admits.
pub const ANY_INT: Set = INT | BIG;
/// Beside `NONE`, where the none is known to have come from somewhere: a read
/// nothing bounds, a conversion that can miss, an unset variable. `NONE`
/// alone may only mean that inference does not know, since `TOP` holds it, so
/// the checker refuses a none on this bit. It is never set without `NONE`,
/// so no test for a pure set changes, and it is taken out of everything
/// `infer` hands back.
pub(super) const MISS: Set = 1 << 23;
/// A none that is known to arrive.
pub(super) const MISSING: Set = NONE | MISS;
/// Beside `STR | REC`, where the value may be what a zero divisor answers.
/// It is set at a division whose divisor nothing proves to be other than
/// zero, travels as `MISS` does, and is taken out in the same places.
pub(super) const ZERO: Set = 1 << 24;
/// Beside `DESC`, where the value is known to be an effect. `DESC` alone may
/// only mean that inference does not know, since `TOP` holds it. An outcome
/// beside this bit is what the effect hands over and has not arrived; one
/// beside `DESC` alone is a value of the call, such as a miss named beside
/// what a map held (#2597). It is taken out of everything `infer` hands back.
pub const RUN: Set = 1 << 15;
/// An effect that is known to be one.
pub(super) const EFFECT: Set = DESC | RUN;
/// The two bits that say an outcome is known to arrive.
pub(super) const KNOWN: Set = MISS | ZERO;
/// One bit for each type some declaration answers beside another kind of
/// value (`outcomes`), carried in place of `REC` by what its constructor
/// builds. `REC` alone is a record of some other type, or of one inference
/// does not know, so an arm that names an outcome takes that outcome's bit
/// and leaves `REC`. They are folded back into `REC` in everything `infer`
/// hands back.
pub const NAMED_FROM: u32 = 25;
pub const NAMED: Set = !0 << NAMED_FROM;
/// Any record.
pub(super) const RECS: Set = REC | NAMED;
pub const TOP: Set = ((1 << 15) - 1) | BIG | WIDTHS;
pub const BOOL: Set = TRUE | FALSE;

/// A parameter's, a return's or a field's set with another arrival joined
/// in, widened in the usual sense: a bound that would climb is given up at
/// once. A word arriving with a bound above 2^32 is a sum, since a mask and a
/// literal arrive below it, and a sum reaching a parameter is a counter fed
/// by `n + 1`; before the width bits it read as an int or a bignum in its
/// first round, and it does again. A word that grows wider than what is held
/// is unbounded at once. Without the jumps a counter climbed one bucket a
/// round, and the module sample's fixpoint took ten rounds where it took
/// four. A bound survives where every arrival agrees, which is what a mask
/// gives.
pub fn joined(old: Set, new: Set) -> Set {
    let climbing = new & WORD != 0 && new & PAST32 != 0 && new & PAST62 == 0;
    let wider = old & WORD != 0 && new & WIDTHS & !old != 0;
    match (climbing, wider) {
        (true, _) => old | new | WIDTHS | BIG,
        (false, true) => old | new | WIDTHS,
        (false, false) => old | new,
    }
}

/// Whether `s` is exactly a word int, of whatever width: an inline payload
/// with nothing else beside it.
pub fn word(s: Set) -> bool {
    s & !WIDTHS == WORD
}

/// The width bits of the ints in `s`. Only a word int carries a bound: a
/// bignum has none, and neither has anything else an operator may be handed,
/// such as a subtype of int, so a set holding more than words is
/// unbounded.
pub fn widths(s: Set) -> Set {
    match s & !(WORD | WIDTHS) {
        0 => s & WIDTHS,
        _ => WIDTHS,
    }
}

/// The width bits of an int literal.
pub fn literal_widths(n: i64) -> Set {
    [(32, PAST32), (40, PAST40), (48, PAST48), (56, PAST56), (62, PAST62)]
        .iter()
        .filter(|&&(k, _)| n < 0 || n >= 1i64 << k)
        .fold(0, |out, &(_, bit)| out | bit)
}

/// What a bitwise operator answers on two operands, as width bits. An `&`
/// is no wider than its narrower side, since a non-negative operand bounds
/// it whatever the other holds; `|` and `^` are no wider than the wider.
pub fn bitwise_widths(op: &str, a: Set, b: Set) -> Set {
    match op {
        "&" => widths(a) & widths(b),
        _ => widths(a) | widths(b),
    }
}

/// The width bits of `a + b` when both are word ints below 2^62, so the sum
/// cannot leave the word. The bits are closed downward, since an int past
/// 2^48 is past 2^40 too, so a sum crosses only the tightest bound its
/// operands had: two ints below 2^32 sum to one below 2^33, which the next
/// bucket holds. A difference can be negative, which no bucket names, and a
/// word it could not leave would only delay its bignum by a round of the
/// fixpoint, so it keeps the overflow test.
pub fn sum_widths(op: &str, a: Set, b: Set) -> Option<Set> {
    let ints = |s: Set| s & WORD != 0 && s & !(WORD | WIDTHS) == 0 && s & PAST62 == 0;
    if !(ints(a) && ints(b)) {
        return None;
    }
    let w = widths(a) | widths(b);
    match op {
        "+" => {
            [PAST32, PAST40, PAST48, PAST56, PAST62].iter().find(|&&p| w & p == 0).map(|p| w | p)
        }
        _ => None,
    }
}
