#!/bin/sh
# `build.rs` cuts each comment line of the shipped library to its `#` before it
# is embedded. This mutation embeds the text as it stands, so every compile
# that imports a module reads its comments again and the library row rises.
set -e
old="            files.push((name.to_string(), uncommented(&text)));"
[ "$(grep -cxF "$old" build.rs)" -eq 1 ] || {
  echo "build.rs's walk of lib/ moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^            files\.push((name\.to_string(), uncommented(&text)));$/            files.push((name.to_string(), text));/' build.rs
if grep -qxF "$old" build.rs; then exit 1; fi
