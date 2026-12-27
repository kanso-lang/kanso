#!/bin/sh
# Each call of `debug/see` is handed the line it is written on. A program that
# declares a `see` of its own calls that one, and this mutation hands it the
# line too, so the library's runs in its place.
set -e
line='                if let Some(s) = see.iter().find(|s| s.see == *name && !s.taken) {'
grep -qxF "$line" src/debug.rs || {
  echo "the calls are rewritten elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/ && !s\.taken) {$/) {/' src/debug.rs
if grep -qxF "$line" src/debug.rs; then exit 1; fi
