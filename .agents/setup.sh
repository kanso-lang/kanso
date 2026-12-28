#!/bin/sh
# Readies a fresh Ubuntu machine for kanso: rustup if there is none, everything
# CI's jobs install, and a build. scripts/ratchet/toolchain.sh is the list of
# packages, and a test holds it to what ci.yml uses.
set -e
cd "$(dirname "$0")/.."
command -v sudo >/dev/null || { apt-get update -qq && apt-get install -y -qq sudo; }
command -v curl >/dev/null || sudo apt-get install -y -qq curl ca-certificates
command -v cc >/dev/null || sudo apt-get install -y -qq build-essential
if ! command -v rustup >/dev/null && [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
PATH="$HOME/.cargo/bin:$PATH"
export PATH
rustup component add rustfmt clippy
sh scripts/ratchet/toolchain.sh
cargo build --release
