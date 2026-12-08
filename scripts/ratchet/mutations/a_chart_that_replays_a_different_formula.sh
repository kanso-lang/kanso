#!/bin/sh
# The tool that writes the welfare column stops agreeing with the tool that
# defines it.
#
# scripts/welfare scores the goldens, and scripts/welfare_rescore scores a
# stored row to write the column the chart draws. Both take the arithmetic
# from scripts/welfare/formula.kso, but each wires it to the terms itself,
# and a rescore that wires it differently draws a line that looks exactly
# like a real move.
#
# Anchored on the satiation the rescore hands the curve: it is the half of
# the rule the 2026-08-29 gavel settled, and passing a constant in its place
# is what a reader reimplementing from memory does.
set -e
at=scripts/welfare_rescore/welfare_rescore.kso
target='  each = list/map here (c -> formula/satisfaction (ratio c) sat)'
grep -qF "$target" "$at" || {
  echo "the rescorer's call to the curve moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's|^  each = list/map here (c -> formula/satisfaction (ratio c) sat)$|  each = list/map here (c -> formula/satisfaction (ratio c) 1.0)|' "$at"
grep -qF '(ratio c) 1.0)' "$at"
