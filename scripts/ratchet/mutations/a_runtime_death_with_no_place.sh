#!/bin/sh
# A run-time failure names the line it happened on (#1975): compiled code
# stamps a site before a call that can stop the program, and `k_crash` prints
# it. This mutation stops printing it, so every placed runtime golden loses its
# `failed in` line on native and the engines disagree.
set -e
line='    const char* site = k_site_now();'
[ "$(grep -cxF "$line" src/runtime/perm.c)" -eq 1 ] || {
  echo "k_crash's place moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^    const char\* site = k_site_now();$/    const char* site = NULL;/' src/runtime/perm.c
if grep -qxF "$line" src/runtime/perm.c; then exit 1; fi
