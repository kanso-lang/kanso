#!/bin/sh
# Destructuring a callback-bearing record via a constructor pattern carries the
# record site's callees into the bound field variable. This mutation drops that
# propagation so `next (mapped shape source)` no longer checks `shape`.
set -e
line='                            ctx.local_callees.push((env.0.len() as u32, callees, unk));'
[ "$(grep -cxF "$line" src/infer.rs)" -eq 1 ] || {
  echo "the Pattern::Ctor callee propagation moved; this mutation needs rewriting" >&2
  exit 1
}
sed -i 's/^                            ctx\.local_callees\.push((env\.0\.len() as u32, callees, unk));$/                            let _ = (callees, unk);/' src/infer.rs
if grep -qxF "$line" src/infer.rs; then exit 1; fi
