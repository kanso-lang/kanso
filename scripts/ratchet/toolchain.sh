#!/bin/sh
# What the ratchet needs on the box before it can read anybody's gate.
#
# The ratchet runs OTHER jobs' gates. Every other job in ci.yml installs what
# its own gates need and nothing else, which is right for that job and leaves
# the ratchet holding a base image. On 2026-09-03 the baseline pass added in
# kanso#1228 said so out loud on its first runtime-touching pull request:
#
#   ALREADY RED cost goldens (deterministic ratchet, no clocks)
#     gate: sh scripts/gates/instructions.sh
#     red before any mutation, so no row sharing it is proof
#
# scripts/gates/instructions.sh runs callgrind, and valgrind is installed at
# one place in ci.yml — inside the cost goldens job, four steps before that
# gate. Neither the nightly `prove` nor the per-pull-request `touched` step
# installed it, so both rows whose gate needs it were red before any mutation
# was applied, and the ratchet reads red as proof. They had proved nothing from
# the day they were written.
#
# So the ratchet's box carries everything any ci.yml job installs, gathered
# here rather than spread across two workflow files.
# tests/the_ratchet_carries_what_its_gates_need.rs is what keeps this a
# superset: a package added to any job in ci.yml and not added here turns the
# specs job red, because the row that needed it would otherwise go quietly
# blind exactly the way these two did.
set -e

# valgrind: scripts/gates/instructions.sh and scripts/gates/compile_instructions.sh.
# jq: kq's spec.sh compares byte-for-byte against `jq -S`, and without it that
# half of the comparison silently does not run.
# A runner whose first mirror does not resolve reads another; the script says
# why.
sh "$(dirname "$0")/../apt_ready.sh"
sudo apt-get update -qq
sudo apt-get install -y -qq valgrind jq

# clang 19 with lld 19 selected, as every ci.yml job that builds a measured
# binary selects it (scripts/clang19.sh says why), and everything those jobs
# install beside it: llvm-19 for opt-19, which tests/ir_verifier.rs needs once
# clang 19 is selected; wasi-libc and wasm-ld for the runtime built for wasm32
# and for tests/native_layout_on_wasm32.rs; and libclang-rt-19-dev, the
# sanitizer's runtime, without which scripts/asan/sweep.sh refuses to start and
# would read here as the sweep going red. Without clang 19 the emitter writes
# the fallback convention, so emitted_code and machine_code are red here before
# any mutation is applied -- the false proof this whole file exists to prevent.
sh "$(dirname "$0")/../clang19.sh" --ld --wasm lld llvm-19 libclang-rt-19-dev

# The browser rows' gates rebuild docs/kanso.wasm. ratchet.yml carried this
# line already and said why; the `touched` step in ci.yml never got it, so a
# branch touching src/wasm.rs would have failed the in_the_page row's gate on
# the build rather than on the defect — which is the same false proof by
# another route.
rustup target add wasm32-unknown-unknown

