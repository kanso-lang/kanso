#!/bin/sh
# A release build holds `debug/see` and writes what it sees (#2622).
set -e
f=src/target.rs
grep -qF 'RELEASE.with(|r| r.set(true));' src/target.rs
sed -i 's/RELEASE.with(|r| r.set(true));/RELEASE.with(|r| r.set(false));/' "$f"
[ "$(grep -cF 'RELEASE.with(|r| r.set(false));' "$f")" -eq 1 ]
