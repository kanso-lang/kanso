#!/bin/sh
# Installs clang 19 and selects it, the clang every measured binary is built
# with. The emitter probes for the preserve_none calling convention and writes
# the fallback when the probe fails, so a box on the image's clang 18 builds
# different binaries from the ones the cost goldens pin.
#
#   sh scripts/clang19.sh [--ld] [--wasm] [package ...]
#
# --ld also selects lld 19 as `ld.lld`. lld takes a build's link where it can
# (`lld_links_lto` in src/main/toolchain.rs), and the build looks for `ld.lld`
# on PATH. An lld from another release cannot read clang's bitcode, so each
# clang needs its own.
#
# --wasm also installs wasi-libc and selects lld 19's `wasm-ld`, which
# scripts/build_runtime_wasm.sh links the runtime for wasm32 with.
#
# Any other argument is a package installed alongside, such as llvm-19 for
# opt-19 or libclang-rt-19-dev for the sanitizer's runtime.
#
# --no-install-recommends is required: a plain install pulls llvm-19-dev,
# whose 32-bit dependencies (libc6-i386, libxml2-dev) 404 on this image.
#
# /usr/bin/clang is a package-owned symlink to ../lib/llvm-18/bin/clang, not
# an update-alternatives path, so `update-alternatives --install` registers an
# alternative and leaves the symlink alone. /usr/local/bin precedes /usr/bin
# on the runner, so a symlink there wins without touching the dpkg file.
#
# The selection is asserted, not printed: a step that printed the version and
# checked nothing once passed a silent no-op as success.
set -e
ld=""
wasm=""
while [ $# -gt 0 ]; do
  case "$1" in
    --ld) ld=1 ;;
    --wasm) wasm=1 ;;
    *) break ;;
  esac
  shift
done
packages="clang-19 lld-19 $*"
[ -z "$wasm" ] || packages="$packages wasi-libc"
sh "$(dirname "$0")/apt_ready.sh"
sudo apt-get update -qq
# shellcheck disable=SC2086
sudo apt-get install -y -qq --no-install-recommends $packages
sudo ln -sf /usr/bin/clang-19 /usr/local/bin/clang
[ -z "$ld" ] || sudo ln -sf /usr/bin/ld.lld-19 /usr/local/bin/ld.lld
[ -z "$wasm" ] || sudo ln -sf /usr/bin/wasm-ld-19 /usr/local/bin/wasm-ld
clang --version | head -1 | grep -q 'clang version 19' || {
  echo "::error::clang 19 is installed but not selected: $(clang --version | head -1)"
  exit 1
}
