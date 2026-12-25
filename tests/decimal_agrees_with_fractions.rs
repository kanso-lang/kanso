//! `std/decimal` against exact fractions.
//!
//! Each case is a line, `/ 19.99 3 2`, and its answer is worked out here from
//! numerators and denominators: a number is read into a fraction, the
//! operation is done on fractions, and a rounding compares twice the
//! remainder with the divisor. Nothing here keeps a scale, which is what the
//! library is made of. The judge (tests/decimal/judge) imports the library as
//! any program does.
//!
//! `KANSO_DECIMAL_CASES=1000000` asks for more than the default, and
//! `KANSO_DECIMAL_SEED` for others.
//!
//! WATCHED RED by rounding every tie away from zero in the library.

use num_bigint::BigInt;
use num_traits::{One, Signed, Zero};
use std::process::Command;

/// xorshift64*, seeded, so a disagreement comes back.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) % sides
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len() as u64) as usize]
    }

    fn number(&mut self) -> String {
        let digits = self.one_of(&[1, 2, 3, 6, 17, 18, 19, 20, 40]);
        let mut whole: String =
            (0..digits).map(|_| char::from(b'0' + self.roll(10) as u8)).collect();
        if self.roll(5) == 0 {
            whole.push_str(self.one_of(&["0", "00", "000"]));
        }
        if self.roll(20) == 0 {
            whole = "0".to_string();
        }
        let places = self.one_of(&[0, 0, 1, 2, 2, 3, 5, 9, 18, 25]);
        let minus = if self.roll(3) == 0 { "-" } else { "" };
        if places == 0 {
            return format!("{minus}{whole}");
        }
        let whole = format!("{whole:0>width$}", width = places + 1);
        let (front, back) = whole.split_at(whole.len() - places);
        format!("{minus}{front}.{back}")
    }

    fn tie(&mut self) -> String {
        let minus = self.one_of(&["", "-"]);
        format!("{minus}{}.{}", self.roll(500), self.one_of(&["5", "25", "05", "005", "15", "50"]))
    }

    fn scribble(&mut self) -> String {
        (0..self.roll(7)).map(|_| self.one_of(&['0', '1', '9', '-', '.', '+', 'e', '_'])).collect()
    }
}

/// A fraction, over a denominator above zero.
#[derive(Clone)]
struct Exact(BigInt, BigInt);

impl Exact {
    fn read(text: &str) -> Option<Exact> {
        let (minus, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (front, back) = digits.split_once('.').unwrap_or((digits, "0"));
        let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !all_digits(front) || !all_digits(back) {
            return None;
        }
        let top: BigInt = format!("{front}{back}").parse().expect("digits");
        Some(Exact(if minus { -top } else { top }, BigInt::from(10).pow(back.len() as u32)))
    }

    /// The nearest whole number of `10^-places`, a tie going to the even one.
    fn nearest(&self, places: i64) -> BigInt {
        let ten = BigInt::from(10).pow(places.unsigned_abs() as u32);
        let (top, bottom) = match places < 0 {
            true => (self.0.clone(), &self.1 * ten),
            false => (&self.0 * ten, self.1.clone()),
        };
        let (size, twice) = (top.abs() / &bottom, (top.abs() % &bottom) * 2);
        let up = twice > bottom || (twice == bottom && (&size % 2) == BigInt::one());
        let size = if up { size + 1 } else { size };
        if top.is_negative() {
            -size
        } else {
            size
        }
    }

    fn rounded(&self, places: i64) -> Exact {
        let ten = BigInt::from(10).pow(places.unsigned_abs() as u32);
        match places < 0 {
            true => Exact(self.nearest(places) * ten, BigInt::one()),
            false => Exact(self.nearest(places), ten),
        }
    }

    /// Long division, digit by digit, to the end of the digits. A fraction
    /// here always has an end: its bottom divides a power of ten.
    fn shown(&self) -> String {
        let minus = if self.0.is_negative() { "-" } else { "" };
        let mut text = format!("{minus}{}", self.0.abs() / &self.1);
        let mut left = self.0.abs() % &self.1;
        if !left.is_zero() {
            text.push('.');
        }
        while !left.is_zero() {
            left *= 10;
            text.push_str(&(&left / &self.1).to_string());
            left %= &self.1;
        }
        text
    }
}

fn case(dice: &mut Dice) -> (String, String) {
    let op = dice.one_of(&["+", "-", "*", "/", "/", "round", "fixed", "order", "read"]);
    if op == "read" {
        let text = if dice.roll(5) < 2 { dice.number() } else { dice.scribble() };
        let answer = match Exact::read(&text) {
            Some(exact) => exact.shown(),
            None => format!("`{text}` is not a decimal"),
        };
        return (format!("read {text} 0 0"), answer);
    }
    let (mut a, mut b) = (dice.number(), dice.number());
    let mut places: i64 = dice.one_of(&[0, 0, 1, 2, 3, 4, 8, 20]);
    if matches!(op, "round" | "/") && dice.roll(7) == 0 {
        places = -1 - dice.roll(5) as i64;
    }
    if matches!(op, "round" | "fixed") && dice.roll(5) < 2 {
        a = dice.tie();
    }
    if op == "order" && dice.roll(3) == 0 {
        b = if a.contains('.') { format!("{a}0") } else { format!("{a}.0") };
    }
    let (Exact(m, p), Exact(n, q)) =
        (Exact::read(&a).expect("a number"), Exact::read(&b).expect("a number"));
    let answer = match op {
        "+" => Exact(&m * &q + &n * &p, p * q).shown(),
        "-" => Exact(&m * &q - &n * &p, p * q).shown(),
        "*" => Exact(m * n, p * q).shown(),
        "/" if n.is_zero() => "division by zero".to_string(),
        "/" => Exact(m * q * n.signum(), p * n.abs()).rounded(places).shown(),
        "round" => Exact(m, p).rounded(places).shown(),
        "fixed" => {
            let text = Exact(m, p).rounded(places).shown();
            let (front, back) = text.split_once('.').unwrap_or((&text, ""));
            match places {
                0 => front.to_string(),
                _ => format!("{front}.{back:0<width$}", width = places as usize),
            }
        }
        _ => {
            let (x, y) = (m * q, n * p);
            format!("{} {} {} {} {}", x < y, x > y, x <= y, x >= y, x == y)
        }
    };
    (format!("{op} {a} {b} {places}"), answer)
}

fn agrees(flags: &[&str], cases: u64) {
    let asked =
        |name: &str, or: u64| std::env::var(name).ok().map_or(or, |v| v.parse().expect("a number"));
    let mut dice = Dice(asked("KANSO_DECIMAL_SEED", 2623));
    let made: Vec<(String, String)> = (0..cases).map(|_| case(&mut dice)).collect();
    let dir = std::env::temp_dir().join(format!("decimal-{}-{}", std::process::id(), flags.len()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let path = dir.join("cases.txt");
    let lines: String = made.iter().map(|(case, _)| format!("{case}\n")).collect();
    std::fs::write(&path, lines).expect("the cases write");
    let out = Command::new(env!("CARGO_BIN_EXE_kanso"))
        .args(["run", "tests/decimal/judge"])
        .args(flags)
        .args(["--", path.to_str().expect("a path is text")])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("kanso runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "the judge failed: {}", String::from_utf8_lossy(&out.stderr));
    let got = String::from_utf8(out.stdout).expect("answers are text");
    assert_eq!(got.lines().count(), made.len(), "one answer a case");
    for ((case, want), got) in made.iter().zip(got.lines()) {
        assert_eq!(got, want, "`{case}`: the library is on the left");
    }
}

#[test]
fn std_decimal_agrees_with_fractions_natively() {
    let more = std::env::var("KANSO_DECIMAL_CASES").ok();
    agrees(&[], more.map_or(20_000, |v| v.parse().expect("a number")));
}

#[test]
fn std_decimal_agrees_with_fractions_on_the_interpreter() {
    agrees(&["--interp"], 1_000);
}
