# Cases for std/decimal, answered by Python's fractions and decimal modules.
#
#     python3 scripts/decimal_cases.py N SEED OUT
#
# writes N random cases to OUT.cases and their answers to OUT.want. A case is
# an operation, two numbers and a count of places. Quotients and roundings go
# through an exact fraction and Python's round, which takes a tie to the even
# neighbour; sums and products go through decimal at 2,000 digits, past any
# case's length. Nothing here is a copy of the library's arithmetic.
#
# tests/decimal holds 1,200 of these with the answers. To run more of them:
#
#     kanso build tests/decimal/judge --release
#     python3 scripts/decimal_cases.py 1000000 7 /tmp/d
#     ./judge /tmp/d.cases | cmp - /tmp/d.want

import re
import sys
from decimal import Decimal, getcontext
from fractions import Fraction
from random import Random

getcontext().prec = 2000
r = Random(int(sys.argv[2]))


def number():
    digits = r.choice([1, 2, 3, 6, 17, 18, 19, 20, 40])
    units = 0 if r.random() < 0.05 else r.randrange(10**digits)
    if r.random() < 0.2:
        units *= 10 ** r.randrange(1, 5)
    places = r.choice([0, 0, 1, 2, 2, 3, 5, 9, 18, 25])
    text = str(units).rjust(places + 1, "0")
    if places:
        text = text[:-places] + "." + text[-places:]
    return "-" + text if units and r.random() < 0.35 else text


def tie():
    end = r.choice(["5", "25", "05", "005", "15", "50"])
    return f"{r.randrange(-500, 500)}.{end}"


def scribble():
    return "".join(r.choice("0019-.+e5_x") for _ in range(r.randrange(7)))


def shown(d):
    text = format(d, "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return "0" if text == "-0" else text


def rounded(exact, places):
    return Decimal(round(exact * Fraction(10) ** places)).scaleb(-places)


def with_places(exact, places):
    text = format(rounded(exact, places), f".{places}f")
    return text[1:] if text[0] == "-" and Decimal(text) == 0 else text


def ordered(x, y):
    asked = (x < y, x > y, x <= y, x >= y, x == y)
    return " ".join(str(a).lower() for a in asked)


def read():
    text = number() if r.random() < 0.4 else scribble()
    if re.fullmatch(r"-?[0-9]+(\.[0-9]+)?", text):
        return f"read {text} 0 0", shown(Decimal(text))
    return f"read {text} 0 0", f"`{text}` is not a decimal"


def case():
    op = r.choice(["+", "-", "*", "/", "/", "round", "fixed", "order", "read"])
    if op == "read":
        return read()
    a, b = number(), number()
    places = r.choice([0, 0, 1, 2, 3, 4, 8, 20])
    if op in ("round", "/") and r.random() < 0.15:
        places = -r.randrange(1, 6)
    if op in ("round", "fixed") and r.random() < 0.4:
        a = tie()
    if op == "order" and r.random() < 0.3:
        b = a + ("0" if "." in a else ".0")
    x, y = Fraction(a), Fraction(b)
    if op == "+":
        answer = shown(Decimal(a) + Decimal(b))
    elif op == "-":
        answer = shown(Decimal(a) - Decimal(b))
    elif op == "*":
        answer = shown(Decimal(a) * Decimal(b))
    elif op == "/":
        zero = "division by zero"
        answer = zero if y == 0 else shown(rounded(x / y, places))
    elif op == "round":
        answer = shown(rounded(x, places))
    elif op == "fixed":
        answer = with_places(x, places)
    else:
        answer = ordered(x, y)
    return f"{op} {a} {b} {places}", answer


made = [case() for _ in range(int(sys.argv[1]))]
for at, end in ((0, "cases"), (1, "want")):
    with open(f"{sys.argv[3]}.{end}", "w") as out:
        out.writelines(pair[at] + "\n" for pair in made)
