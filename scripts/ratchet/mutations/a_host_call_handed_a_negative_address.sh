#!/bin/sh
# The host's calls take their addresses as wasm hands them over, signed.
#
# Past two gibibytes an address arrives negative, and `random_get` then counts
# it from the end of memory and fills bytes nobody asked it to. site_smoke
# asks for eight random bytes at the line and looks at where they went.
set -e
f=docs/kanso-engine.js
grep -qF 'asked(target[name])' "$f" || {
  echo "the host's calls are wrapped elsewhere; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's|asked(target\[name\])|target[name]|' "$f"
grep -qF 'target[name] ? target[name] :' "$f"
