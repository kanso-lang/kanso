#!/bin/sh
# A compile drops the cached binaries used longest ago once the rest pass a
# gibibyte (kanso#2663). This mutation never asks, so the temp directory grows
# by a binary for every program anybody runs.
set -e
old='    evict();'
[ "$(grep -cxF "$old" src/main/execute.rs)" -eq 1 ] || {
  echo "cached_program_binary's call moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    evict();$/    let _ = evict;/' src/main/execute.rs
if grep -qxF "$old" src/main/execute.rs; then exit 1; fi
